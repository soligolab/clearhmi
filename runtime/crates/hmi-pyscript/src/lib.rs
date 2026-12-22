//! PyO3 bridge for user scripts attached to synoptic objects.
//!
//! Execution model:
//! - User source runs on `tokio::task::spawn_blocking`, wrapped in a
//!   `tokio::time::timeout` (default 5 s, override via `HMI_SCRIPT_TIMEOUT_MS`).
//! - A Python harness wraps the user source: it compiles it (restricted
//!   if RestrictedPython is importable, plain `compile` otherwise),
//!   redirects `sys.stdout` / `sys.stderr` into in-memory `StringIO`s,
//!   execs in a fresh globals dict with `tags` injected, then hands the
//!   captures back to Rust through globals.
//! - The result includes `stdout`, `stderr`, and an `error` traceback if
//!   any. A timeout returns `Err(...)` with a clear message.
//!
//! Sandboxing:
//! - If `RestrictedPython` is installed in the Python environment used by
//!   PyO3 at startup, scripts are compiled with `compile_restricted` and
//!   exec'd against `safe_builtins`. This blocks `import`, attribute
//!   access on `_`-prefixed names, exec/eval, file I/O via builtins.
//! - If it is not installed, the engine logs a warning at startup and
//!   falls back to unrestricted `compile`. Same API surface, no safety.
//! - Install: `pip install RestrictedPython` (also documented in the
//!   project README / OPEN_QUESTIONS Q1).

use hmi_core::{FunctionDef, TagDb, TagQuality, TagValue, TagWriteBus};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::PyDict;
use serde::Serialize;
use std::{
    ffi::CString,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::runtime::Handle;
use tokio::sync::mpsc;

mod derived;
pub use derived::{
    derived_quality, reseeds_a_derived, run_derived_round, DerivedOutcome, DerivedState,
};

/// T-69 fase C: stesso tipo concreto di `FunctionsRegistry` in
/// `hmi-web/src/router.rs` (`Arc<tokio::sync::RwLock<HashMap<String,
/// FunctionDef>>>`) — un alias qui, non un tipo nuovo, così `hmi-web` passa
/// `s.functions.clone()` senza conversioni. Non è una dipendenza all'indietro
/// da `hmi-web`: `FunctionDef` vive già in `hmi-core`, di cui questo crate è
/// già cliente per `TagDb`/`TagValue`.
pub type FunctionsRegistry =
    Arc<tokio::sync::RwLock<std::collections::HashMap<String, FunctionDef>>>;

/// Un nome che uno script o una funzione trova già pronto, senza `import`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct NomeFornito {
    pub nome: &'static str,
    /// Come si scrive: la firma, non una spiegazione. È quello che l'IDE mostra
    /// accanto al nome (la spiegazione, nella sua lingua, la mette l'IDE).
    pub uso: &'static str,
    /// La spiegazione per l'assistente (`schema_python`), in italiano come il
    /// resto dei suoi strumenti.
    #[serde(skip)]
    pub cosa: &'static str,
}

/// **L'elenco unico** dei nomi forniti (L0, 05-11-2026). Prima erano quattro
/// elenchi che non coincidevano: l'harness, il controllo (che aveva `print` in
/// più), `schema_python` (senza `functions` e `tr`) e il testo dell'editor.
/// Ora l'harness costruisce i suoi globali scorrendo questo elenco
/// (`run_in_python`), il controllo lo riceve, `schema_python` lo legge e la
/// rotta `GET /api/script/nomi` lo dà all'IDE.
pub const NOMI_FORNITI: &[NomeFornito] = &[
    NomeFornito {
        nome: "tags",
        uso: "tags.read(id) · tags.write(id, valore) · tags.quality(id) · tags.timestamp_ms(id)",
        cosa: "I tag del progetto. `tags.read('id')` legge (None se il tag non esiste), \
               `tags.write('id', valore)` scrive. `tags.quality('id')` dà 'Good', 'Uncertain' \
               o 'Bad', e `tags.timestamp_ms('id')` l'ora dell'ultimo valore in ms (None se il \
               tag non esiste o non ha mai avuto un valore): servono per non fidarsi di un valore vecchio o cattivo. \
               NON è indicizzabile: `tags['id']` solleva \
               TypeError, non è mai stato il modo giusto. Un tag con `expression` o con \
               `generator` attivo è calcolato: scriverlo viene rifiutato.",
    },
    NomeFornito {
        nome: "print",
        uso: "print(...)",
        cosa: "Il testo va nel log del runtime, col nome dello script o della funzione, e \
               per una funzione anche nella risposta (la vede «Prova»). Serve per la \
               diagnosi, non per comunicare con l'operatore.",
    },
    NomeFornito {
        nome: "send_telegram",
        uso: "send_telegram(testo)",
        cosa: "`send_telegram('testo')`. Funziona solo se il canale Telegram è configurato \
               nelle notifiche del progetto.",
    },
    NomeFornito {
        nome: "now_ms",
        uso: "now_ms()",
        cosa: "`now_ms()` — millisecondi dall'epoch Unix (T-69). Congelato all'inizio di \
               questa esecuzione, non cambia se chiamato più volte nello stesso giro.",
    },
    NomeFornito {
        nome: "uptime_ms",
        uso: "uptime_ms()",
        cosa: "`uptime_ms()` — millisecondi dalla PRIMA volta che questo script/funzione è \
               girato in questo processo (T-69), non dall'avvio del runtime.",
    },
    NomeFornito {
        nome: "delta_ms",
        uso: "delta_ms()",
        cosa: "`delta_ms()` — millisecondi dall'ULTIMA invocazione di questo script/funzione \
               (T-69). Vale 0 al primo giro: una rampa scritta come `pos += delta_ms() / \
               periodo` resta ferma al primo giro invece di saltare, e si muove a cadenza \
               reale indipendente da quanto spesso il trigger la richiama.",
    },
    NomeFornito {
        nome: "state",
        uso: "state.get(chiave, default=None) · state.set(chiave, valore)",
        cosa: "`state.get('chiave', default=None)` / `state.set('chiave', valore)` (T-69) — \
               memoria persistente fra un giro e l'altro dello STESSO script/funzione (es. la \
               direzione di una rampa), senza bisogno di un tag di servizio. Solo \
               bool/int/float/str. Si perde al riavvio del runtime: un contatore che deve \
               sopravvivere va in un tag.",
    },
    NomeFornito {
        nome: "functions",
        uso: "functions.run(nome, **parametri)",
        cosa: "`functions.run('nome', parametro=valore)` — esegue una funzione di progetto \
               dentro lo stesso processo, coi default per i parametri non passati. Solo dagli \
               script globali: da dentro un'altra funzione solleva un errore esplicito.",
    },
    NomeFornito {
        nome: "user",
        uso: "user.name · user.username · user.role",
        cosa: "Chi ha lanciato la funzione da un pulsante della pagina: `user.name` (il nome \
               da mostrare, o il nome di accesso), `user.username`, `user.role` (Viewer, \
               Operator, Supervisor, Admin). `None` se nessuno ha fatto l'accesso, o se a \
               lanciarla è uno script globale o un evento. Solo lettura.",
    },
    NomeFornito {
        nome: "tr",
        uso: "tr(chiave)",
        cosa: "`tr('chiave')` — il segnaposto `{{chiave}}` della tabella lingue: scritto in un \
               tag di testo, il pannello lo mostra nella lingua di chi guarda. Non traduce \
               qui: restituisce il segnaposto.",
    },
];

/// The argument under which the router passes who ran a function: `{name,
/// username, role}`. Never a parameter name (they can't start with `_`), and
/// taken out of the arguments before they become globals.
pub const CALLER_ARG: &str = "__sws_caller__";

/// I builtin che la sandbox aggiunge a `safe_builtins` di RestrictedPython
/// (L0, decisione del 04-11-2026). `safe_builtins` non ha `min`, `max`, `sum`,
/// `list`, `enumerate`…, e la gente li scrive senza pensarci; nessuno di questi
/// tocca file, rete o interprete. `abs`, `round`, `len` e `range` ci sono già:
/// stanno qui lo stesso perché questo è l'elenco promesso, non la differenza.
pub const BUILTIN_AGGIUNTI: &[&str] = &[
    "min",
    "max",
    "sum",
    "abs",
    "round",
    "len",
    "list",
    "dict",
    "enumerate",
    "range",
    "any",
    "all",
    "sorted",
];

/// I nomi di `NOMI_FORNITI`, per i due harness.
fn nomi_forniti() -> Vec<&'static str> {
    NOMI_FORNITI.iter().map(|n| n.nome).collect()
}

/// `TagValue` → oggetto Python. Una sola conversione per i quattro tipi: prima
/// la stessa `match` viveva in due punti del file, e ogni cambio di API pyo3
/// andava fatto due volte (pyo3 0.25: `into_py` è sparito a favore di
/// `IntoPyObject`, che può fallire — qui non fallisce mai per scalari, e
/// l'`expect` lo dichiara invece di nasconderlo in un `unwrap`).
fn tag_value_to_py(py: Python<'_>, v: &TagValue) -> Py<PyAny> {
    use pyo3::IntoPyObject;
    match v {
        TagValue::Bool(b) => b
            .into_pyobject(py)
            .expect("bool → Python non fallisce")
            .to_owned()
            .into_any()
            .unbind(),
        TagValue::Int(i) => i
            .into_pyobject(py)
            .expect("i64 → Python non fallisce")
            .into_any()
            .unbind(),
        TagValue::Float(f) => f
            .into_pyobject(py)
            .expect("f64 → Python non fallisce")
            .into_any()
            .unbind(),
        TagValue::Str(s) => s
            .as_str()
            .into_pyobject(py)
            .expect("str → Python non fallisce")
            .into_any()
            .unbind(),
        // Fase 1b: un array diventa una `list`, una struttura un `dict` —
        // ricorsivamente. Uno script legge `tags["motore1"]["velocita"]` o,
        // se preferisce, la foglia `tags["motore1.velocita"]`: lo snapshot
        // porta entrambe.
        TagValue::Array(a) => {
            let lista = pyo3::types::PyList::empty(py);
            for x in a {
                lista
                    .append(tag_value_to_py(py, x))
                    .expect("list.append non fallisce");
            }
            lista.into_any().unbind()
        }
        TagValue::Struct(m) => {
            let d = pyo3::types::PyDict::new(py);
            for (k, v) in m {
                d.set_item(k.as_str(), tag_value_to_py(py, v))
                    .expect("dict.set_item non fallisce");
            }
            d.into_any().unbind()
        }
    }
}

/// `serde_json::Value` → oggetto Python, scalari soli: array/oggetti/null
/// diventano la loro resa testuale, così lo script vede *qualcosa* (il contratto
/// dei parametri delle funzioni è già validato lato server come scalari).
fn json_to_py(py: Python<'_>, v: &serde_json::Value) -> Py<PyAny> {
    use pyo3::IntoPyObject;
    let s: String = match v {
        serde_json::Value::Bool(b) => {
            return b
                .into_pyobject(py)
                .expect("bool")
                .to_owned()
                .into_any()
                .unbind()
        }
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                return i.into_pyobject(py).expect("i64").into_any().unbind();
            }
            if let Some(f) = n.as_f64() {
                return f.into_pyobject(py).expect("f64").into_any().unbind();
            }
            n.to_string()
        }
        serde_json::Value::String(t) => t.clone(),
        other => other.to_string(),
    };
    s.as_str()
        .into_pyobject(py)
        .expect("str")
        .into_any()
        .unbind()
}
use tracing::{debug, info, warn};

const DEFAULT_TIMEOUT_MS: u64 = 5_000;

/// Wraps the user source in stdout/stderr capture + restricted compile.
/// The user source is injected as `__sws_user_source__` (a Python str)
/// alongside `__sws_sandbox__` (a bool flag), `__sws_api__` (the objects of
/// `NOMI_FORNITI`, by name), `__sws_builtin_aggiunti__` (`BUILTIN_AGGIUNTI`)
/// `__sws_kill_switch__` (a Rust-backed object polled by the trace fn) and
/// `__sws_code_cache__` (`CODICE_COMPILATO`: the compiled user code, kept
/// between runs and keyed by sandbox flag and source text).
///
/// In the sandbox branch the globals also carry the guards RestrictedPython
/// rewrites code into: `_print_`, `_getiter_` (`for`, comprehensions),
/// `_iter_unpack_sequence_` / `_unpack_sequence_` (`for a, b in …`,
/// `a, b = …`) and `_inplacevar_` (`+=`). Until L0 (05-11-2026) only
/// `_getattr_`, `_getitem_` and `_write_` were there, so `print`, `for` and
/// `+=` failed with `NameError` on every panel — and passed on a development
/// PC, where RestrictedPython is usually missing.
///
/// The script runs with one dict, `exec(code, globals)`, as plain Python does,
/// so a `def` in the script sees the constants assigned at top level. Until
/// 21-11-2026 it was `exec(code, globals, {})`: top-level names landed in a
/// throw-away locals dict and a function defined in the script could not see
/// them. The globals dict is built fresh for every run, so nothing the script
/// assigns survives into the next one (`state` is for that).
///
/// `_apply_` (21-11-2026): RestrictedPython rewrites `f(*a)` and `f(**k)` into
/// `_apply_(f, *a, **k)` and ships no guard for it, so both gave `NameError`
/// on every panel — and worked on a development PC without the sandbox.
///
/// Preemption: `sys.settrace` installs a per-bytecode-boundary trace function
/// that checks `__sws_kill_switch__.is_set()`, true once the run's deadline
/// (`HMI_SCRIPT_TIMEOUT_MS` from the start) has passed.  The trace is armed
/// right before `exec`, not before the compile: compiling is our code and
/// RestrictedPython's, it holds no user loop, and tracing it cost two thirds
/// of a run (11-11-2026).  On detection, `KeyboardInterrupt`
/// is raised and caught by the inner `except KeyboardInterrupt` clause, which
/// sets a clean timeout error string.  The outer `finally` always clears the
/// trace so the `spawn_blocking` thread is left in a sane state.
///
/// Limitation: the trace fires at Python-bytecode boundaries only.  Blocking
/// C extensions (e.g., a `time.sleep(100)`) are not interrupted; the Tokio-
/// level timeout is the hard backstop for those cases (it drops the future
/// and the thread is eventually reclaimed by the `spawn_blocking` pool).
const HARNESS: &str = r#"
import io, sys, traceback

# ── Soft preemption ───────────────────────────────────────────────────────────
# Fires at every Python call/line/return event.  Cost is one `is_set()` call
# (a clock read) per bytecode boundary — negligible for SCADA scripts.
# Installata solo intorno a `exec` (11-11-2026): prima stava qui, e tracciava
# anche `compile_restricted` — circa 19 000 eventi di `ast.py` e di
# RestrictedPython contro i 25 di uno script tipico, due terzi del giro.
def __sws_trace__(frame, event, arg):
    if __sws_kill_switch__.is_set():
        raise KeyboardInterrupt("script timeout")
    return __sws_trace__

# ── I/O capture and execution ────────────────────────────────────────────────
__sws_out__ = io.StringIO()
__sws_err__ = io.StringIO()
__sws_error__ = None
__sws_compiled__ = None

try:
    if __sws_sandbox__:
        import builtins as __sws_b__, operator as __sws_op__, warnings as __sws_w__
        from RestrictedPython import compile_restricted, safe_builtins
        from RestrictedPython.Eval import default_guarded_getiter
        from RestrictedPython.Guards import guarded_iter_unpack_sequence, guarded_unpack_sequence, safer_getattr
        from RestrictedPython.PrintCollector import PrintCollector

        # `print` riscritto da RestrictedPython: raccoglie in `printed` come
        # vuole lei, e scrive anche nello stdout catturato **di questa
        # esecuzione**, dove lo legge Rust (il log, e la risposta di una
        # funzione). Senza `_print_` il primo `print` dava NameError (L0,
        # 05-11-2026). `__sws_out__` e non `sys.stdout`: quello è del processo,
        # e due script che girano insieme (`tags.read` rilascia il GIL) si
        # mescolavano i testi. `flush` perché `print(..., flush=True)` lo chiede.
        class __SwsPrint__(PrintCollector):
            def write(self, text):
                PrintCollector.write(self, text)
                __sws_out__.write(text)
            def flush(self):
                pass

        # `x += 1` diventa `x = _inplacevar_('+=', x, 1)`. RestrictedPython lo
        # chiede solo per i nomi: `a.b += 1` e `a[k] += 1` li rifiuta già in
        # compilazione, quindi qui non passa mai un attributo.
        __sws_inplace__ = {
            '+=': __sws_op__.iadd, '-=': __sws_op__.isub, '*=': __sws_op__.imul,
            '/=': __sws_op__.itruediv, '//=': __sws_op__.ifloordiv, '%=': __sws_op__.imod,
            '**=': __sws_op__.ipow, '<<=': __sws_op__.ilshift, '>>=': __sws_op__.irshift,
            '&=': __sws_op__.iand, '|=': __sws_op__.ior, '^=': __sws_op__.ixor,
        }
        def __sws_inplacevar__(op, x, y):
            f = __sws_inplace__.get(op)
            if f is None:
                raise SyntaxError(f'operatore {op} non disponibile nella sandbox')
            return f(x, y)

        __sws_builtins__ = dict(safe_builtins)
        for __sws_n__ in __sws_builtin_aggiunti__:
            __sws_builtins__[__sws_n__] = getattr(__sws_b__, __sws_n__)

        # `safer_getattr` gives `None` for a missing attribute: a typo would
        # surface later, as "NoneType is not callable".
        __sws_missing__ = object()
        def __sws_getattr__(o, name):
            v = safer_getattr(o, name, __sws_missing__)
            if v is __sws_missing__:
                raise AttributeError(f'{type(o).__name__!r} object has no attribute {name!r}')
            return v

        __sws_globals__ = {
            '__builtins__': __sws_builtins__,
            # `safer_getattr`, not `getattr` (18-11-2026, CRA session 2, D8):
            # with plain `getattr`, `"{0.__class__…}".format(x)` walked to the
            # hidden attributes and to the process's environment.
            '_getattr_':   __sws_getattr__,
            '_getitem_':   lambda o, k: o[k],
            '_write_':     lambda x: x,
            '_apply_':     lambda __sws_f__, *a, **k: __sws_f__(*a, **k),
            '_print_':     __SwsPrint__,
            '_getiter_':   default_guarded_getiter,
            '_iter_unpack_sequence_': guarded_iter_unpack_sequence,
            '_unpack_sequence_':      guarded_unpack_sequence,
            '_inplacevar_': __sws_inplacevar__,
        }
        __sws_globals__.update(__sws_api__)
        try:
            # Gli avvisi di RestrictedPython («Prints, but never reads
            # 'printed'») sono benigni e finirebbero sullo stderr del processo
            # a ogni giro: lo stesso filtro del controllo.
            __sws_compiled__ = __sws_code_cache__.get((True, __sws_user_source__))
            if __sws_compiled__ is None:
                with __sws_w__.catch_warnings():
                    __sws_w__.simplefilter('ignore')
                    __sws_compiled__ = compile_restricted(__sws_user_source__, '<inline>', 'exec')
        except SyntaxError as _e:
            __sws_error__ = f'SyntaxError: {_e}'
    else:
        # Lo stesso `print` della sandbox: nello stdout di questa esecuzione,
        # non in `sys.stdout`, che è del processo.
        def __sws_print__(*a, **k):
            if k.get('file') is None:
                k['file'] = __sws_out__
            print(*a, **k)
        __sws_globals__ = {'__builtins__': __builtins__}
        __sws_globals__.update(__sws_api__)
        __sws_globals__['print'] = __sws_print__
        try:
            __sws_compiled__ = __sws_code_cache__.get((False, __sws_user_source__))
            if __sws_compiled__ is None:
                __sws_compiled__ = compile(__sws_user_source__, '<inline>', 'exec')
        except SyntaxError as _e:
            __sws_error__ = f'SyntaxError: {_e}'

    # Il codice compilato si tiene fra un giro e l'altro (11-11-2026): uno
    # script a 1 s si ricompilava 86 400 volte al giorno, sempre uguale. La
    # chiave è il testo intero, quindi uno script modificato si ricompila da
    # solo; il tetto tiene a bada i testi vecchi lasciati dalle modifiche.
    if __sws_compiled__ is not None:
        if len(__sws_code_cache__) >= 256:
            __sws_code_cache__.clear()
        __sws_code_cache__[(__sws_sandbox__, __sws_user_source__)] = __sws_compiled__

    # Inject per-call arguments as plain globals.  `__sws_args__` is always a
    # dict (possibly empty).  Param-name safety is enforced server-side at PUT
    # /api/project/functions so we don't have to filter keywords here.
    if isinstance(__sws_args__, dict):
        __sws_globals__.update(__sws_args__)

    if __sws_compiled__ is not None:
        _orig_out, _orig_err = sys.stdout, sys.stderr
        sys.stdout, sys.stderr = __sws_out__, __sws_err__
        try:
            sys.settrace(__sws_trace__)
            exec(__sws_compiled__, __sws_globals__)
        except KeyboardInterrupt:
            __sws_error__ = 'TimeoutError: script exceeded the configured timeout (HMI_SCRIPT_TIMEOUT_MS)'
        except BaseException:
            __sws_error__ = traceback.format_exc()
        finally:
            sys.stdout, sys.stderr = _orig_out, _orig_err
finally:
    sys.settrace(None)

__sws_stdout_capture__ = __sws_out__.getvalue()
__sws_stderr_capture__ = __sws_err__.getvalue()
"#;

#[pyclass]
struct TagApi {
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    handle: Handle,
}

/// Injected into script globals as the callable `send_telegram(text)`. Pushes
/// the text onto the shared Telegram channel owned by `hmi-web` (which does the
/// actual HTTP). `hmi-pyscript` stays HTTP-free — it only holds the sender.
/// `tr("chiave")` — **non traduce**: restituisce `{{chiave}}`, cioè un
/// riferimento alla tabella lingue del progetto.
///
/// Sembra un cavillo ed è la scelta che fa funzionare la cosa. Uno script non
/// sa **chi leggerà** ciò che scrive: lo stesso valore finisce sul pannello di
/// un operatore italiano e su quello di un collega spagnolo, e la lingua giusta
/// la sa solo chi disegna, nel momento in cui disegna. Se `tr` traducesse qui,
/// sceglierebbe una lingua sola per tutti — e sarebbe quella di chi ha scritto
/// il progetto, non quella di chi guarda.
///
/// Il valore torna quindi come token, e lo risolvono i due viewer (e il canale
/// Telegram, che una lingua ce l'ha: quella delle notifiche).
///
/// Una chiave che non esiste **non** è un errore che ferma lo script: sarebbe
/// sproporzionato fermare una logica d'impianto per un'etichetta. Si scrive nel
/// registro e si restituisce il token lo stesso, che sul pannello si vede come
/// `{{chiave}}` — cioè si dichiara.
#[pyclass]
struct Traduttore {
    chiavi: Arc<Mutex<Vec<String>>>,
}

#[pymethods]
impl Traduttore {
    fn __call__(&self, chiave: String) -> String {
        let nota = self
            .chiavi
            .lock()
            .map(|c| c.contains(&chiave))
            .unwrap_or(false);
        if !nota {
            eprintln!(
                "[script] tr(\"{chiave}\"): questa chiave non è nella tabella lingue del progetto"
            );
        }
        format!("{{{{{chiave}}}}}")
    }
}

#[pyclass]
struct Notifier {
    tx: Option<mpsc::UnboundedSender<String>>,
}

#[pymethods]
impl Notifier {
    fn __call__(&self, text: String) -> PyResult<()> {
        match &self.tx {
            Some(tx) => tx.send(text).map_err(|_| {
                PyErr::new::<pyo3::exceptions::PyRuntimeError, _>("canale Telegram non disponibile")
            }),
            None => Err(PyErr::new::<pyo3::exceptions::PyRuntimeError, _>(
                "Telegram non configurato (Configurazione → Progetto → Notifiche)",
            )),
        }
    }
}

/// T-69: backs the bare callables `now_ms()`, `uptime_ms()`, `delta_ms()`.
/// All three values are computed once in `execute_with_args` before the
/// script starts (see there for why) and just handed back verbatim on call —
/// same `__call__`-as-bare-name trick already used for `send_telegram`.
#[pyclass]
struct FrozenClock(i64);

#[pymethods]
impl FrozenClock {
    fn __call__(&self) -> i64 {
        self.0
    }
}

/// T-69: backs `state.get(key, default=None)` / `state.set(key, value)` — the
/// per-script/per-function scratch a script uses to remember small things
/// (e.g. a ramp's direction) across invocations without a dedicated impianto
/// tag. Shares the same `Arc<Mutex<...>>` as the caller's `ScriptState.scratch`
/// (see `Engine::execute_with_args`), so writes here are visible on the next
/// invocation with the same `identity` — and only that one.
#[pyclass]
struct StateApi {
    scratch: Arc<Mutex<std::collections::HashMap<String, serde_json::Value>>>,
}

#[pymethods]
impl StateApi {
    #[pyo3(signature = (key, default=None))]
    fn get(&self, py: Python<'_>, key: &str, default: Option<&Bound<'_, PyAny>>) -> Py<PyAny> {
        let guard = self.scratch.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get(key) {
            Some(v) => json_to_py(py, v),
            None => match default {
                Some(d) => d.clone().unbind(),
                None => py.None(),
            },
        }
    }

    fn set(&self, key: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let v = py_to_json(value)?;
        let mut guard = self.scratch.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(key.to_string(), v);
        Ok(())
    }
}

/// T-69 fase C: backs `functions.run(name, **kwargs)` — lets a global script
/// invoke a project function **in-process**, instead of duplicating its logic
/// or needing `POST /api/script/run/:name` from outside. `registry` is `None`
/// on the shared engine behind `AppState.py` (press-handlers/HTTP): calling a
/// function from another function isn't wired up (see the field doc on
/// `Engine::functions`), and `.run()` raises a clear error there rather than
/// silently doing nothing.
#[pyclass]
struct FunctionsApi {
    registry: Option<FunctionsRegistry>,
    engine: Engine,
    handle: Handle,
}

#[pymethods]
impl FunctionsApi {
    #[pyo3(signature = (name, **kwargs))]
    fn run(&self, py: Python<'_>, name: &str, kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<()> {
        let registry = self.registry.clone().ok_or_else(|| {
            PyErr::new::<pyo3::exceptions::PyRuntimeError, _>(
                "functions.run: non disponibile in questo contesto \
                 (solo dagli script globali, non da un'altra funzione)",
            )
        })?;
        let args = pydict_to_json_map(kwargs)?;

        let name_owned = name.to_string();
        let trovata = py.detach(|| {
            self.handle.block_on(async move {
                let map = registry.read().await;
                map.get(&name_owned).cloned()
            })
        });
        let funzione = trovata.ok_or_else(|| {
            PyErr::new::<pyo3::exceptions::PyRuntimeError, _>(format!(
                "functions.run: nessuna funzione '{name}'"
            ))
        })?;
        // I default dei parametri non passati, come per un pulsante
        // (`FunctionDef::argomenti`, L0).
        let args = funzione.argomenti(args);
        let code = funzione.code;

        // Identità = il nome nudo della funzione, non quello dello script
        // chiamante: la funzione tiene il proprio delta_ms()/state a
        // prescindere da chi la invoca — lo STESSO nome usato da
        // `POST /api/script/run/:name` (router.rs::run_function, `&name`).
        // Prima di questa correzione qui c'era un prefisso `fn:` che rendeva
        // le due chiavi diverse nonostante il commento (e l'intento)
        // dicessero il contrario: un pulsante e uno script che richiamano la
        // STESSA funzione finivano su due contatori di stato indipendenti,
        // scoperto costruendo il template di collaudo di T-69.
        let identity = name.to_string();
        let engine = self.engine.clone();
        let result = py.detach(|| {
            self.handle
                .block_on(async move { engine.execute_with_args(code, args, &identity).await })
        });
        result
            .map(|_| ())
            .map_err(PyErr::new::<pyo3::exceptions::PyRuntimeError, _>)
    }
}

/// `functions.run`'s `**kwargs` → `serde_json::Map`, l'inverso di
/// `json_map_to_pydict`. Stesso contratto scalari-soli: i parametri di una
/// funzione sono già validati come tali server-side.
fn pydict_to_json_map(
    dict: Option<&Bound<'_, PyDict>>,
) -> PyResult<serde_json::Map<String, serde_json::Value>> {
    let mut out = serde_json::Map::new();
    if let Some(d) = dict {
        for (k, v) in d.iter() {
            let key: String = k.extract()?;
            out.insert(key, py_to_json(&v)?);
        }
    }
    Ok(out)
}

#[pymethods]
impl TagApi {
    /// Read the current value of `id`. Returns the Python-native type
    /// matching the tag's `TagValue` variant, or None if the tag is unknown.
    fn read(&self, py: Python<'_>, id: &str) -> Option<Py<PyAny>> {
        let db = self.db.clone();
        let id_owned = id.to_string();
        let state = py.detach(|| self.handle.block_on(async move { db.get(&id_owned).await }))?;
        Some(tag_value_to_py(py, &state.value))
    }

    /// The quality of `id`: `"Good"`, `"Uncertain"` or `"Bad"`, or None if the
    /// tag is unknown (09-12-2026, power-cycle bench). A script that checks a
    /// counter must know if the value is fresh and good, not only what it is.
    fn quality(&self, py: Python<'_>, id: &str) -> Option<&'static str> {
        let db = self.db.clone();
        let id_owned = id.to_string();
        let state = py.detach(|| self.handle.block_on(async move { db.get(&id_owned).await }))?;
        Some(match state.quality {
            hmi_core::TagQuality::Good => "Good",
            hmi_core::TagQuality::Uncertain => "Uncertain",
            hmi_core::TagQuality::Bad => "Bad",
        })
    }

    /// The time of the last value of `id`, in ms from the epoch. None if the
    /// tag is unknown, or if it never had a value (`TagDb::semina` keeps 0
    /// for «never received»). Compare it with `now_ms()`.
    fn timestamp_ms(&self, py: Python<'_>, id: &str) -> Option<u64> {
        let db = self.db.clone();
        let id_owned = id.to_string();
        let state = py.detach(|| self.handle.block_on(async move { db.get(&id_owned).await }))?;
        (state.timestamp_ms > 0).then_some(state.timestamp_ms)
    }

    /// Write `value` into the tag. Routes through `TagWriteBus` if a plugin
    /// owns the tag, otherwise falls back to a direct `TagDb` set (same
    /// semantics as `PUT /api/tags/:id`, scaling inverso compreso — Q42).
    ///
    /// Lo script vive interamente nel mondo INGEGNERISTICO: `tags.read`
    /// restituisce eng, e qui si scrive eng; la conversione in raw verso il
    /// device è mestiere di questo metodo, come negli altri tre percorsi
    /// (API, WebSocket, ricette). Fino al 2026-09-06 mancava: uno script che
    /// scriveva un tag scalato posseduto da un plugin consegnava al PLC il
    /// valore ingegneristico come se fosse raw.
    fn write(&self, py: Python<'_>, id: &str, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let v = py_to_tagvalue(value)?;
        let db = self.db.clone();
        let bus = self.bus.clone();
        let id_owned = id.to_string();
        py.detach(|| {
            self.handle.block_on(async move {
                // Q27: stesso contratto del PUT — allo script arriva un
                // ValueError col motivo, non una scrittura del tipo sbagliato.
                let v = match db.coerce_for_write(&id_owned, v).await {
                    Ok(v) => v,
                    Err(msg) => {
                        return Err(PyErr::new::<pyo3::exceptions::PyValueError, _>(format!(
                            "tags.write: {msg}"
                        )))
                    }
                };
                // Verso il device viaggia il RAW; il fallback TagDb (tag
                // virtuali) resta in unità ingegneristiche — nessuno lo
                // ri-scala in lettura. Speculare a write_tag in hmi-web.
                let raw = db.scale_to_raw(&id_owned, v.clone()).await;
                match bus.write(&id_owned, raw).await {
                    Ok(()) => Ok(()),
                    Err(hmi_core::WriteError::NoWriter(_)) => {
                        db.set(id_owned, v, TagQuality::Good).await;
                        Ok(())
                    }
                    Err(e) => Err(PyErr::new::<pyo3::exceptions::PyRuntimeError, _>(format!(
                        "tags.write: {e}"
                    ))),
                }
            })
        })
    }
}

/// Python-visible object whose `is_set()` method says whether the run's
/// deadline has passed. Injected as `__sws_kill_switch__` into every script
/// run; the trace function calls it at each bytecode boundary to implement
/// soft preemption.
///
/// Una scadenza e non un flag alzato da un thread (11-11-2026): il thread
/// dormiva tutto il timeout anche quando lo script finiva in un millisecondo,
/// e due script a 1 s ne tenevano dieci vivi per sempre, senza far niente.
#[pyclass]
struct KillSwitch {
    scadenza: Instant,
}

#[pymethods]
impl KillSwitch {
    fn is_set(&self) -> bool {
        Instant::now() >= self.scadenza
    }
}

/// Il codice degli script già compilato, per testo: `(sandbox, sorgente) →
/// codice`. Lo legge e lo scrive l'harness (`__sws_code_cache__`); qui c'è
/// solo perché duri fra un giro e l'altro.
static CODICE_COMPILATO: PyOnceLock<Py<PyDict>> = PyOnceLock::new();

/// L'harness compilato una volta sola: prima `py.run` ricompilava il suo
/// testo a ogni giro (~0,8 ms su x86).
static HARNESS_COMPILATO: PyOnceLock<Py<PyAny>> = PyOnceLock::new();

fn py_to_tagvalue(any: &Bound<'_, PyAny>) -> PyResult<TagValue> {
    // Order matters: bool extracts as int in Python (True == 1), so check it first.
    if let Ok(b) = any.extract::<bool>() {
        return Ok(TagValue::Bool(b));
    }
    if let Ok(i) = any.extract::<i64>() {
        return Ok(TagValue::Int(i));
    }
    if let Ok(f) = any.extract::<f64>() {
        return Ok(TagValue::Float(f));
    }
    if let Ok(s) = any.extract::<String>() {
        return Ok(TagValue::Str(s));
    }
    Err(PyErr::new::<pyo3::exceptions::PyTypeError, _>(
        "tags.write: value must be bool, int, float or str",
    ))
}

/// Same scalars-only contract as `py_to_tagvalue`, for `state.set`. A
/// separate function (not a `TagValue` reuse) because the scratch map is
/// `serde_json::Value` — it doesn't need `TagQuality`/scaling, just something
/// that survives a round trip through `json_to_py`.
fn py_to_json(any: &Bound<'_, PyAny>) -> PyResult<serde_json::Value> {
    if let Ok(b) = any.extract::<bool>() {
        return Ok(serde_json::Value::Bool(b));
    }
    if let Ok(i) = any.extract::<i64>() {
        return Ok(serde_json::Value::Number(i.into()));
    }
    if let Ok(f) = any.extract::<f64>() {
        return Ok(serde_json::Number::from_f64(f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null));
    }
    if let Ok(s) = any.extract::<String>() {
        return Ok(serde_json::Value::String(s));
    }
    Err(PyErr::new::<pyo3::exceptions::PyTypeError, _>(
        "state.set: value must be bool, int, float or str",
    ))
}

/// Owns the bindings the runtime exposes to scripts. Cloneable cheaply
/// (two Arcs + a bool flag); each `execute` call runs in its own GIL session.
#[derive(Clone)]
pub struct Engine {
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    sandbox: Arc<AtomicBool>,
    timeout: Duration,
    /// Backs the `send_telegram(text)` binding. Interior-mutable + shared across
    /// clones so the sink can be (re)set at runtime on the shared engine used by
    /// functions. `None` inside = Telegram not configured.
    telegram_tx: Arc<Mutex<Option<mpsc::UnboundedSender<String>>>>,
    /// Le chiavi della tabella lingue del progetto aperto, per `tr(chiave)`.
    ///
    /// Solo le **chiavi**, non le traduzioni: `tr` non traduce, restituisce un
    /// riferimento (vedi `Traduttore`). Servono a dire subito «questa chiave non
    /// esiste» invece di lasciare che il token compaia su un pannello.
    ///
    /// Interior-mutable come `telegram_tx`, e per lo stesso motivo: il motore
    /// condiviso dietro `AppState.py` sopravvive al cambio progetto.
    chiavi_lingua: Arc<Mutex<Vec<String>>>,
    /// T-69: backs `uptime_ms()`/`delta_ms()`/`state.get`/`state.set`, keyed by
    /// the caller-supplied `identity` (a global script's own id, or a
    /// function's name — see `execute_with_args`). One entry per identity, not
    /// one per `Engine`: the shared engine behind `AppState.py` serves *every*
    /// project function through the same instance (`hmi-web/src/router.rs`,
    /// `run_function`), so without a key `delta_ms()` from one function would
    /// reflect the last call to *any* function. Global scripts get their own
    /// `Engine` each (`GlobalScriptSupervisor::start`) — `functions_engine`
    /// below is what keeps a FUNCTION's own state out of this map.
    states: Arc<Mutex<std::collections::HashMap<String, ScriptState>>>,
    /// T-69 fase C: backs the `functions.run(name, **kwargs)` binding.
    /// Interior-mutable like `telegram_tx` — `None` means "not wired up in
    /// this context" (the shared engine behind `AppState.py`, used by
    /// press-handlers/`POST /api/script/run`, never gets one: a function
    /// calling another function isn't today's ask, and leaving it unset
    /// is what makes the guard in `FunctionsApi::run` fire for real — see
    /// `functions_engine` below for why it fires reliably now).
    /// `GlobalScriptSupervisor::start` sets this on each script's own engine.
    functions: Arc<Mutex<Option<FunctionsRegistry>>>,
    /// T-69 fase C, corretto in questa sessione: l'Engine su cui gira
    /// DAVVERO il codice della funzione chiamata da `functions.run(...)`.
    /// `None` (il caso di `AppState.py`) significa "sono io stesso il
    /// canonico" — `execute_with_args` ricade su `self.clone()`.
    ///
    /// Prima di questo campo, `functions.run` eseguiva SEMPRE sul motore
    /// CHIAMANTE (`self.clone()`, non un secondo motore nonostante il
    /// commento dicesse il contrario). Per uno script globale questo è il
    /// suo Engine PRIVATO (`GlobalScriptSupervisor::start` ne crea uno per
    /// script) — diverso sia dall'Engine di un altro script sia da
    /// `AppState.py` usato da un pulsante/`POST /api/script/run/:name`. Tre
    /// mappe `states` distinte per la stessa identità "nome_funzione":
    /// nessuna condivisione reale, contro quanto promesso. Scoperto
    /// costruendo il template di collaudo di T-69: un contatore alimentato
    /// sia da un pulsante sia da `functions.run` non tornava mai lo stesso
    /// numero.
    ///
    /// `GlobalScriptSupervisor::start` imposta questo campo sull'Engine
    /// PRIVATO di ogni script puntandolo al motore CANONICO (`AppState.py`,
    /// che qui resta `None`): `functions.run` esegue quindi sempre sullo
    /// stesso Engine che un pulsante/l'HTTP userebbero, `states` condivisa
    /// per davvero. Effetto collaterale voluto: il motore canonico non ha
    /// mai un registro (`functions` resta `None` lì), quindi una funzione
    /// invocata così non può a sua volta chiamare `functions.run` — lo
    /// stesso guardrail di prima, ma che ora scatta sul serio anche quando
    /// il chiamante è uno script con un registro configurato (prima
    /// ereditava il registro del chiamante ed eludeva il divieto).
    functions_engine: Arc<Mutex<Option<Engine>>>,
}

/// Per-identity bookkeeping for the T-69 clock/state bindings.
struct ScriptState {
    /// Set the first time this identity is seen — backs `uptime_ms()`. Not the
    /// process start time: an `Engine` doesn't know when the whole runtime
    /// started, and threading that through would be more plumbing for a
    /// number that's already useful defined as "since this script/function
    /// first ran".
    first_seen: Instant,
    /// `None` on the very first invocation — `delta_ms()` returns 0 in that
    /// case (decided 2026-09-14): a ramp written as `pos += delta_ms/period`
    /// stays put on the first tick instead of jumping, no script-side check
    /// needed.
    last_invocation: Option<Instant>,
    /// Backs `state.get`/`state.set`. A separate `Arc<Mutex<...>>` (not just a
    /// plain field on `ScriptState`) so it can be handed into `run_in_python`
    /// — which runs on a different thread via `spawn_blocking` — without
    /// holding the outer `states` lock for the whole script execution.
    scratch: Arc<Mutex<std::collections::HashMap<String, serde_json::Value>>>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    /// Sandboxing flag for this run — informational, mostly for the UI.
    pub sandboxed: bool,
}

/// La sandbox è obbligatoria? (CRA, onda 1, 15-10-2026.) La imposta il binario
/// `sws-runtime` all'avvio: vero, salvo la deroga esplicita di sviluppo
/// `HMI_SCRIPT_SENZA_SANDBOX=1`. I test delle librerie non la toccano e restano
/// come prima. Un interruttore di processo e non un campo dell'`Engine` perché
/// i motori nascono in più punti (runtime, script globali), e la regola è una.
static SANDBOX_OBBLIGATORIA: AtomicBool = AtomicBool::new(false);

pub fn imposta_sandbox_obbligatoria(si: bool) {
    SANDBOX_OBBLIGATORIA.store(si, Ordering::Relaxed);
}

pub fn sandbox_obbligatoria() -> bool {
    SANDBOX_OBBLIGATORIA.load(Ordering::Relaxed)
}

/// Il messaggio quando uno script non parte perché la sandbox manca.
pub const MOTIVO_SENZA_SANDBOX: &str =
    "script non eseguito: RestrictedPython non è installato, e senza sandbox \
uno script avrebbe pieni privilegi sul dispositivo. L'immagine ufficiale lo contiene; \
per lo sviluppo si può derogare con HMI_SCRIPT_SENZA_SANDBOX=1";

impl Engine {
    pub fn new(db: Arc<TagDb>, bus: Arc<TagWriteBus>) -> Self {
        let timeout_ms = std::env::var("HMI_SCRIPT_TIMEOUT_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_TIMEOUT_MS);
        let sandbox = probe_restricted_python();
        if sandbox {
            info!(
                timeout_ms,
                "pyscript: RestrictedPython available — scripts will run sandboxed"
            );
        } else {
            warn!(
                timeout_ms,
                "pyscript: RestrictedPython NOT available — scripts run with full \
                privileges (install with `pip install RestrictedPython` to enable sandboxing)"
            );
        }
        Self {
            db,
            bus,
            sandbox: Arc::new(AtomicBool::new(sandbox)),
            timeout: Duration::from_millis(timeout_ms),
            telegram_tx: Arc::new(Mutex::new(None)),
            chiavi_lingua: Arc::new(Mutex::new(Vec::new())),
            states: Arc::new(Mutex::new(std::collections::HashMap::new())),
            functions: Arc::new(Mutex::new(None)),
            functions_engine: Arc::new(Mutex::new(None)),
        }
    }

    /// Set (or clear) the Telegram sink backing the `send_telegram(text)`
    /// binding. Interior-mutable: takes `&self` so the shared engine (functions)
    /// can be updated at project open / notifications save.
    pub fn set_telegram_sink(&self, tx: Option<mpsc::UnboundedSender<String>>) {
        if let Ok(mut guard) = self.telegram_tx.lock() {
            *guard = tx;
        }
    }

    /// Le chiavi della tabella lingue del progetto aperto. Si richiama
    /// all'apertura, come `set_telegram_sink`.
    pub fn set_chiavi_lingua(&self, chiavi: Vec<String>) {
        if let Ok(mut guard) = self.chiavi_lingua.lock() {
            *guard = chiavi;
        }
    }

    /// Set (or clear) the registry backing `functions.run(name, **kwargs)`
    /// (T-69 fase C). Interior-mutable for the same reason as
    /// `set_telegram_sink` — `GlobalScriptSupervisor::start` calls this right
    /// after building each script's own `Engine`.
    pub fn set_functions_registry(&self, registry: Option<FunctionsRegistry>) {
        if let Ok(mut guard) = self.functions.lock() {
            *guard = registry;
        }
    }

    /// Set (or clear) l'Engine canonico su cui `functions.run(...)` esegue
    /// davvero il codice della funzione chiamata — vedi il commento sul campo
    /// `functions_engine`. `GlobalScriptSupervisor::start` lo imposta su ogni
    /// Engine privato di script puntandolo ad `AppState.py`; `AppState.py`
    /// stesso lo lascia `None` (è già il canonico).
    pub fn set_functions_engine(&self, engine: Option<Engine>) {
        if let Ok(mut guard) = self.functions_engine.lock() {
            *guard = engine;
        }
    }

    /// True if scripts are compiled+exec'd through RestrictedPython.
    pub fn is_sandboxed(&self) -> bool {
        self.sandbox.load(Ordering::Relaxed)
    }

    /// Execute `code` and return its captured stdout/stderr.
    /// On a Python error, returns Err(msg) with the formatted traceback.
    /// On a wall-clock timeout (`HMI_SCRIPT_TIMEOUT_MS`), returns Err(...).
    ///
    /// `identity` keys the T-69 clock/state bindings (`uptime_ms()`,
    /// `delta_ms()`, `state.get`/`state.set`) — a global script's own id, or a
    /// function's name. Callers that don't care about those bindings (none
    /// today) can pass any stable string; it never affects tags/output.
    pub async fn execute(&self, code: String, identity: &str) -> Result<ExecOutput, String> {
        self.execute_with_args(code, serde_json::Map::new(), identity)
            .await
    }

    /// Same as `execute` but additionally injects `args` as Python globals
    /// before running the body. Each value is converted to its natural
    /// Python type (bool / int / float / str); other JSON shapes are
    /// coerced to their string form.
    pub async fn execute_with_args(
        &self,
        code: String,
        args: serde_json::Map<String, serde_json::Value>,
        identity: &str,
    ) -> Result<ExecOutput, String> {
        let handle = Handle::current();
        let db = self.db.clone();
        let bus = self.bus.clone();
        let sandbox = self.is_sandboxed();
        if !sandbox && sandbox_obbligatoria() {
            return Err(MOTIVO_SENZA_SANDBOX.to_string());
        }
        let timeout = self.timeout;
        let telegram = self.telegram_tx.lock().ok().and_then(|g| g.clone());
        // L'`Arc` e non una copia: il progetto può cambiare mentre uno script
        // gira, e `tr()` deve vedere le chiavi di adesso.
        let chiavi_lingua = self.chiavi_lingua.clone();
        let functions = self.functions.lock().ok().and_then(|g| g.clone());
        // T-69 fase C, corretto in questa sessione: `functions.run(...)`
        // esegue il codice della funzione chiamata sul motore CANONICO
        // (`functions_engine`, impostato da `GlobalScriptSupervisor::start`
        // su `AppState.py`), non su questo Engine — altrimenti ogni script
        // globale (con un Engine privato tutto suo) avrebbe una propria copia
        // isolata dello stato della funzione, mai condivisa né con un
        // pulsante/HTTP né con un altro script. `unwrap_or_else(self.clone)`
        // è il caso di `AppState.py` stesso: lì `functions_engine` resta
        // `None` perché è già il canonico.
        let engine_for_functions = self
            .functions_engine
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_else(|| self.clone());

        // T-69: snapshot this invocation's clock values and hand out the
        // scratch map for `identity` *before* spawning — recording "now" here
        // (not after the script finishes) is what makes `delta_ms()` measure
        // time between invocations rather than time between an invocation's
        // start and the previous one's end.
        let now = Instant::now();
        let (uptime_ms, delta_ms, scratch) = {
            let mut states = self.states.lock().unwrap_or_else(|e| e.into_inner());
            let entry = states
                .entry(identity.to_string())
                .or_insert_with(|| ScriptState {
                    first_seen: now,
                    last_invocation: None,
                    scratch: Arc::new(Mutex::new(std::collections::HashMap::new())),
                });
            let uptime_ms = now.duration_since(entry.first_seen).as_millis() as i64;
            let delta_ms = entry
                .last_invocation
                .map(|t| now.duration_since(t).as_millis() as i64)
                .unwrap_or(0);
            entry.last_invocation = Some(now);
            (uptime_ms, delta_ms, entry.scratch.clone())
        };
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let work = tokio::task::spawn_blocking(move || {
            run_in_python(
                db,
                bus,
                handle,
                sandbox,
                code,
                args,
                timeout,
                telegram,
                chiavi_lingua,
                now_ms,
                uptime_ms,
                delta_ms,
                scratch,
                functions,
                engine_for_functions,
            )
        });

        match tokio::time::timeout(timeout, work).await {
            Ok(Ok(Ok(out))) => {
                // Un'esecuzione riuscita e muta non è una notizia: uno script
                // globale a intervallo di 1 s ne produrrebbe **86.400 al
                // giorno**, tutte identiche, e sommergerebbe qualunque altra
                // riga. È successo davvero: il log di un'installazione sul
                // dispositivo risultava illeggibile, interlacciato una riga sì
                // e una no con questa (2026-08-28) — la stessa famiglia del
                // difetto Q24, dove un avviso ripetuto cancellava le righe
                // d'avvio del viewer.
                //
                // Resta a `info` quando lo script ha **stampato qualcosa**:
                // lì c'è del contenuto che qualcuno ha voluto mettere, e
                // tacerlo sarebbe perdere l'unica traccia di un `print` di
                // diagnosi. Il fallimento resta `warn` qui sotto, sempre.
                //
                // Dal 05-11-2026 (L0) la riga porta il testo stampato e il nome
                // di chi l'ha stampato: prima diceva solo quanti byte, e il
                // `print` di una funzione non arrivava da nessuna parte se non
                // nella risposta HTTP. Il testo si tronca: un `for` che stampa a
                // ogni giro non deve diventare una riga di megabyte.
                if out.stdout.is_empty() {
                    debug!(nome = %identity, "python script ran cleanly");
                } else {
                    info!(nome = %identity, testo = %testo_per_il_log(&out.stdout), "print");
                }
                Ok(out)
            }
            Ok(Ok(Err(RunFailure {
                message: msg,
                stdout,
            }))) => {
                // What the script printed before failing goes to the log like
                // the `print` of a clean run, with the same name: it is the
                // diagnosis someone put there for this very case.
                if !stdout.is_empty() {
                    info!(nome = %identity, testo = %testo_per_il_log(&stdout), "print");
                }
                // `debug` e non `warn`: l'errore torna comunque al chiamante, e
                // **tutti e due** i chiamanti lo mostrano già.
                // `global_scripts::exec_once` lo registra a ERROR (strozzato per
                // ripetizione), e `POST /api/script/run/:name` lo restituisce nella
                // risposta HTTP, dove l'IDE lo mette sotto gli occhi di chi ha
                // premuto il pulsante.
                //
                // Qui era una terza copia, e su uno script a intervallo di 1 s
                // raddoppiava l'inondazione: due righe al secondo per lo stesso
                // guasto, per sempre (visto sul WP630 il 2026-08-28, con un
                // progetto il cui `import` la sandbox blocca).
                debug!("python script failed: {msg}");
                Err(msg)
            }
            Ok(Err(e)) => Err(format!("python task panicked: {e}")),
            Err(_) => Err(format!("script timed out after {} ms", timeout.as_millis())),
        }
    }
}

/// Quanto di un `print` finisce in una riga di log.
const LOG_PRINT_MAX: usize = 2_000;

fn testo_per_il_log(stdout: &str) -> String {
    let t = stdout.trim_end();
    if t.len() <= LOG_PRINT_MAX {
        return t.to_string();
    }
    let mut fine = LOG_PRINT_MAX;
    while !t.is_char_boundary(fine) {
        fine -= 1;
    }
    format!("{}… (altri {} byte)", &t[..fine], t.len() - fine)
}

/// Python harness used by `eval_expressions`.
///
/// Uses the `ast` module to make the value of the expression the result:
///  - single-line expressions → assigned directly
///  - multi-line blocks ending with an expression → that expression is captured
///  - multi-line blocks ending with `if/else` → the last Expr in each branch
///    is captured (handles `if cond: val_a else: val_b` patterns)
///
/// Without this, naïvely prepending an assignment to a multi-line block would
/// capture only the first assignment (e.g. a list literal), not the intended
/// result. The result goes in `sws_expression_result`: RestrictedPython
/// refuses names that start with `_`.
///
/// **A tag expression is a subset of Python, in the sandbox** (18-11-2026, CRA
/// session 2, decision D7). Until then it ran with `exec` and every builtin:
/// whoever could edit a project could run any code in the runtime, read its
/// environment and, in the cloud, the gateway's secret. Now:
///  - only the nodes a computed value needs ([`EXPR_NODES`]): no import, loop,
///    function, lambda, class, `try`, `with`, comprehension, `+=`, and no name
///    that starts with `_` or `sws_`. Without loops an expression always ends,
///    so it needs no trace function and no deadline, which cost CPU on a Tiny
///    TY;
///  - only the builtins of [`EXPR_BUILTINS`], in every mode: no `range`, no
///    `pow`, no `getattr`;
///  - no attribute that starts with `_`, and none of [`EXPR_REFUSED_ATTRIBUTES`]
///    (`str.format` walks into hidden attributes; the padding methods allocate
///    whatever width they are given);
///  - `**`, `<<`, `*`, `%`, `round` and the format specs of f-strings and
///    `format` go through guards that refuse a result too large to be a tag
///    value (`10 ** 10 ** 10` would hold the interpreter for hours, with no way
///    to stop it). They stop the one-step blow-ups that can be typed by
///    mistake, not every chain of operations: in the cloud the container's
///    limits bound what is left, on a device whoever edits the project already
///    has the device;
///  - nested values (`tags["motor"]["speed"]`, arrays) are read-only, so an
///    expression cannot change what the next one in the round reads;
///  - compiled by RestrictedPython, with its `safer_getattr` (raising on a
///    missing attribute instead of giving `None`);
///  - without RestrictedPython the expression does not run, unless the
///    development exemption `HMI_SCRIPT_SENZA_SANDBOX=1` is on: then it runs
///    as plain Python, with the same nodes, builtins and guards.
///
/// The compiled code is kept by text and mode (17-11-2026): parsing and
/// compiling the same eight expressions ten times a second kept a Tiny TY at
/// 67 % CPU. A refused or malformed expression is kept too, with its error, so
/// that it is not parsed again at every change. The cache is emptied when it
/// grows past what a project can hold, so that expressions edited many times
/// do not pile up.
const EVAL_HARNESS: &str = r#"
import ast as __ast
import builtins as __b
import re as __re
import types as __types
import warnings as __w
__sws_expr_cache = {}

try:
    from RestrictedPython import compile_restricted as __compile_restricted
    from RestrictedPython.Guards import (safer_getattr as __safer_getattr,
        guarded_unpack_sequence as __unpack, guarded_iter_unpack_sequence as __iter_unpack)
    from RestrictedPython.Eval import default_guarded_getiter as __getiter
    __sws_restricted = True
except ImportError:
    __sws_restricted = False

__MISSING = object()

def __getattr_strict(o, name):
    # `safer_getattr` gives `None` for a missing attribute: a typo would
    # surface later, as "NoneType is not callable".
    v = __safer_getattr(o, name, __MISSING)
    if v is __MISSING:
        raise AttributeError(f'{type(o).__name__!r} object has no attribute {name!r}')
    return v

# ── Guards: a result too large to be a tag value is refused ──────────────────
__MAX_BITS = 100_000
__MAX_LEN = 1_000_000
__MAX_SPEC = 1_000

def sws_pow(a, b):
    if (isinstance(a, int) and isinstance(b, int) and b > 0 and abs(a) > 1
            and a.bit_length() * b > __MAX_BITS):
        raise ValueError('** gives a number too large for a tag expression')
    return a ** b

def sws_shift(a, b):
    if isinstance(a, int) and isinstance(b, int) and a != 0 and b > __MAX_BITS:
        raise ValueError('<< gives a number too large for a tag expression')
    return a << b

def __too_long(seq, n):
    return (isinstance(seq, (str, bytes, list, tuple)) and isinstance(n, int)
            and len(seq) * n > __MAX_LEN)

def sws_mul(a, b):
    if __too_long(a, b) or __too_long(b, a):
        raise ValueError('* gives a value too long for a tag expression')
    return a * b

def sws_mod(a, b):
    if isinstance(a, (str, bytes)):
        raise TypeError('% formatting is not available in a tag expression: use an f-string')
    return a % b

def __check_spec(spec):
    if any(int(d) > __MAX_SPEC for d in __re.findall(r'\d+', spec)):
        raise ValueError(f'the format {spec!r} is too wide for a tag expression')

def sws_format(value, spec='', conversion=-1):
    if conversion == 115:
        value = str(value)
    elif conversion == 114:
        value = repr(value)
    elif conversion == 97:
        value = ascii(value)
    __check_spec(str(spec))
    return format(value, spec)

def __round(number, ndigits=None):
    if ndigits is not None and isinstance(ndigits, int) and abs(ndigits) > __MAX_SPEC:
        raise ValueError('round with too many digits for a tag expression')
    return round(number, ndigits)

__ebuiltins = {n: getattr(__b, n) for n in __sws_expr_builtins__}
__ebuiltins['round'] = __round
__ebuiltins['format'] = sws_format
__GUARDS = {'sws_pow': sws_pow, 'sws_shift': sws_shift, 'sws_mul': sws_mul,
            'sws_mod': sws_mod, 'sws_format': sws_format}

__ALLOWED = tuple(getattr(__ast, n) for n in __sws_expr_nodes__ if hasattr(__ast, n)) + (
    __ast.operator, __ast.unaryop, __ast.boolop, __ast.cmpop, __ast.expr_context)
__REFUSED_ATTRS = frozenset(__sws_expr_refused_attributes__)

def __check(tree):
    for node in __ast.walk(tree):
        if not isinstance(node, __ALLOWED):
            line = getattr(node, 'lineno', None)
            where = f' (line {line})' if line else ''
            raise SyntaxError(f'{type(node).__name__} is not allowed in a tag expression{where}')
        if isinstance(node, __ast.Name) and node.id.startswith(('_', 'sws_')):
            raise SyntaxError(f'the name {node.id} is not allowed in a tag expression')
        if isinstance(node, __ast.Attribute) and (
                node.attr.startswith('_') or node.attr in __REFUSED_ATTRS):
            hint = ': use an f-string' if node.attr in ('format', 'format_map') else ''
            raise SyntaxError(f'the attribute {node.attr} is not allowed in a tag expression{hint}')

# Inside a class body every `__name` is mangled, the module aliases too.
_A = __ast

class __Guard(_A.NodeTransformer):
    OPS = {_A.Pow: 'sws_pow', _A.LShift: 'sws_shift', _A.Mult: 'sws_mul', _A.Mod: 'sws_mod'}

    def visit_BinOp(self, node):
        self.generic_visit(node)
        guard = self.OPS.get(type(node.op))
        if guard is None:
            return node
        call = _A.Call(func=_A.Name(id=guard, ctx=_A.Load()),
                       args=[node.left, node.right], keywords=[])
        return _A.copy_location(call, node)

    def visit_FormattedValue(self, node):
        self.generic_visit(node)
        if node.format_spec is None:
            return node
        call = _A.Call(func=_A.Name(id='sws_format', ctx=_A.Load()),
                       args=[node.value, node.format_spec, _A.Constant(node.conversion)],
                       keywords=[])
        _A.copy_location(call, node)
        return _A.copy_location(
            _A.FormattedValue(value=call, conversion=-1, format_spec=None), node)

def __inject(stmts):
    if not stmts:
        return
    last = stmts[-1]
    if isinstance(last, __ast.Expr):
        stmts[-1] = __ast.Assign(
            targets=[__ast.Name(id='sws_expression_result', ctx=__ast.Store())],
            value=last.value,
            lineno=last.lineno, col_offset=0,
            end_lineno=getattr(last, 'end_lineno', last.lineno),
            end_col_offset=getattr(last, 'end_col_offset', 0))
    elif isinstance(last, __ast.If):
        __inject(last.body)
        __inject(last.orelse)

def __sws_compile(src, restricted):
    key = (restricted, src)
    hit = __sws_expr_cache.get(key)
    if hit is None:
        try:
            tree = __ast.parse(src, mode='exec')
            __check(tree)
            tree = __Guard().visit(tree)
            __inject(tree.body)
            __ast.fix_missing_locations(tree)
            if restricted:
                with __w.catch_warnings():
                    __w.simplefilter('ignore')
                    code = __compile_restricted(tree, '<expr>', 'exec')
            else:
                code = compile(tree, '<expr>', 'exec')
            hit = (True, code)
        except Exception as e:
            hit = (False, (type(e), str(e)))
        if len(__sws_expr_cache) >= 2000:
            __sws_expr_cache.clear()
        __sws_expr_cache[key] = hit
    ok, value = hit
    if ok:
        return value
    cls, msg = value
    try:
        err = cls(msg)
    except Exception:
        err = SyntaxError(msg)
    raise err

def __freeze(v):
    if isinstance(v, dict):
        return __types.MappingProxyType({k: __freeze(x) for k, x in v.items()})
    if isinstance(v, list):
        return tuple(__freeze(x) for x in v)
    return v

def __sws_freeze(tags):
    # Once per round: the nested values are shared by every expression.
    return {k: __freeze(v) if isinstance(v, (dict, list)) else v for k, v in tags.items()}

def __sws_run(src, tags, mandatory):
    restricted = __sws_restricted
    if not restricted and mandatory:
        raise RuntimeError(
            'tag expression not evaluated: RestrictedPython is not installed, and without the sandbox '
            'an expression would have full privileges (HMI_SCRIPT_SENZA_SANDBOX=1 allows it on '
            'development machines)')
    # A copy per expression: one that changes `tags` does not touch the next.
    g = {'__builtins__': __ebuiltins, 'tags': dict(tags)}
    g.update(__GUARDS)
    if restricted:
        g.update({
            '_getattr_': __getattr_strict,
            '_getitem_': lambda o, k: o[k],
            '_write_': lambda x: x,
            '_getiter_': __getiter,
            '_unpack_sequence_': __unpack,
            '_iter_unpack_sequence_': __iter_unpack,
        })
    exec(__sws_compile(src, restricted), g)
    if 'sws_expression_result' not in g:
        return (False, None)
    return (True, g['sws_expression_result'])
"#;

/// The `ast` nodes a tag expression may contain (decision D7): what a
/// computed value needs. Operators, comparison operators and contexts are
/// always allowed; anything else is refused with its name.
const EXPR_NODES: &[&str] = &[
    "Module",
    "Expr",
    "Assign",
    "If",
    "Pass",
    "Name",
    "Constant",
    "BinOp",
    "UnaryOp",
    "BoolOp",
    "Compare",
    "IfExp",
    "Call",
    "keyword",
    "Subscript",
    "Slice",
    "Index",
    "Tuple",
    "List",
    "Dict",
    "Set",
    "Attribute",
    "JoinedStr",
    "FormattedValue",
];

/// The builtins a tag expression may call (decision D7), the same with or
/// without RestrictedPython. What the projects use (`round`, `min`, `max`,
/// `int`, `abs`, `sum`, `len`) and its neighbours; not `range`, which with
/// `list` or `sum` fills memory or holds the CPU, and not `pow`, whose third
/// form and huge exponents the `**` guard would not see. `round` and `format`
/// are guarded.
pub const EXPR_BUILTINS: &[&str] = &[
    "abs",
    "all",
    "any",
    "bin",
    "bool",
    "chr",
    "dict",
    "divmod",
    "enumerate",
    "float",
    "format",
    "hex",
    "int",
    "isinstance",
    "len",
    "list",
    "map",
    "max",
    "min",
    "oct",
    "ord",
    "reversed",
    "round",
    "set",
    "sorted",
    "str",
    "sum",
    "tuple",
    "zip",
];

/// Attributes a tag expression may not use, whatever the object: `format` and
/// `format_map` walk into hidden attributes, the others allocate the width or
/// length they are given.
pub const EXPR_REFUSED_ATTRIBUTES: &[&str] = &[
    "format",
    "format_map",
    "ljust",
    "rjust",
    "center",
    "zfill",
    "expandtabs",
    "to_bytes",
];

/// The harness's namespace, run once: `__sws_run` and its cache live here.
static EXPR_HARNESS: PyOnceLock<Py<PyDict>> = PyOnceLock::new();

fn expr_result_to_tagvalue(result: &Bound<'_, PyAny>) -> Result<TagValue, String> {
    // bool must be checked before i64 (Python bool is a subclass of int)
    if let Ok(b) = result.extract::<bool>() {
        Ok(TagValue::Bool(b))
    } else if let Ok(i) = result.extract::<i64>() {
        Ok(TagValue::Int(i))
    } else if let Ok(f) = result.extract::<f64>() {
        Ok(TagValue::Float(f))
    } else if let Ok(s) = result.extract::<String>() {
        Ok(TagValue::Str(s))
    } else {
        Err(format!(
            "expression result has unsupported Python type: {}",
            result
                .get_type()
                .name()
                .map(|s| s.to_string())
                .unwrap_or_else(|_| "?".into())
        ))
    }
}

/// Evaluate a Python expression `expr` with `tags` bound to a dict snapshot
/// of current tag values.  Returns the expression result coerced to a
/// `TagValue`, or an error string on Python failure.
///
/// Supports both single-line expressions and multi-line code blocks (see
/// `EVAL_HARNESS`). The last expression or if/else branch value is used as
/// the result. Runs in a `spawn_blocking` thread.
pub async fn eval_expression(
    expr: String,
    snapshot: std::collections::HashMap<String, TagValue>,
) -> Result<TagValue, String> {
    eval_expressions(vec![expr], snapshot)
        .await
        .pop()
        .unwrap_or_else(|| Err("no result".to_string()))
}

/// Evaluate several expressions against the same snapshot, in one
/// `spawn_blocking` and one Python session: the `tags` dict is built once,
/// the code of each expression is compiled once and kept. One result per
/// expression, in order; an expression that fails does not stop the others.
pub async fn eval_expressions(
    exprs: Vec<String>,
    snapshot: std::collections::HashMap<String, TagValue>,
) -> Vec<Result<TagValue, String>> {
    eval_expressions_with(exprs, snapshot, |v| v).await
}

/// [`eval_expressions`] on a snapshot of anything that holds a value: the
/// derived round hands over its `TagState`s as they are, without copying the
/// values out (rc.30; the TY570 runs this every 100 ms).
pub(crate) async fn eval_expressions_with<V: Send + 'static>(
    exprs: Vec<String>,
    snapshot: std::collections::HashMap<String, V>,
    value_of: fn(&V) -> &TagValue,
) -> Vec<Result<TagValue, String>> {
    let n = exprs.len();
    // Read here, on the caller's thread: the rule is the process's.
    let mandatory = sandbox_obbligatoria();
    let work = tokio::task::spawn_blocking(move || {
        Python::attach(|py| -> Result<Vec<Result<TagValue, String>>, String> {
            let ns = EXPR_HARNESS
                .get_or_try_init(py, || -> PyResult<Py<PyDict>> {
                    let ns = PyDict::new(py);
                    ns.set_item("__sws_expr_builtins__", EXPR_BUILTINS.to_vec())?;
                    ns.set_item("__sws_expr_nodes__", EXPR_NODES.to_vec())?;
                    ns.set_item(
                        "__sws_expr_refused_attributes__",
                        EXPR_REFUSED_ATTRIBUTES.to_vec(),
                    )?;
                    let code = std::ffi::CString::new(EVAL_HARNESS).map_err(|e| {
                        PyErr::new::<pyo3::exceptions::PyValueError, _>(e.to_string())
                    })?;
                    py.run(code.as_c_str(), Some(&ns), None)?;
                    Ok(ns.unbind())
                })
                .map_err(|e| e.to_string())?
                .bind(py);
            let run = ns
                .get_item("__sws_run")
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "harness without __sws_run".to_string())?;
            let tags_dict = PyDict::new(py);
            for (k, v) in &snapshot {
                let py_v: Py<PyAny> = tag_value_to_py(py, value_of(v));
                tags_dict.set_item(k, py_v).map_err(|e| e.to_string())?;
            }
            let tags_dict = ns
                .get_item("__sws_freeze")
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "harness without __sws_freeze".to_string())?
                .call1((&tags_dict,))
                .map_err(|e| e.to_string())?;
            Ok(exprs
                .iter()
                .map(|src| {
                    let out = run
                        .call1((src, &tags_dict, mandatory))
                        .map_err(|e| e.to_string())?;
                    let (has, value): (bool, Bound<'_, PyAny>) =
                        out.extract().map_err(|e: PyErr| e.to_string())?;
                    if !has {
                        return Err(
                            "expression returned no value — last statement must be an expression"
                                .to_string(),
                        );
                    }
                    expr_result_to_tagvalue(&value)
                })
                .collect())
        })
    });
    match work.await {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => (0..n).map(|_| Err(e.clone())).collect(),
        Err(e) => (0..n)
            .map(|_| Err(format!("eval task panicked: {e}")))
            .collect(),
    }
}

/// The tags an expression reads by name: `tags["x"]`, `tags['x']` and
/// `tags.get("x")`. `None` when it also reads them in another way (a name in
/// a variable, a loop over `tags`): such an expression is evaluated at every
/// change, as before.
///
/// `#` comments are not read (rc.30, test of the rc.29, 23-11-2026): these
/// names also decide the quality of the derived tag, and a `tags['old']`
/// left in a comment would keep it Bad for ever.
pub fn expression_reads(expr: &str) -> Option<Vec<String>> {
    let text = without_comments(expr);
    let expr: &str = &text;
    let b = expr.as_bytes();
    let mut reads = Vec::new();
    let mut uses = 0usize;
    let mut i = 0usize;
    while let Some(off) = expr[i..].find("tags") {
        let at = i + off;
        i = at + 4;
        let before_ok = at == 0 || !(b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_');
        let after_ok = i >= b.len() || !(b[i].is_ascii_alphanumeric() || b[i] == b'_');
        if !before_ok || !after_ok {
            continue;
        }
        uses += 1;
        let rest = expr[i..].trim_start();
        let rest = if let Some(r) = rest.strip_prefix('[') {
            r
        } else if let Some(r) = rest.strip_prefix(".get(") {
            r
        } else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        let Some(end) = rest[1..].find(q) else {
            continue;
        };
        reads.push(rest[1..1 + end].to_string());
    }
    (reads.len() == uses).then_some(reads)
}

/// The text of an expression with its `#` comments blanked out, byte for
/// byte. Strings are kept whole — an f-string reads tags too — and a `#`
/// inside one is not a comment.
fn without_comments(expr: &str) -> std::borrow::Cow<'_, str> {
    if !expr.contains('#') {
        return std::borrow::Cow::Borrowed(expr);
    }
    let b = expr.as_bytes();
    let mut out = b.to_vec();
    // The quote that closes the string we are in, and whether it is triple.
    let mut quote: Option<(u8, bool)> = None;
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some((q, triple)) => {
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == b'\n' && !triple {
                    // An unclosed one-line string: Python refuses it anyway.
                    quote = None;
                } else if c == q && (!triple || b[i..].starts_with(&[q, q, q])) {
                    quote = None;
                    if triple {
                        i += 3;
                        continue;
                    }
                }
                i += 1;
            }
            None if c == b'#' => {
                // A newline is never inside a multi-byte character: the
                // blanked text stays valid UTF-8.
                while i < b.len() && b[i] != b'\n' {
                    out[i] = b' ';
                    i += 1;
                }
            }
            None if c == b'\'' || c == b'"' => {
                let triple = b[i..].starts_with(&[c, c, c]);
                quote = Some((c, triple));
                i += if triple { 3 } else { 1 };
            }
            None => i += 1,
        }
    }
    match String::from_utf8(out) {
        Ok(s) => std::borrow::Cow::Owned(s),
        Err(_) => std::borrow::Cow::Borrowed(expr),
    }
}

/// Whether a change of tag `changed` can change what an expression reads.
/// A path and its root count both ways: `motore1.velocita` changes what
/// `tags["motore1"]` reads, and `motore1` what `tags["motore1.velocita"]`
/// does.
pub fn reads_changed(reads: &[String], changed: &str) -> bool {
    let under = |a: &str, b: &str| {
        a == b
            || a.strip_prefix(b)
                .is_some_and(|r| r.starts_with('.') || r.starts_with('['))
    };
    reads.iter().any(|r| under(changed, r) || under(r, changed))
}

fn probe_restricted_python() -> bool {
    Python::attach(|py| py.import("RestrictedPython").is_ok())
}

#[allow(clippy::too_many_arguments)]
fn run_in_python(
    db: Arc<TagDb>,
    bus: Arc<TagWriteBus>,
    handle: Handle,
    sandbox: bool,
    user_source: String,
    args: serde_json::Map<String, serde_json::Value>,
    timeout: Duration,
    telegram_tx: Option<mpsc::UnboundedSender<String>>,
    // Le chiavi della tabella lingue, per `tr()`. Condivise con l'Engine e non
    // copiate: il progetto può cambiare mentre uno script gira.
    chiavi_lingua: Arc<Mutex<Vec<String>>>,
    now_ms: i64,
    uptime_ms: i64,
    delta_ms: i64,
    scratch: Arc<Mutex<std::collections::HashMap<String, serde_json::Value>>>,
    functions_registry: Option<FunctionsRegistry>,
    engine_for_functions: Engine,
) -> Result<ExecOutput, RunFailure> {
    // Arm the kill switch: past this instant the Python trace function raises
    // KeyboardInterrupt.
    let scadenza = Instant::now() + timeout;
    // Who ran it (22-11-2026): the router puts it under a name no parameter
    // may have (a leading underscore is refused), and it becomes `user`.
    let mut args = args;
    let caller = args.remove(CALLER_ARG);

    Python::attach(|py| -> PyResult<Result<ExecOutput, RunFailure>> {
        let user_obj: Py<PyAny> = match caller.as_ref().and_then(|c| c.as_object()) {
            Some(c) => {
                let kw = json_map_to_pydict(py, c)?;
                py.import("types")?
                    .getattr("SimpleNamespace")?
                    .call((), Some(&kw))?
                    .unbind()
            }
            None => py.None(),
        };
        let handle_for_functions = handle.clone();
        let api = Py::new(py, TagApi { db, bus, handle })?;
        let notifier = Py::new(py, Notifier { tx: telegram_tx })?;
        let kill_switch = Py::new(py, KillSwitch { scadenza })?;
        // T-69: `now_ms`/`uptime_ms`/`delta_ms` are frozen at the values
        // computed once in `execute_with_args` before this call — see the
        // comment there for why. `state` shares the caller's `scratch` Arc,
        // so writes made during this run are visible next time this same
        // `identity` runs.
        let now_ms_obj = Py::new(py, FrozenClock(now_ms))?;
        let uptime_ms_obj = Py::new(py, FrozenClock(uptime_ms))?;
        let delta_ms_obj = Py::new(py, FrozenClock(delta_ms))?;
        let state_obj = Py::new(py, StateApi { scratch })?;
        let functions_obj = Py::new(
            py,
            FunctionsApi {
                registry: functions_registry,
                engine: engine_for_functions,
                handle: handle_for_functions,
            },
        )?;
        let tr = Py::new(
            py,
            Traduttore {
                chiavi: chiavi_lingua.clone(),
            },
        )?;
        // I globali forniti si costruiscono scorrendo `NOMI_FORNITI`, non a
        // mano: un nome aggiunto all'elenco senza il suo oggetto si ferma qui
        // al primo script (e al primo test), invece di finire in un elenco che
        // promette quello che l'harness non dà.
        let forniti = PyDict::new(py);
        for n in NOMI_FORNITI {
            let oggetto: Py<PyAny> = match n.nome {
                "tags" => api.clone_ref(py).into_any(),
                "send_telegram" => notifier.clone_ref(py).into_any(),
                "now_ms" => now_ms_obj.clone_ref(py).into_any(),
                "uptime_ms" => uptime_ms_obj.clone_ref(py).into_any(),
                "delta_ms" => delta_ms_obj.clone_ref(py).into_any(),
                "state" => state_obj.clone_ref(py).into_any(),
                "functions" => functions_obj.clone_ref(py).into_any(),
                "tr" => tr.clone_ref(py).into_any(),
                "user" => user_obj.clone_ref(py),
                // Lo fornisce la sandbox (`_print_` nell'harness), o Python
                // stesso quando la sandbox manca.
                "print" => continue,
                altro => unreachable!("NOMI_FORNITI: `{altro}` non ha un oggetto in run_in_python"),
            };
            forniti.set_item(n.nome, oggetto)?;
        }
        let globals = PyDict::new(py);
        globals.set_item("__sws_api__", forniti)?;
        globals.set_item("__sws_builtin_aggiunti__", BUILTIN_AGGIUNTI.to_vec())?;
        globals.set_item("__sws_kill_switch__", kill_switch)?;
        globals.set_item("__sws_user_source__", user_source)?;
        globals.set_item("__sws_sandbox__", sandbox)?;
        globals.set_item("__sws_args__", json_map_to_pydict(py, &args)?)?;
        globals.set_item(
            "__sws_code_cache__",
            CODICE_COMPILATO
                .get_or_init(py, || PyDict::new(py).unbind())
                .bind(py),
        )?;

        let harness = HARNESS_COMPILATO.get_or_try_init(py, || -> PyResult<Py<PyAny>> {
            let builtins = py.import("builtins")?;
            Ok(builtins
                .getattr("compile")?
                .call1((HARNESS, "<sws-harness>", "exec"))?
                .unbind())
        })?;
        py.import("builtins")?
            .getattr("exec")?
            .call1((harness.bind(py), &globals))?;

        let stdout = globals
            .get_item("__sws_stdout_capture__")?
            .map(|v| v.extract::<String>().unwrap_or_default())
            .unwrap_or_default();
        let stderr = globals
            .get_item("__sws_stderr_capture__")?
            .map(|v| v.extract::<String>().unwrap_or_default())
            .unwrap_or_default();
        let error: Option<String> = globals.get_item("__sws_error__")?.and_then(|v| {
            if v.is_none() {
                None
            } else {
                v.extract::<String>().ok()
            }
        });

        if let Some(message) = error {
            return Ok(Err(RunFailure { message, stdout }));
        }

        Ok(Ok(ExecOutput {
            stdout,
            stderr,
            sandboxed: sandbox,
        }))
    })
    .unwrap_or_else(|e| {
        Err(RunFailure {
            message: Python::attach(|py| e.value(py).to_string()),
            stdout: String::new(),
        })
    })
}

/// A run that failed, with what it printed before failing (21-11-2026).
///
/// Until then only the message came back, and the `print` put there to find
/// the fault was lost in exactly the runs that went wrong.
#[derive(Debug)]
struct RunFailure {
    message: String,
    stdout: String,
}

/// Convert a `serde_json::Map` into a Python dict whose values use the
/// natural Python type for each scalar (bool / int / float / str). Lists,
/// nested objects and null all collapse to their string form — we expect
/// the function param contract to be scalars-only (validated server-side).
fn json_map_to_pydict<'py>(
    py: Python<'py>,
    map: &serde_json::Map<String, serde_json::Value>,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    for (k, v) in map {
        let py_v: Py<PyAny> = json_to_py(py, v);
        out.set_item(k, py_v)?;
    }
    Ok(out)
}

// ─────────────────────────────────────────────────────────────────────────────
// Compilare senza eseguire
// ─────────────────────────────────────────────────────────────────────────────

/// L'harness del solo controllo: **compila e non esegue**.
///
/// Tre passi, in quest'ordine, e ognuno coglie una cosa che gli altri non vedono:
///
///  1. `compile()` normale. Se fallisce, il codice **non è Python valido**: è un
///     errore di sintassi, con riga e colonna.
///  2. `compile_restricted()`, se la sandbox c'è: i costrutti che rifiuta a
///     compilazione (dunder, `exec`, `eval`).
///  3. una passata sull'**AST**, sempre.
///
/// # Perché il passo 3 non è ridondante
///
/// Misurato con RestrictedPython 8.5: `compile_restricted` rifiuta i dunder,
/// `exec` ed `eval` — e **compila senza dire niente** `import os` e `open(...)`.
/// Non è un difetto suo: quei due non sono costrutti proibiti, sono **nomi che a
/// esecuzione non esistono**, perché `safe_builtins` non fornisce né
/// `__import__` né `open`. Il guasto arriva quindi come `NameError` a runtime,
/// che è precisamente ciò che questo controllo esiste per non dover provocare.
///
/// La prima stesura si fermava al passo 2 e affermava di cogliere gli import.
/// Non era vero, e il test scritto per quel ramo l'ha dimostrato **appena
/// RestrictedPython è stata installata**: prima si saltava, quindi quel ramo non
/// l'aveva mai eseguito nessuno.
///
/// Il passo 3 resta **stretto di proposito**: gli `import`, e un elenco di nomi
/// verificato contro `safe_builtins` invece di essere cablato. Non è un controllo
/// generale dei nomi non definiti, e la ragione è concreta: i `params` di una
/// funzione di progetto vengono iniettati come globali a esecuzione, quindi un
/// controllo largo segnalerebbe come inesistente ogni parametro — e i falsi
/// allarmi insegnano a ignorare lo strumento.
///
/// # Perché la distinzione fra i due guasti conta
///
/// Un errore di sintassi si corregge rileggendo la riga; un divieto no — quel
/// codice è Python valido e va cambiato approccio. Per un assistente che deve
/// correggersi da sé è la differenza fra cercare una virgola e cambiare strada.
const CHECK_HARNESS: &str = r#"
import ast, warnings

__sws_syntax__ = None
__sws_vietato__ = None
__sws_riga__ = None
__sws_colonna__ = None
__sws_albero__ = None
__sws_safe__ = None

try:
    __sws_albero__ = ast.parse(__sws_user_source__, '<check>', 'exec')
    compile(__sws_user_source__, '<check>', 'exec')
except SyntaxError as _e:
    __sws_syntax__ = f'{type(_e).__name__}: {_e.msg}'
    __sws_riga__ = _e.lineno
    __sws_colonna__ = _e.offset
except BaseException as _e:
    __sws_syntax__ = f'{type(_e).__name__}: {_e}'

if __sws_syntax__ is None and __sws_sandbox__:
    try:
        from RestrictedPython import compile_restricted, safe_builtins
        # Gli stessi builtin dell'esecuzione: `safe_builtins` più quelli che
        # l'harness aggiunge (`BUILTIN_AGGIUNTI`, da Rust).
        __sws_safe__ = set(safe_builtins) | set(__sws_builtin_aggiunti__)
        with warnings.catch_warnings():
            # RestrictedPython avvisa di cose benigne (per esempio «Prints, but
            # never reads 'printed' variable»): non sono divieti, e riportarli
            # come tali finirebbe addosso a codice corretto.
            warnings.simplefilter('ignore')
            compile_restricted(__sws_user_source__, '<check>', 'exec')
    except SyntaxError as _e:
        # RestrictedPython impacchetta i suoi divieti come SyntaxError, con i
        # messaggi già in forma «Line N: ...». Si passa il testo così com'è:
        # riscriverlo perderebbe il numero di riga che ci mette dentro.
        __sws_vietato__ = str(_e.msg if _e.msg else _e)
        __sws_riga__ = _e.lineno
    except ImportError:
        # La sandbox è stata rilevata all'avvio ma il modulo ora non c'è: non si
        # afferma niente sul divieto, invece di dire che il codice va bene.
        __sws_vietato__ = None
    except BaseException as _e:
        __sws_vietato__ = f'{type(_e).__name__}: {_e}'

# ── 3. Nomi che a esecuzione non esisteranno ─────────────────────────────────
if __sws_syntax__ is None and __sws_vietato__ is None and __sws_albero__ is not None:
    __sws_candidati__ = ['open', '__import__', 'compile', 'input', 'globals',
                         'locals', 'vars', 'dir', 'eval', 'exec', 'breakpoint',
                         'memoryview', 'help', 'exit', 'quit']
    # `__sws_forniti__` arriva da Rust: è `NOMI_FORNITI`, lo stesso elenco da
    # cui l'harness di esecuzione costruisce i suoi globali.
    for _n in ast.walk(__sws_albero__):
        if isinstance(_n, (ast.Import, ast.ImportFrom)):
            _quali = ', '.join(a.name for a in _n.names) if _n.names else '?'
            __sws_vietato__ = (f'Line {_n.lineno}: gli import non sono disponibili '
                               f'nella sandbox (`{_quali}`). Niente `os`, `time`, '
                               f'`math`, `requests`: usa `tags` per i dati e le '
                               f'funzioni di progetto per il resto.')
            __sws_riga__ = _n.lineno
            break
        # Compiles, and is refused when it runs (`safer_getattr`, D8).
        if (__sws_sandbox__ and isinstance(_n, ast.Attribute)
                and _n.attr in ('format', 'format_map')):
            __sws_vietato__ = (f'Line {_n.lineno}: `.{_n.attr}()` is not available in the '
                               f"sandbox: use an f-string, f'{{x:.1f}}'.")
            __sws_riga__ = _n.lineno
            break
        if isinstance(_n, ast.Name) and isinstance(_n.ctx, ast.Load):
            if _n.id in __sws_forniti__:
                continue
            if _n.id in __sws_candidati__:
                if __sws_safe__ is not None and _n.id in __sws_safe__:
                    continue
                __sws_vietato__ = (f'Line {_n.lineno}: `{_n.id}` non esiste nella '
                                   f'sandbox: a esecuzione darebbe NameError.')
                __sws_riga__ = _n.lineno
                break
"#;

/// Un rilievo del solo controllo di compilazione.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CheckRilievo {
    /// Riga 1-based, quando Python la fornisce.
    pub riga: Option<u32>,
    pub colonna: Option<u32>,
    pub messaggio: String,
    /// `true` = Python valido, ma vietato dalla sandbox. `false` = sintassi.
    ///
    /// È la distinzione che rende il rilievo azionabile: per un errore di
    /// sintassi si rilegge la riga, per un divieto si cambia strada.
    pub vietato: bool,
}

/// Esito di `Engine::check`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CheckOutput {
    pub ok: bool,
    /// Il controllo del divieto è stato fatto? `false` = RestrictedPython non
    /// c'è (tipico del PC di sviluppo), quindi un `import` passerebbe qui e
    /// verrebbe rifiutato **sul dispositivo**. Va detto, non taciuto.
    pub sandbox_verificata: bool,
    pub rilievi: Vec<CheckRilievo>,
}

impl Engine {
    /// Compila `code` e **non lo esegue**: nessun tag letto o scritto, nessun
    /// `print`, nessun `send_telegram`, nessun timeout da armare.
    ///
    /// Esiste perché l'unico modo di sapere se uno script sta in piedi era
    /// **eseguirlo** — cioè accettare che una prova avesse effetti sull'impianto.
    /// Serve all'assistente per correggersi da sé, come già fa `valida` per la
    /// struttura, e serve al maintainer anche senza assistente.
    pub async fn check(&self, code: String) -> CheckOutput {
        let sandbox = self.is_sandboxed();
        let esito = tokio::task::spawn_blocking(move || check_in_python(sandbox, code)).await;
        match esito {
            Ok(v) => v,
            Err(e) => CheckOutput {
                ok: false,
                sandbox_verificata: false,
                rilievi: vec![CheckRilievo {
                    riga: None,
                    colonna: None,
                    vietato: false,
                    messaggio: format!("il controllo non è potuto girare: {e}"),
                }],
            },
        }
    }
}

fn check_in_python(sandbox: bool, code: String) -> CheckOutput {
    let vuoto = code.trim().is_empty();
    if vuoto {
        // Un corpo vuoto compila e non fa niente. Dirlo è più utile di un `ok`
        // silenzioso: chi ha chiesto il controllo si aspettava del codice.
        return CheckOutput {
            ok: true,
            sandbox_verificata: sandbox,
            rilievi: vec![CheckRilievo {
                riga: None,
                colonna: None,
                vietato: false,
                messaggio: "il codice è vuoto: compila, ma non fa niente.".into(),
            }],
        };
    }

    let r = Python::attach(|py| -> PyResult<CheckOutput> {
        let globals = PyDict::new(py);
        globals.set_item("__sws_user_source__", &code)?;
        globals.set_item("__sws_sandbox__", sandbox)?;
        globals.set_item("__sws_forniti__", nomi_forniti())?;
        globals.set_item("__sws_builtin_aggiunti__", BUILTIN_AGGIUNTI.to_vec())?;

        let c = CString::new(CHECK_HARNESS)
            .expect("CHECK_HARNESS contains a NUL byte — should not happen");
        py.run(c.as_c_str(), Some(&globals), None)?;

        let leggi_str = |k: &str| -> Option<String> {
            globals.get_item(k).ok().flatten().and_then(|v| {
                if v.is_none() {
                    None
                } else {
                    v.extract::<String>().ok()
                }
            })
        };
        let leggi_u32 = |k: &str| -> Option<u32> {
            globals.get_item(k).ok().flatten().and_then(|v| {
                if v.is_none() {
                    None
                } else {
                    v.extract::<u32>().ok()
                }
            })
        };

        let riga = leggi_u32("__sws_riga__");
        let colonna = leggi_u32("__sws_colonna__");

        let mut rilievi = Vec::new();
        if let Some(m) = leggi_str("__sws_syntax__") {
            rilievi.push(CheckRilievo {
                riga,
                colonna,
                messaggio: m,
                vietato: false,
            });
        } else if let Some(m) = leggi_str("__sws_vietato__") {
            rilievi.push(CheckRilievo {
                riga,
                colonna: None,
                messaggio: m,
                vietato: true,
            });
        }

        Ok(CheckOutput {
            ok: rilievi.is_empty(),
            sandbox_verificata: sandbox,
            rilievi,
        })
    });

    r.unwrap_or_else(|e| {
        let msg = Python::attach(|py| e.value(py).to_string());
        CheckOutput {
            ok: false,
            sandbox_verificata: false,
            rilievi: vec![CheckRilievo {
                riga: None,
                colonna: None,
                vietato: false,
                messaggio: format!("il controllo non è potuto girare: {msg}"),
            }],
        }
    })
}

#[cfg(test)]
mod tests_check {
    use super::*;
    use hmi_core::{TagDb, TagWriteBus};

    fn motore() -> Engine {
        Engine::new(Arc::new(TagDb::new(16)), Arc::new(TagWriteBus::new()))
    }

    #[tokio::test]
    async fn codice_valido_passa() {
        let e = motore();
        let out = e.check("x = 1 + 1\nprint(x)\n".into()).await;
        assert!(out.ok, "rilievi inattesi: {:?}", out.rilievi);
        assert!(out.rilievi.is_empty());
    }

    #[tokio::test]
    async fn errore_di_sintassi_porta_la_riga_e_non_e_un_divieto() {
        let e = motore();
        // `if` senza `:` — sbagliato alla terza riga, non alla prima: senza il
        // numero di riga un rilievo su uno script di cinquanta righe è inutile.
        let out = e.check("a = 1\nb = 2\nif a > b\n    pass\n".into()).await;
        assert!(!out.ok);
        assert_eq!(out.rilievi.len(), 1);
        let r = &out.rilievi[0];
        assert_eq!(r.riga, Some(3), "riga sbagliata in {r:?}");
        assert!(
            !r.vietato,
            "un errore di sintassi non è un divieto della sandbox"
        );
        assert!(r.messaggio.contains("SyntaxError"), "{}", r.messaggio);
    }

    /// `str.format` compiles and is refused when it runs (D8): the check says
    /// so before, with the way out.
    #[tokio::test]
    async fn str_format_is_flagged_with_the_f_string_hint() {
        let e = motore();
        if !e.is_sandboxed() {
            return;
        }
        let out = e.check("a = 1\nx = '{0}'.format(a)\n".into()).await;
        assert!(!out.ok);
        let r = &out.rilievi[0];
        assert!(r.vietato && r.riga == Some(2), "{r:?}");
        assert!(r.messaggio.contains("f-string"), "{}", r.messaggio);
    }

    #[tokio::test]
    async fn il_codice_vuoto_lo_dice_invece_di_tacere() {
        let e = motore();
        let out = e.check("   \n\n".into()).await;
        assert!(out.ok, "un corpo vuoto compila");
        assert_eq!(out.rilievi.len(), 1, "ma va detto che non fa niente");
        assert!(!out.rilievi[0].vietato);
    }

    /// Il caso che dà valore alla separazione: Python valido, vietato qui.
    ///
    /// # Perché non si salta in silenzio
    ///
    /// La prima stesura faceva `return` quando RestrictedPython mancava — e
    /// sul PC di sviluppo manca, quindi il test **passava senza provare
    /// niente**: verde, e cieco esattamente sul comportamento per cui esiste.
    /// È la stessa trappola dei `check_*.sh` che nessuno lanciava.
    ///
    /// Ora asserisce in **entrambi** i rami, e ciascuno dice una cosa vera:
    /// con la sandbox, un `import` è vietato; senza, passa **e** il campo
    /// `sandbox_verificata` lo dichiara. Il secondo ramo non è un ripiego: è la
    /// garanzia che l'istanza non finga di aver controllato.
    #[tokio::test]
    async fn un_import_e_sempre_vietato_e_lo_dice_come_divieto() {
        let e = motore();
        let out = e.check("import os\nos.system('ls')\n".into()).await;

        // Vietato **in ogni caso**, con o senza RestrictedPython installata: il
        // passo sull'AST gira sempre, e deve girare sempre, perché sul
        // dispositivo la sandbox c'è. Dire «va bene» su una macchina di sviluppo
        // insegnerebbe a scrivere import che in campo non partono.
        assert!(!out.ok, "un import va rifiutato: {:?}", out.rilievi);
        assert_eq!(out.rilievi.len(), 1);
        let r = &out.rilievi[0];
        assert!(
            r.vietato,
            "deve risultare **vietato**, non un errore di sintassi: {r:?}"
        );
        assert_eq!(r.riga, Some(1), "e portare la riga: {r:?}");
        // Il messaggio deve dire cosa fare invece, non solo che è proibito.
        assert!(r.messaggio.contains("tags"), "{}", r.messaggio);

        // L'unica cosa che cambia fra le due macchine è se il **passo 2** è
        // stato fatto, e l'esito lo dichiara invece di lasciarlo indovinare.
        assert_eq!(out.sandbox_verificata, e.is_sandboxed());
    }

    /// `open` è l'altro caso che `compile_restricted` lascia passare: non è un
    /// costrutto proibito, è un nome che `safe_builtins` non fornisce, quindi il
    /// guasto arriverebbe come `NameError` a esecuzione.
    #[tokio::test]
    async fn un_nome_che_la_sandbox_non_fornisce_e_un_divieto() {
        let e = motore();
        let out = e.check("d = open('/etc/passwd')\n".into()).await;
        assert!(
            !out.ok,
            "`open` non esiste nella sandbox: {:?}",
            out.rilievi
        );
        assert!(out.rilievi[0].vietato);
        assert!(
            out.rilievi[0].messaggio.contains("open"),
            "{}",
            out.rilievi[0].messaggio
        );
    }

    /// E il verso che protegge dai falsi allarmi: i nomi che **ci sono** devono
    /// passare. Un controllo che si lamenta di `tags` o di `print` sarebbe
    /// peggio di nessun controllo, perché insegnerebbe a ignorarlo.
    #[tokio::test]
    async fn i_nomi_forniti_non_sono_divieti() {
        let e = motore();
        let out = e
            .check("print('ciao')\nx = tags['t']\ntags['t'] = x + 1\ny = len('abc')\n".into())
            .await;
        assert!(out.ok, "nessun rilievo atteso: {:?}", out.rilievi);
    }

    #[tokio::test]
    async fn senza_sandbox_lo_dichiara_invece_di_far_credere_di_aver_controllato() {
        let e = motore();
        let out = e.check("x = 1\n".into()).await;
        // Qualunque sia la macchina, il campo deve *dire* com'è andata: è la
        // differenza fra «controllato» e «non controllabile qui», e su un
        // dispositivo con la sandbox lo stesso codice può essere rifiutato.
        assert_eq!(out.sandbox_verificata, e.is_sandboxed());
    }

    #[tokio::test]
    async fn il_controllo_non_esegue() {
        // La prova che conta: se `check` eseguisse, questo scriverebbe il tag.
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        db.set(
            "t".into(),
            hmi_core::TagValue::Int(0),
            hmi_core::TagQuality::Good,
        )
        .await;
        let e = Engine::new(db.clone(), bus);

        let out = e
            .check("tags['t'] = 42\nprint('sono girato')\n".into())
            .await;
        assert!(out.ok, "il codice è valido: {:?}", out.rilievi);

        let dopo = db.snapshot().await;
        let v = dopo.get("t").map(|s| s.value.clone());
        assert_ne!(
            v,
            Some(hmi_core::TagValue::Int(42)),
            "check ha ESEGUITO il codice: ha scritto il tag"
        );
    }

    /// Q42 — lo script scrive in unità INGEGNERISTICHE e al device arriva il
    /// RAW, come negli altri tre percorsi (API, WS, ricette). Fino al
    /// 2026-09-06 il raw non veniva calcolato: al plugin arrivava l'eng.
    #[tokio::test]
    async fn la_scrittura_dello_script_scala_verso_il_device() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        // 4-20 mA scalati 0-100: eng 50 → raw 12. Stessa scala su un tag
        // posseduto da un finto plugin («s») e su uno virtuale («v»).
        let scala = hmi_core::LinearScale {
            raw_min: 4.0,
            raw_max: 20.0,
            eng_min: 0.0,
            eng_max: 100.0,
        };
        db.set_scales([("s".to_string(), scala), ("v".to_string(), scala)].into())
            .await;
        let (tx, mut rx) = mpsc::channel(4);
        bus.register("s".to_string(), tx).await;
        let e = Engine::new(db.clone(), bus);

        e.execute(
            "tags.write('s', 50.0)\ntags.write('v', 50.0)\n".into(),
            "test",
        )
        .await
        .expect("script fallito");

        let (id, percorso, valore) = rx.recv().await.expect("nessuna scrittura sul bus");
        assert_eq!(percorso, None, "un tag piatto non ha percorso");
        assert_eq!(id, "s");
        assert_eq!(
            valore,
            hmi_core::TagValue::Float(12.0),
            "al device deve arrivare il raw"
        );

        // Il fallback dei tag virtuali resta ingegneristico: nessuno lo
        // ri-scala in lettura, e scalarlo qui sarebbe il bug opposto.
        let dopo = db.snapshot().await;
        assert_eq!(
            dopo.get("v").map(|s| s.value.clone()),
            Some(hmi_core::TagValue::Float(50.0))
        );
    }

    /// T-69 — `delta_ms()` alla prima invocazione di una identità è 0 (nessun
    /// "prima" con cui confrontare, deciso dal maintainer), e su un secondo
    /// giro riflette il tempo davvero trascorso. Lo stato ritenuto
    /// (`state.get`/`state.set`) sopravvive fra le due chiamate.
    #[tokio::test]
    async fn orologio_e_stato_persistono_per_la_stessa_identita() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        let e = Engine::new(db.clone(), bus);
        let code = "
n = state.get('n', 0) + 1
state.set('n', n)
tags.write('n', n)
tags.write('delta', delta_ms())
";

        e.execute(code.into(), "script-x")
            .await
            .expect("primo giro fallito");
        let dopo1 = db.snapshot().await;
        assert_eq!(
            dopo1.get("delta").map(|s| s.value.clone()),
            Some(TagValue::Int(0)),
            "primo giro: nessun \"prima\" con cui confrontare"
        );
        assert_eq!(
            dopo1.get("n").map(|s| s.value.clone()),
            Some(TagValue::Int(1))
        );

        tokio::time::sleep(Duration::from_millis(30)).await;

        e.execute(code.into(), "script-x")
            .await
            .expect("secondo giro fallito");
        let dopo2 = db.snapshot().await;
        let delta2 = match dopo2.get("delta").map(|s| s.value.clone()) {
            Some(TagValue::Int(v)) => v,
            other => panic!("delta_ms non è un Int: {other:?}"),
        };
        assert!(
            delta2 >= 25,
            "delta_ms al secondo giro dovrebbe riflettere l'attesa di 30ms: {delta2}"
        );
        assert_eq!(
            dopo2.get("n").map(|s| s.value.clone()),
            Some(TagValue::Int(2)),
            "lo stato ritenuto persiste fra le invocazioni della stessa identità"
        );
    }

    /// T-69 — identità diverse (script/funzioni diversi) non condividono lo
    /// stato ritenuto: è quello che rende `state`/`delta_ms()` corretti anche
    /// sull'`Engine` condiviso da tutte le funzioni di progetto.
    #[tokio::test]
    async fn stato_ritenuto_non_si_mischia_fra_identita_diverse() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        let e = Engine::new(db.clone(), bus);
        let code = "n = state.get('n', 0) + 1\nstate.set('n', n)\ntags.write('n', n)";

        e.execute(code.into(), "a").await.expect("giro 'a' fallito");
        e.execute(code.into(), "a").await.expect("giro 'a' fallito");
        let dopo = db.snapshot().await;
        assert_eq!(
            dopo.get("n").map(|s| s.value.clone()),
            Some(TagValue::Int(2))
        );

        e.execute(code.into(), "b").await.expect("giro 'b' fallito");
        let dopo = db.snapshot().await;
        assert_eq!(
            dopo.get("n").map(|s| s.value.clone()),
            Some(TagValue::Int(1)),
            "identità diversa, contatore proprio"
        );
    }

    /// T-69 — difetto pre-esistente scoperto durante l'esplorazione:
    /// `send_telegram` era registrato nei globals esterni di `run_in_python`
    /// ma non copiato dentro `__sws_globals__`, il dizionario contro cui gira
    /// davvero il codice utente — uno script che lo chiamava otteneva sempre
    /// `NameError`. La prova che conta è negativa: l'errore atteso è quello
    /// esplicito di `Notifier` (nessun sink configurato), non un `NameError`.
    #[tokio::test]
    async fn send_telegram_e_raggiungibile_dal_codice_utente() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        let e = Engine::new(db, bus);

        let err = e
            .execute("send_telegram('ciao')".into(), "test")
            .await
            .expect_err("senza sink configurato deve fallire, ma non di NameError");
        assert!(
            err.contains("Telegram non configurato"),
            "errore inatteso: {err}"
        );
        assert!(
            !err.contains("NameError"),
            "send_telegram non raggiunge il codice dello script: {err}"
        );
    }

    /// T-69 fase C: senza registro configurato (`Engine::new` di base, come
    /// l'`Engine` condiviso di `AppState.py`), `functions.run` fallisce con
    /// un errore esplicito — non un `NameError`, il binding è raggiungibile.
    #[tokio::test]
    async fn functions_run_senza_registro_da_un_errore_chiaro() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        let e = Engine::new(db, bus);

        let err = e
            .execute("functions.run('qualunque')".into(), "test")
            .await
            .expect_err("senza registro deve fallire, ma non di NameError");
        assert!(
            err.contains("non disponibile in questo contesto"),
            "errore inatteso: {err}"
        );
        assert!(!err.contains("NameError"), "{err}");
    }

    /// T-69 fase C: con un registro configurato (come fa
    /// `GlobalScriptSupervisor::start` su ogni script), uno script globale
    /// può richiamare una funzione di progetto in-process, passandole
    /// argomenti per nome — e la funzione chiamata ha una propria identità
    /// (il proprio nome), non quella dello script chiamante.
    #[tokio::test]
    async fn functions_run_esegue_la_funzione_con_gli_argomenti() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        let e = Engine::new(db.clone(), bus);

        let registry: FunctionsRegistry =
            Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::from([
                (
                    "saluta".to_string(),
                    hmi_core::FunctionDef {
                        id: "f1".into(),
                        name: "saluta".into(),
                        description: None,
                        code: "tags.write('chi', chi)\n".into(),
                        params: vec![],
                        min_role: None,
                    },
                ),
            ])));
        e.set_functions_registry(Some(registry));

        e.execute("functions.run('saluta', chi='mondo')".into(), "script-a")
            .await
            .expect("functions.run fallita");

        let dopo = db.snapshot().await;
        assert_eq!(
            dopo.get("chi").map(|s| s.value.clone()),
            Some(TagValue::Str("mondo".into())),
            "gli argomenti nominali arrivano alla funzione chiamata"
        );
    }

    /// Corretto in questa sessione: `functions.run` usava l'identità
    /// `fn:<nome>`, diversa dal nome nudo che `POST /api/script/run/:name`
    /// (il percorso di un pulsante) passa a `execute_with_args` — due chiavi
    /// diverse nella stessa mappa `states`, quindi `state`/`delta_ms()` NON
    /// erano condivisi fra i due percorsi nonostante il commento del codice
    /// lo promettesse. Qui si simula il secondo percorso chiamando
    /// `execute_with_args` direttamente col nome nudo, come fa
    /// `router::run_function`.
    ///
    /// USA DUE ENGINE, non uno: uno script globale ha un Engine privato tutto
    /// suo (`GlobalScriptSupervisor::start`), diverso dal motore CANONICO che
    /// un pulsante/`POST /api/script/run/:name` usa (`AppState.py`). Un test
    /// con un solo `Engine` per entrambi i ruoli passerebbe anche col difetto
    /// più profondo trovato subito dopo questo fix (`functions.run` eseguiva
    /// sul motore CHIAMANTE, non su quello canonico) — motivo per cui quel
    /// difetto è sfuggito al primo giro di test.
    #[tokio::test]
    async fn functions_run_condivide_lo_stato_con_la_chiamata_diretta_per_nome() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        let canonico = Engine::new(db.clone(), bus.clone()); // sta per AppState.py
        let script_engine = Engine::new(db.clone(), bus); // sta per l'Engine privato di uno script
        script_engine.set_functions_engine(Some(canonico.clone()));

        let registry: FunctionsRegistry =
            Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::from([
                (
                    "conta".to_string(),
                    hmi_core::FunctionDef {
                        id: "f1".into(),
                        name: "conta".into(),
                        description: None,
                        code: "n = state.get('n', 0) + 1\nstate.set('n', n)\ntags.write('n', n)\n"
                            .into(),
                        params: vec![],
                        min_role: None,
                    },
                ),
            ])));
        script_engine.set_functions_registry(Some(registry));

        // Primo giro: via functions.run, come da uno script globale — sul suo
        // Engine privato, ma deve eseguire sul canonico.
        script_engine
            .execute("functions.run('conta')".into(), "script-a")
            .await
            .expect("functions.run fallita");
        assert_eq!(db.get("n").await.map(|s| s.value), Some(TagValue::Int(1)));

        // Secondo giro: chiamata diretta sul motore CANONICO col nome nudo,
        // come farebbe `POST /api/script/run/:name` per un pulsante. Deve
        // vedere lo stesso stato, non ripartire da zero.
        canonico
            .execute_with_args(
                "n = state.get('n', 0) + 1\nstate.set('n', n)\ntags.write('n', n)\n".into(),
                serde_json::Map::new(),
                "conta",
            )
            .await
            .expect("chiamata diretta fallita");
        assert_eq!(
            db.get("n").await.map(|s| s.value),
            Some(TagValue::Int(2)),
            "functions.run (via uno script) e la chiamata diretta per nome (via un pulsante) \
             devono condividere lo stato — stesso Engine canonico dietro entrambe"
        );
    }

    /// Il guardrail "functions.run da dentro una funzione è vietato" deve
    /// scattare per davvero anche quando il CHIAMANTE (lo script che ha
    /// invocato la funzione) aveva un registro configurato — prima del fix a
    /// `functions_engine`, la funzione ereditava quel registro tramite
    /// `self.clone()` ed eludeva il divieto. Qui la funzione chiamata
    /// (`ricorsiva`) prova a sua volta `functions.run(...)`: deve fallire con
    /// l'errore esplicito, mai con un `NameError` né una ricorsione infinita.
    #[tokio::test]
    async fn functions_run_da_dentro_una_funzione_e_vietato_anche_se_il_chiamante_ha_un_registro() {
        let db = Arc::new(TagDb::new(16));
        let bus = Arc::new(TagWriteBus::new());
        let canonico = Engine::new(db.clone(), bus.clone());
        let script_engine = Engine::new(db.clone(), bus);
        script_engine.set_functions_engine(Some(canonico));

        let registry: FunctionsRegistry =
            Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::from([
                (
                    "ricorsiva".to_string(),
                    hmi_core::FunctionDef {
                        id: "f1".into(),
                        name: "ricorsiva".into(),
                        description: None,
                        code: "functions.run('ricorsiva')".into(),
                        params: vec![],
                        min_role: None,
                    },
                ),
            ])));
        script_engine.set_functions_registry(Some(registry));

        let err = script_engine
            .execute("functions.run('ricorsiva')".into(), "script-a")
            .await
            .expect_err("una funzione non deve poter richiamare functions.run");
        assert!(
            err.contains("non disponibile in questo contesto"),
            "errore inatteso: {err}"
        );
        assert!(!err.contains("NameError"), "{err}");
    }
}

/// `tr(chiave)` — il riferimento alla tabella lingue esposto agli script.
#[cfg(test)]
mod tr_tests {
    use super::*;
    use hmi_core::{TagDb, TagWriteBus};

    fn motore() -> Engine {
        Engine::new(Arc::new(TagDb::new(16)), Arc::new(TagWriteBus::new()))
    }

    #[tokio::test]
    async fn tr_restituisce_un_token_non_una_traduzione() {
        // È la scelta di disegno che fa funzionare tutto il resto: uno script
        // non sa CHI leggerà ciò che scrive. Lo stesso valore finisce sul
        // pannello di un operatore italiano e su quello di un collega spagnolo,
        // e la lingua giusta la sa solo chi disegna, nel momento in cui disegna.
        // Se `tr` traducesse qui, sceglierebbe una lingua sola per tutti —
        // quella di chi ha scritto il progetto, non quella di chi guarda.
        let e = motore();
        e.set_chiavi_lingua(vec!["t0001".into()]);
        let out = e
            .execute("print(tr('t0001'))".into(), "prova")
            .await
            .expect("script");
        assert_eq!(out.stdout.trim(), "{{t0001}}");
    }

    #[tokio::test]
    async fn una_chiave_ignota_non_ferma_lo_script() {
        // Fermare una logica d'impianto per un'etichetta sarebbe
        // sproporzionato: si scrive nel registro e si restituisce il token, che
        // sul pannello si vede come `{{...}}` — cioè si dichiara.
        let e = motore();
        e.set_chiavi_lingua(vec!["t0001".into()]);
        let out = e
            .execute("print(tr('inesistente'))".into(), "prova")
            .await
            .expect("script");
        assert_eq!(out.stdout.trim(), "{{inesistente}}");
    }
}

#[cfg(test)]
mod tests_sandbox_obbligatoria {
    use super::*;

    #[tokio::test]
    async fn senza_sandbox_e_con_la_regola_accesa_lo_script_non_parte() {
        let e = Engine::new(Arc::new(TagDb::new(16)), Arc::new(TagWriteBus::new()));
        if e.is_sandboxed() {
            return; // su una macchina con RestrictedPython la regola non scatta
        }
        imposta_sandbox_obbligatoria(true);
        let r = e
            .execute_with_args("print(1)".into(), Default::default(), "test")
            .await;
        imposta_sandbox_obbligatoria(false);
        assert_eq!(r.unwrap_err(), MOTIVO_SENZA_SANDBOX);
    }
}

/// L0 (05-11-2026): la sandbox dà quello che RestrictedPython riscrive, e i
/// default dei parametri arrivano alla funzione.
///
/// Girano con e senza RestrictedPython, e asseriscono la stessa cosa nei due
/// rami: senza, `print`, `for` e `+=` sono Python normale e passano comunque;
/// con, passano solo se le guardie ci sono. È il secondo ramo quello che conta,
/// e sul PC di sviluppo va acceso a mano:
/// `PYTHONPATH=<venv>/lib/python3.11/site-packages cargo test -p hmi-pyscript`
/// (un venv con `pip install RestrictedPython`, per esempio in `sws/tmp/`).
#[cfg(test)]
mod tests_sandbox_l0 {
    use super::*;

    fn motore() -> (Engine, Arc<TagDb>) {
        let db = Arc::new(TagDb::new(16));
        (Engine::new(db.clone(), Arc::new(TagWriteBus::new())), db)
    }

    async fn valore(db: &TagDb, id: &str) -> Option<TagValue> {
        db.snapshot().await.get(id).map(|s| s.value.clone())
    }

    #[tokio::test]
    async fn print_arriva_nello_stdout() {
        let (e, _) = motore();
        let out = e
            .execute(
                "print('ciao', 1 + 1)\ndef f():\n    print('dentro')\nf()\n".into(),
                "s",
            )
            .await
            .expect("print non deve dare NameError");
        assert_eq!(out.stdout, "ciao 2\ndentro\n");
    }

    /// C3 (21-11-2026): a `def` sees the top-level constants, and a function
    /// defined in the script can call another one (both were `NameError`).
    #[tokio::test]
    async fn a_def_sees_the_top_level_names() {
        let (e, db) = motore();
        let codice = "\
SCALA = 10
def doppio(x):
    return x * 2
def calcola(x):
    return doppio(x) * SCALA
tags.write('r', calcola(3))
";
        e.execute(codice.into(), "s")
            .await
            .expect("the script must run");
        assert_eq!(valore(&db, "r").await, Some(TagValue::Int(60)));
    }

    /// C3: one dict per run, built fresh, so a name assigned in one run is not
    /// there in the next.
    #[tokio::test]
    async fn top_level_names_do_not_survive_the_run() {
        let (e, db) = motore();
        e.execute("vista = 1\n".into(), "s")
            .await
            .expect("first run");
        e.execute(
            "try:\n    vista\n    tags.write('c', 1)\nexcept NameError:\n    tags.write('c', 2)\n"
                .into(),
            "s",
        )
        .await
        .expect("second run");
        assert_eq!(valore(&db, "c").await, Some(TagValue::Int(2)));
    }

    /// C2 (21-11-2026): `f(*a)` and `f(**k)` need `_apply_` under
    /// RestrictedPython.
    #[tokio::test]
    async fn star_args_and_star_kwargs_work() {
        let (e, db) = motore();
        let codice = "\
def somma(a, b, c=0):
    return a + b + c
v = [1, 2]
k = {'c': 4}
tags.write('s', somma(*v, **k))
";
        e.execute(codice.into(), "s")
            .await
            .expect("f(*a, **k) must run");
        assert_eq!(valore(&db, "s").await, Some(TagValue::Int(7)));
    }

    /// C1 (21-11-2026): what a failed run printed comes back with the failure,
    /// so it can reach the log.
    #[tokio::test]
    async fn a_failed_run_keeps_what_it_printed() {
        let handle = Handle::current();
        let db = Arc::new(TagDb::new(4));
        let bus = Arc::new(TagWriteBus::new());
        let engine = Engine::new(db.clone(), bus.clone());
        let sandbox = engine.is_sandboxed();
        let r = tokio::task::spawn_blocking(move || {
            run_in_python(
                db,
                bus,
                handle,
                sandbox,
                "print('prima')\n1 / 0\n".into(),
                Default::default(),
                Duration::from_secs(5),
                None,
                Arc::new(Mutex::new(Vec::new())),
                0,
                0,
                0,
                Arc::new(Mutex::new(Default::default())),
                None,
                engine,
            )
        })
        .await
        .unwrap();
        let f = r.expect_err("1 / 0 fails");
        assert!(f.message.contains("ZeroDivisionError"), "{}", f.message);
        assert_eq!(f.stdout, "prima\n");
    }

    #[tokio::test]
    async fn print_con_flush_come_in_python() {
        let (e, _) = motore();
        let out = e
            .execute("print('ciao', flush=True)\n".into(), "s")
            .await
            .expect("flush=True non deve fallire nella sandbox");
        assert_eq!(out.stdout, "ciao\n");
    }

    /// Due esecuzioni insieme non si mescolano i `print`: ognuna scrive nel
    /// suo stdout, non in `sys.stdout` del processo (dalla revisione di L0:
    /// `tags.read` rilascia il GIL, e i testi finivano nell'altra).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn i_print_di_due_esecuzioni_non_si_mescolano() {
        let (e, _) = motore();
        let codice =
            |nome: &str| format!("for i in range(200):\n    tags.read('x')\n    print('{nome}')\n");
        let (a, b) = tokio::join!(e.execute(codice("a"), "a"), e.execute(codice("b"), "b"));
        let (a, b) = (a.expect("a"), b.expect("b"));
        assert_eq!(a.stdout, "a\n".repeat(200));
        assert_eq!(b.stdout, "b\n".repeat(200));
    }

    #[tokio::test]
    async fn for_piu_uguale_e_spacchettamento() {
        let (e, db) = motore();
        let codice = "\
tot = 0
for i in range(4):
    tot += i
for a, b in [(1, 2), (3, 4)]:
    tot += a * b
x, y = 10, 20
tot -= x
tot *= 2
quadrati = [k * k for k in range(3)]
tags.write('tot', tot + sum(quadrati) + y)
";
        e.execute(codice.into(), "s")
            .await
            .expect("lo script deve girare");
        // (0+1+2+3 + 1*2 + 3*4 - 10) * 2 + (0+1+4) + 20 = 20 + 5 + 20
        assert_eq!(valore(&db, "tot").await, Some(TagValue::Int(45)));
    }

    #[tokio::test]
    async fn i_builtin_aggiunti_ci_sono() {
        let (e, db) = motore();
        let codice = "\
v = [3, 1, 2]
ok = (min(v) == 1 and max(v) == 3 and sum(v) == 6 and sorted(v) == [1, 2, 3]
      and list(enumerate('ab')) == [(0, 'a'), (1, 'b')] and any(v) and all(v)
      and dict(a=1)['a'] == 1 and len(v) == 3 and abs(-2) == 2 and round(2.6) == 3)
tags.write('ok', ok)
";
        e.execute(codice.into(), "s")
            .await
            .expect("lo script deve girare");
        assert_eq!(valore(&db, "ok").await, Some(TagValue::Bool(true)));
    }

    /// `tags.quality` and `tags.timestamp_ms` (09-12-2026): a script knows if a
    /// value is good and how old it is; an unknown tag gives None.
    #[tokio::test]
    async fn quality_and_timestamp_of_a_tag() {
        let (e, db) = motore();
        db.ingest("c".into(), TagValue::Int(7), TagQuality::Good)
            .await;
        db.ingest("b".into(), TagValue::Int(1), TagQuality::Good)
            .await;
        db.marca_qualita("b", TagQuality::Bad).await;
        db.semina("seeded".into(), TagValue::Int(0)).await;
        let codice = "\
tags.write('qc', tags.quality('c'))
tags.write('qb', tags.quality('b'))
tags.write('none', tags.quality('missing') is None and tags.timestamp_ms('missing') is None)
tags.write('fresh', now_ms() - tags.timestamp_ms('c') < 60000)
tags.write('never', tags.timestamp_ms('seeded') is None)
";
        e.execute(codice.into(), "s")
            .await
            .expect("lo script deve girare");
        assert_eq!(valore(&db, "qc").await, Some(TagValue::Str("Good".into())));
        assert_eq!(valore(&db, "qb").await, Some(TagValue::Str("Bad".into())));
        assert_eq!(valore(&db, "none").await, Some(TagValue::Bool(true)));
        assert_eq!(valore(&db, "fresh").await, Some(TagValue::Bool(true)));
        assert_eq!(valore(&db, "never").await, Some(TagValue::Bool(true)));
    }

    /// Le guardie non aprono quello che la sandbox chiude: un attributo privato
    /// resta rifiutato in compilazione, anche dentro un `+=`.
    #[tokio::test]
    async fn la_sandbox_resta_chiusa() {
        let (e, _) = motore();
        if !e.is_sandboxed() {
            return; // senza RestrictedPython non c'è niente da chiudere
        }
        let r = e.execute("x = 1\nx += (1).__class__\n".into(), "s").await;
        assert!(
            r.unwrap_err().contains("SyntaxError"),
            "un dunder va rifiutato"
        );
        let r = e.execute("import os\n".into(), "s").await;
        assert!(r.is_err(), "un import resta vietato");
    }

    /// D8 (18-11-2026): `getattr` in the sandbox is RestrictedPython's safe
    /// one. `str.format` reached hidden attributes and the environment; normal
    /// methods and f-strings keep working.
    #[tokio::test]
    async fn format_no_longer_walks_into_hidden_attributes() {
        let (e, db) = motore();
        if !e.is_sandboxed() {
            return;
        }
        let r = e
            .execute("x = '{0.__class__}'.format(1)\n".into(), "s")
            .await;
        assert!(r.is_err(), "str.format must be refused: {r:?}");
        db.set("ok".into(), TagValue::Str(String::new()), TagQuality::Good)
            .await;
        e.execute(
            "n = 2\ntags.write('ok', f'{n * 2}' + 'abc'.upper())\n".into(),
            "s",
        )
        .await
        .expect("f-strings and normal methods work");
        assert_eq!(valore(&db, "ok").await, Some(TagValue::Str("4ABC".into())));
        // A missing attribute is an error, as in Python, not `None`.
        let r = e.execute("x = 'abc'.uper()\n".into(), "s").await;
        assert!(
            format!("{r:?}").contains("AttributeError"),
            "a typo must name the attribute: {r:?}"
        );
    }

    /// Ogni nome dell'elenco unico esiste davvero a esecuzione: l'harness li
    /// costruisce da `NOMI_FORNITI`, e un nome senza oggetto si fermerebbe qui.
    #[tokio::test]
    async fn ogni_nome_fornito_esiste_a_esecuzione() {
        let (e, db) = motore();
        let nomi = NOMI_FORNITI
            .iter()
            .map(|n| n.nome)
            .collect::<Vec<_>>()
            .join(", ");
        e.execute(format!("n = len([{nomi}])\ntags.write('n', n)\n"), "s")
            .await
            .expect("tutti i nomi forniti devono esistere");
        assert_eq!(
            valore(&db, "n").await,
            Some(TagValue::Int(NOMI_FORNITI.len() as i64))
        );
    }

    /// Un pulsante passa `{}`: il default del parametro deve arrivare lo
    /// stesso. Qui per `functions.run`; per la rotta HTTP vale lo stesso
    /// `FunctionDef::argomenti`.
    #[tokio::test]
    async fn functions_run_applica_il_default_dei_parametri() {
        let (e, db) = motore();
        let registry: FunctionsRegistry =
            Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::from([
                (
                    "saluta".to_string(),
                    hmi_core::FunctionDef {
                        id: "f1".into(),
                        name: "saluta".into(),
                        description: None,
                        code: "tags.write('chi', chi)\ntags.write('volte', volte)\n".into(),
                        params: vec![
                            hmi_core::FunctionParam {
                                name: "chi".into(),
                                default: Some("operatore".into()),
                            },
                            hmi_core::FunctionParam {
                                name: "volte".into(),
                                default: Some(2.into()),
                            },
                        ],
                        min_role: None,
                    },
                ),
            ])));
        e.set_functions_registry(Some(registry));

        e.execute("functions.run('saluta', volte=5)".into(), "script-a")
            .await
            .expect("il parametro non passato deve avere il suo default");
        assert_eq!(
            valore(&db, "chi").await,
            Some(TagValue::Str("operatore".into()))
        );
        assert_eq!(
            valore(&db, "volte").await,
            Some(TagValue::Int(5)),
            "il passato vince"
        );
    }

    #[tokio::test]
    async fn il_controllo_non_segnala_i_builtin_aggiunti() {
        let (e, _) = motore();
        let out = e
            .check("v = [1, 2]\nfor i, x in enumerate(v):\n    print(i, min(v), sum(v))\n".into())
            .await;
        assert!(out.ok, "rilievi inattesi: {:?}", out.rilievi);
    }

    #[test]
    fn il_testo_di_un_print_lungo_si_tronca_nel_log() {
        let corto = testo_per_il_log("ciao\n");
        assert_eq!(corto, "ciao");
        let lungo = testo_per_il_log(&"è".repeat(LOG_PRINT_MAX));
        assert!(lungo.len() < LOG_PRINT_MAX + 40, "{}", lungo.len());
        assert!(lungo.ends_with("byte)"), "{lungo}");
    }
}

/// I modelli di «Nuovo da modello» dell'IDE (L3, 10-11-2026): i file
/// `editor/src/logica/modelli/*.py`, letti da qui così come li legge
/// l'IDE. Ognuno deve passare il controllo di `/api/script/check` **e girare**:
/// un modello che nasce rotto insegna a non fidarsi dei modelli.
///
/// I segnaposto si sostituiscono come farebbe l'IDE, con valori qualsiasi ma
/// coerenti: `{{tag:x}}` → `modello.x`, `{{nome:k}}` e `{{id:k}}` → `k`,
/// `{{t:k}}` → un testo. I tag letti partono a 1 (vero e numerico insieme),
/// così i rami `if tags.read(...)` girano davvero; ogni pezzo gira due volte,
/// perché il secondo giro è quello che trova lo `state` del primo.
///
/// Senza RestrictedPython (il PC di sviluppo) il controllo fa solo il passo
/// sull'AST: vedi `tests_sandbox_l0` per come accendere l'altro ramo.
#[cfg(test)]
mod tests_modelli_ide {
    use super::*;

    struct Pezzo {
        funzione: bool,
        nome: String,
        parametri: Vec<(String, serde_json::Value)>,
        codice: String,
    }

    fn sostituisci(s: &str) -> String {
        let mut out = String::new();
        let mut resto = s;
        while let Some(i) = resto.find("{{") {
            out.push_str(&resto[..i]);
            let j = resto[i..].find("}}").expect("segnaposto non chiuso") + i;
            let (tipo, chiave) = resto[i + 2..j]
                .split_once(':')
                .expect("segnaposto senza tipo");
            out.push_str(&match tipo {
                "tag" => format!("modello.{chiave}"),
                "nome" | "id" => chiave.to_string(),
                "t" => "un testo".to_string(),
                altro => panic!("segnaposto `{altro}` sconosciuto"),
            });
            resto = &resto[j + 2..];
        }
        out.push_str(resto);
        out
    }

    /// `(tag letti, pezzi)` di un file di modello.
    fn leggi(testo: &str) -> (Vec<String>, Vec<Pezzo>) {
        let mut letti = Vec::new();
        let mut pezzi: Vec<Pezzo> = Vec::new();
        for riga in sostituisci(testo).lines() {
            let Some(h) = riga.strip_prefix("#@ ") else {
                let p = pezzi.last_mut().expect("codice prima del primo pezzo");
                p.codice.push_str(riga);
                p.codice.push('\n');
                continue;
            };
            let parole: Vec<&str> = h.split_whitespace().collect();
            match parole[0] {
                "tag" if parole[2] == "lettura" => letti.push(format!("modello.{}", parole[1])),
                "funzione" | "script" => pezzi.push(Pezzo {
                    funzione: parole[0] == "funzione",
                    nome: parole[1].to_string(),
                    parametri: Vec::new(),
                    codice: String::new(),
                }),
                "parametro" => {
                    let v = serde_json::from_str(&parole[2..].join(" ")).expect("predefinito JSON");
                    pezzi
                        .last_mut()
                        .unwrap()
                        .parametri
                        .push((parole[1].to_string(), v));
                }
                _ => {}
            }
        }
        (letti, pezzi)
    }

    #[tokio::test]
    async fn i_modelli_dell_ide_girano() {
        let cartella = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../editor/src/logica/modelli");
        let mut file: Vec<_> = std::fs::read_dir(&cartella)
            .unwrap_or_else(|e| panic!("{}: {e}", cartella.display()))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "py"))
            .collect();
        file.sort();
        assert_eq!(file.len(), 10, "i dieci modelli del piano: {file:?}");

        for percorso in file {
            let nome_file = percorso.file_name().unwrap().to_string_lossy().to_string();
            let (letti, pezzi) = leggi(&std::fs::read_to_string(&percorso).unwrap());
            assert!(!pezzi.is_empty(), "{nome_file}: nessun pezzo");

            let db = Arc::new(TagDb::new(64));
            for id in &letti {
                db.set(id.clone(), TagValue::Int(1), hmi_core::TagQuality::Good)
                    .await;
            }
            let e = Engine::new(db.clone(), Arc::new(TagWriteBus::new()));
            let (tx, _rx) = mpsc::unbounded_channel();
            e.set_telegram_sink(Some(tx));
            let registro: std::collections::HashMap<String, hmi_core::FunctionDef> = pezzi
                .iter()
                .filter(|p| p.funzione)
                .map(|p| {
                    let def = hmi_core::FunctionDef {
                        id: p.nome.clone(),
                        name: p.nome.clone(),
                        description: None,
                        code: p.codice.clone(),
                        params: p
                            .parametri
                            .iter()
                            .map(|(n, v)| hmi_core::FunctionParam {
                                name: n.clone(),
                                default: Some(v.clone()),
                            })
                            .collect(),
                        min_role: None,
                    };
                    (p.nome.clone(), def)
                })
                .collect();
            e.set_functions_registry(Some(Arc::new(tokio::sync::RwLock::new(registro))));

            for p in &pezzi {
                let out = e.check(p.codice.clone()).await;
                assert!(
                    out.ok && out.rilievi.is_empty(),
                    "{nome_file} / {}: il controllo lo rifiuta: {:?}\n{}",
                    p.nome,
                    out.rilievi,
                    p.codice
                );
                let argomenti: serde_json::Map<String, serde_json::Value> =
                    p.parametri.iter().cloned().collect();
                for giro in 1..=2 {
                    let r = if p.funzione {
                        e.execute_with_args(p.codice.clone(), argomenti.clone(), &p.nome)
                            .await
                    } else {
                        e.execute(p.codice.clone(), &p.nome).await
                    };
                    if let Err(errore) = r {
                        panic!(
                            "{nome_file} / {} (giro {giro}): {errore}\n{}",
                            p.nome, p.codice
                        );
                    }
                }
            }
        }
    }
}

/// Il giro leggero (11-11-2026): il timeout si controlla solo durante `exec`,
/// il codice compilato si tiene fra un giro e l'altro, e la scadenza non ha
/// più un thread che dorme. Come i test di L0, girano con e senza
/// RestrictedPython e asseriscono la stessa cosa.
#[cfg(test)]
mod tests_giro_leggero {
    use super::*;

    fn motore() -> Engine {
        Engine::new(Arc::new(TagDb::new(16)), Arc::new(TagWriteBus::new()))
    }

    /// Un ciclo infinito si ferma ancora, e si ferma **davvero**: Tokio smette
    /// di aspettare allo scadere (e vince la corsa col trace, come prima), ma il
    /// thread deve uscire dal ciclo subito dopo invece di girare per sempre.
    /// Lo si vede dal contatore che lo script scrive: dopo lo scadere sta fermo.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn un_ciclo_infinito_si_ferma_davvero() {
        let db = Arc::new(TagDb::new(16));
        let mut e = Engine::new(db.clone(), Arc::new(TagWriteBus::new()));
        e.timeout = Duration::from_millis(300);
        let err = e
            .execute(
                "n = 0\nwhile True:\n    n = n + 1\n    tags.write('giri', n)\n".into(),
                "loop",
            )
            .await
            .expect_err("il ciclo doveva essere interrotto");
        assert!(
            err.contains("timed out") || err.contains("TimeoutError"),
            "{err}"
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
        let prima = db.snapshot().await.get("giri").map(|s| s.value.clone());
        tokio::time::sleep(Duration::from_millis(300)).await;
        let dopo = db.snapshot().await.get("giri").map(|s| s.value.clone());
        assert!(prima.is_some(), "lo script non ha mai scritto il contatore");
        assert_eq!(prima, dopo, "il ciclo gira ancora dopo lo scadere");
    }

    /// Il codice tenuto da parte è quello del testo: uno script modificato
    /// stampa il valore nuovo al giro dopo, non quello vecchio.
    #[tokio::test]
    async fn uno_script_modificato_si_ricompila() {
        let e = motore();
        let a = e.execute("print('prima')\n".into(), "s").await.unwrap();
        let a2 = e.execute("print('prima')\n".into(), "s").await.unwrap();
        let b = e.execute("print('dopo')\n".into(), "s").await.unwrap();
        assert_eq!(a.stdout, "prima\n");
        assert_eq!(a2.stdout, "prima\n", "dal codice tenuto da parte");
        assert_eq!(b.stdout, "dopo\n");
    }

    /// Un errore di sintassi non entra fra il codice compilato, e si
    /// ripresenta a ogni giro invece di sparire al secondo.
    #[tokio::test]
    async fn un_errore_di_sintassi_resta_un_errore() {
        let e = motore();
        for _ in 0..2 {
            let err = e
                .execute("if True print(1)\n".into(), "rotto")
                .await
                .unwrap_err();
            assert!(err.contains("SyntaxError"), "{err}");
        }
    }

    /// Lo stesso testo con e senza sandbox non si scambia il codice: quello di
    /// RestrictedPython chiama le guardie, che senza sandbox non ci sono.
    #[test]
    fn la_chiave_porta_la_sandbox() {
        assert!(HARNESS.contains("__sws_code_cache__.get((True, __sws_user_source__))"));
        assert!(HARNESS.contains("__sws_code_cache__.get((False, __sws_user_source__))"));
        assert!(HARNESS.contains("__sws_code_cache__[(__sws_sandbox__, __sws_user_source__)]"));
    }
}

#[cfg(test)]
mod tests_expressions {
    use super::*;
    use std::collections::HashMap;

    fn snap() -> HashMap<String, TagValue> {
        HashMap::from([
            ("OllamaTest".to_string(), TagValue::Int(0b1010_0110)),
            ("motore1.velocita".to_string(), TagValue::Float(12.5)),
        ])
    }

    /// One round, in order, an error in the middle that does not stop the
    /// others, and the same expression again from the cache.
    #[tokio::test]
    async fn several_expressions_in_one_round() {
        let bit = |n: u32| format!("(int(tags[\"OllamaTest\"]) >> {n}) & 1 == 1");
        let exprs = vec![
            bit(0),
            bit(1),
            "tags[\"manca\"]".to_string(),
            "x = 1".to_string(),
            bit(1),
            "tags[\"motore1.velocita\"] * 2".to_string(),
        ];
        let r = eval_expressions(exprs, snap()).await;
        assert_eq!(r[0], Ok(TagValue::Bool(false)));
        assert_eq!(r[1], Ok(TagValue::Bool(true)));
        assert!(
            r[2].as_ref().unwrap_err().contains("KeyError"),
            "{:?}",
            r[2]
        );
        assert!(
            r[3].as_ref().unwrap_err().contains("returned no value"),
            "{:?}",
            r[3]
        );
        assert_eq!(r[4], Ok(TagValue::Bool(true)));
        assert_eq!(r[5], Ok(TagValue::Float(25.0)));
        // The single form says the same.
        assert_eq!(
            eval_expression(bit(2), snap()).await,
            Ok(TagValue::Bool(true))
        );
    }

    /// An expression that changes `tags` does not change what the next reads.
    #[tokio::test]
    async fn each_expression_has_its_own_tags() {
        let r = eval_expressions(
            vec![
                "tags[\"OllamaTest\"] = 0\ntags[\"OllamaTest\"]".to_string(),
                "tags[\"OllamaTest\"]".to_string(),
            ],
            snap(),
        )
        .await;
        assert_eq!(r[0], Ok(TagValue::Int(0)));
        assert_eq!(r[1], Ok(TagValue::Int(0b1010_0110)));
    }

    fn sandbox_available() -> bool {
        probe_restricted_python()
    }

    /// D7 (18-11-2026): what a computed value does not need is refused, with
    /// its name, in every mode.
    #[tokio::test]
    async fn an_expression_cannot_import_loop_or_reach_hidden_names() {
        let cases = [
            ("__import__('os').getcwd()", "__import__"),
            ("import os\nos.getcwd()", "Import"),
            ("from os import getcwd\ngetcwd()", "ImportFrom"),
            ("x = 0\nfor i in range(3):\n    x = x + i\nx", "For"),
            ("x = 0\nwhile x < 3:\n    x = x + 1\nx", "While"),
            ("(lambda: 1)()", "Lambda"),
            ("def f():\n    return 1\nf()", "FunctionDef"),
            ("sum([i for i in range(3)])", "ListComp"),
            ("(1).__class__", "__class__"),
            ("try:\n    x = 1\nexcept Exception:\n    x = 2\nx", "Try"),
            ("x = 1\nx += 1\nx", "AugAssign"),
            ("sws_pow(2, 3)", "sws_pow"),
            ("'{0}'.format(1)", "format"),
            ("'a'.ljust(10)", "ljust"),
        ];
        let exprs: Vec<String> = cases.iter().map(|(e, _)| e.to_string()).collect();
        let r = eval_expressions(exprs, snap()).await;
        for ((expr, word), out) in cases.iter().zip(r) {
            let e = out.expect_err(expr);
            assert!(e.contains(word) && e.contains("not allowed"), "{expr}: {e}");
        }
    }

    /// In the sandbox `str.format` is refused, and so is any builtin that is
    /// not among the safe ones (`open`, `eval`).
    #[tokio::test]
    async fn in_the_sandbox_format_open_and_eval_are_refused() {
        if !sandbox_available() {
            return;
        }
        let r = eval_expressions(
            vec![
                "'{0}'.format(tags['OllamaTest'])".into(),
                "open('/etc/passwd').read()".into(),
                "eval('1+1')".into(),
                "round(tags['motore1.velocita'] * 2 + abs(-1), 1)".into(),
            ],
            snap(),
        )
        .await;
        assert!(r[0].is_err(), "{:?}", r[0]);
        assert!(r[1].is_err(), "{:?}", r[1]);
        assert!(r[2].is_err(), "{:?}", r[2]);
        assert_eq!(r[3], Ok(TagValue::Float(26.0)));
    }

    /// The builtins are the list of `EXPR_BUILTINS`, in every mode: `range`
    /// and `pow` are not there.
    #[tokio::test]
    async fn only_the_listed_builtins_exist() {
        let r = eval_expressions(
            vec![
                "range(3)".into(),
                "pow(2, 3)".into(),
                "getattr(1, 'real')".into(),
                "max(min(4, 9), abs(-2), int('3'), len('ab'), round(2.567, 2))".into(),
                "sorted(set([3, 1, 2]))[0] + sum(map(int, ['1', '2']))".into(),
            ],
            snap(),
        )
        .await;
        for out in &r[..3] {
            assert!(out.as_ref().unwrap_err().contains("NameError"), "{out:?}");
        }
        assert_eq!(r[3], Ok(TagValue::Int(4)));
        assert_eq!(r[4], Ok(TagValue::Int(4)));
    }

    /// A result too large to be a tag value is refused at once, instead of
    /// holding the interpreter or filling memory; the same operators on normal
    /// values keep working.
    #[tokio::test]
    async fn a_result_too_large_is_refused() {
        let big = [
            "10 ** 10 ** 10",
            "1 << 10 ** 9",
            "'x' * 10 ** 9",
            "[0] * 10 ** 9",
            "round(5, -10 ** 7)",
            "f'{1:>1000000000}'",
            "format(1, '>1000000000')",
        ];
        let normal = [
            ("2 ** 10", TagValue::Int(1024)),
            ("1 << 4", TagValue::Int(16)),
            ("7 % 3", TagValue::Int(1)),
            ("tags['motore1.velocita'] * 2", TagValue::Float(25.0)),
            ("'ab' * 2", TagValue::Str("abab".into())),
            ("f'{3.14159:.2f}'", TagValue::Str("3.14".into())),
            ("f'{\"a\"!r:>4}'", TagValue::Str(" 'a'".into())),
            ("format(3.14159, '.1f')", TagValue::Str("3.1".into())),
            ("round(2.567, 2)", TagValue::Float(2.57)),
        ];
        let mut exprs: Vec<String> = big.iter().map(|e| e.to_string()).collect();
        exprs.extend(normal.iter().map(|(e, _)| e.to_string()));
        exprs.push("'%d' % 3".into());
        let t0 = std::time::Instant::now();
        let r = eval_expressions(exprs, snap()).await;
        assert!(t0.elapsed().as_secs() < 5, "{:?}", t0.elapsed());
        for (expr, out) in big.iter().zip(&r) {
            let e = out.as_ref().expect_err(expr);
            assert!(
                e.contains("too large")
                    || e.contains("too long")
                    || e.contains("too wide")
                    || e.contains("too many"),
                "{expr}: {e}"
            );
        }
        for ((expr, want), out) in normal.iter().zip(&r[big.len()..]) {
            assert_eq!(out.as_ref(), Ok(want), "{expr}");
        }
        assert!(r.last().unwrap().as_ref().unwrap_err().contains("f-string"));
    }

    /// A refused expression keeps its error from the cache: the same text,
    /// every time.
    #[tokio::test]
    async fn a_refused_expression_gives_the_same_error_every_time() {
        let bad = "import os\nos.getcwd()".to_string();
        let r = eval_expressions(vec![bad.clone(), bad.clone()], snap()).await;
        let r2 = eval_expression(bad, snap()).await;
        assert!(r[0].is_err());
        assert_eq!(r[0], r[1]);
        assert_eq!(r[0], r2);
    }

    /// The nested values are read-only: an expression cannot change what the
    /// next one reads, and a missing attribute is an error, not `None`.
    #[tokio::test]
    async fn nested_values_are_read_only() {
        let mut s = snap();
        s.insert(
            "m".into(),
            TagValue::Struct(std::collections::BTreeMap::from([(
                "v".to_string(),
                TagValue::Int(5),
            )])),
        );
        s.insert(
            "a".into(),
            TagValue::Array(vec![TagValue::Int(1), TagValue::Int(2)]),
        );
        let r = eval_expressions(
            vec![
                "tags['m']['v'] = 9\n1".into(),
                "tags['m']['v'] + tags['m'].get('v') + len(tags['a']) + tags['a'][1]".into(),
                "tags['a'].append(3)".into(),
                "'abc'.uper()".into(),
            ],
            s,
        )
        .await;
        assert!(
            r[0].as_ref().unwrap_err().contains("TypeError"),
            "{:?}",
            r[0]
        );
        assert_eq!(r[1], Ok(TagValue::Int(14)));
        assert!(r[2].is_err(), "{:?}", r[2]);
        assert!(
            r[3].as_ref().unwrap_err().contains("AttributeError"),
            "{:?}",
            r[3]
        );
    }

    /// Every expression of the templates still compiles and runs: the subset
    /// of D7 covers what the projects use. A runtime error on the values of
    /// this test (a division, a string) is fine; a refused construct is not.
    #[tokio::test]
    async fn the_expressions_of_the_templates_still_run() {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/templates");
        let mut exprs = Vec::new();
        let mut snapshot = HashMap::new();
        for entry in std::fs::read_dir(&root).unwrap() {
            let p = entry.unwrap().path().join("project.yaml");
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let v: serde_yaml::Value = serde_yaml::from_str(&text).unwrap();
            for t in v["tags"].as_sequence().into_iter().flatten() {
                if let Some(id) = t["id"].as_str() {
                    snapshot.insert(id.to_string(), TagValue::Int(3));
                }
                if let Some(e) = t["expression"].as_str() {
                    exprs.push((p.display().to_string(), e.to_string()));
                }
            }
        }
        assert!(exprs.len() >= 10, "found only {} expressions", exprs.len());
        let r = eval_expressions(exprs.iter().map(|(_, e)| e.clone()).collect(), snapshot).await;
        for ((file, expr), out) in exprs.iter().zip(r) {
            if let Err(e) = out {
                let refused = [
                    "not allowed",
                    "SyntaxError",
                    "NameError",
                    "not safe",
                    "invalid attribute name",
                    "restricted name",
                    "too large",
                    "too long",
                    "f-string",
                ];
                assert!(
                    !refused.iter().any(|w| e.contains(w)),
                    "{file}: {expr}: {e}"
                );
            }
        }
    }

    #[test]
    fn the_tags_an_expression_reads() {
        assert_eq!(
            expression_reads("(int(tags[\"OllamaTest\"]) >> 3) & 1 == 1"),
            Some(vec!["OllamaTest".to_string()])
        );
        assert_eq!(
            expression_reads("round(tags['a.b'] / 1024, 1) + tags.get( 'c', 0)"),
            Some(vec!["a.b".to_string(), "c".to_string()])
        );
        // No tag at all: never re-evaluated by a change.
        assert_eq!(expression_reads("1 + 1"), Some(vec![]));
        // A name in a variable, a loop: always evaluated.
        assert_eq!(expression_reads("k = 'a'\ntags[k]"), None);
        assert_eq!(expression_reads("sum(tags.values())"), None);
        // Words that only contain «tags» are not reads.
        assert_eq!(
            expression_reads("mytags = 1\ntags_x = 2\nmytags"),
            Some(vec![])
        );
    }

    /// A `tags['x']` in a comment is not a read, and a comment that says
    /// «tags» does not make the scan give up (rc.30). A `#` in a string is
    /// not a comment, and an f-string still reads.
    #[test]
    fn expression_reads_ignores_comments() {
        let s = |v: &[&str]| Some(v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            expression_reads("# tags['old']\nround(tags['a'], 1)"),
            s(&["a"])
        );
        assert_eq!(
            expression_reads("# the tags of the rooms\ntags['a']"),
            s(&["a"])
        );
        assert_eq!(
            expression_reads("tags['a']  # was tags['b'] + tags.get('c')"),
            s(&["a"])
        );
        assert_eq!(
            expression_reads("'#' + str(tags['a']) + \"#\" + str(tags['b'])"),
            s(&["a", "b"])
        );
        assert_eq!(
            expression_reads("f\"{tags['a']:.1f} # °C\" + '''#\n''' + str(tags['b'])"),
            s(&["a", "b"])
        );
        assert_eq!(
            expression_reads("'it\\'s # not' + str(tags['a']) # tags['z']"),
            s(&["a"])
        );
        // A comment with any character keeps the text intact around it.
        assert_eq!(
            expression_reads("x = tags['a'] # è già «tags»\nx + tags['b']"),
            s(&["a", "b"])
        );
    }

    #[test]
    fn a_change_reaches_who_reads_the_tag_its_root_or_a_leaf() {
        let r = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(reads_changed(&r(&["OllamaTest"]), "OllamaTest"));
        assert!(!reads_changed(&r(&["OllamaTest"]), "OllamaTest_b0"));
        assert!(reads_changed(&r(&["motore1"]), "motore1.velocita"));
        assert!(reads_changed(&r(&["motore1.velocita"]), "motore1"));
        assert!(reads_changed(&r(&["zone"]), "zone[2].t"));
        assert!(!reads_changed(&r(&["motore1"]), "motore10.velocita"));
        assert!(!reads_changed(&r(&[]), "x"));
    }
}
