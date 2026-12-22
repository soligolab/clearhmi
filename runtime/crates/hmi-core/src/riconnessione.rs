//! La riconnessione delle sorgenti, una volta per tutti i protocolli (04-10-2026,
//! Fase 3 del piano tag).
//!
//! Fino a oggi Modbus, S7, EtherNet/IP, OPC-UA e HomeAssistant chiudevano il loro
//! task al primo errore di sessione, con un log — «stopped (save config to
//! retry)» — che non era vero: li riavviava il watchdog del supervisore, ogni 30
//! s, senza attesa crescente. HomeAssistant diceva in testa «Reconnects with 5 s
//! backoff» e non lo faceva.
//!
//! [`con_attesa`] esegue la sessione e, se cade, la riapre: 1 → 2 → 4 … 30 s,
//! interrompibile, con l'attesa che torna a 1 s dopo una sessione durata
//! abbastanza. Il log lo dice una volta per caduta, non a ogni secondo.

use std::future::Future;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

/// La prima attesa dopo una caduta.
pub const ATTESA_MIN: Duration = Duration::from_secs(1);
/// Il tetto delle attese.
pub const ATTESA_MAX: Duration = Duration::from_secs(30);
/// Una sessione durata almeno così era sana: la caduta successiva riparte da
/// [`ATTESA_MIN`] invece di continuare a raddoppiare.
pub const SESSIONE_SANA: Duration = Duration::from_secs(60);

/// Una caduta con lo stesso motivo della precedente non si riscrive prima di
/// così (07-11-2026): un dispositivo spento la notte faceva una riga ogni mezzo
/// minuto. Dopo, una riga dice quante ne sono state taciute.
pub const RIPETI_DOPO: Duration = Duration::from_secs(3600);

/// Cosa dire di una caduta: `Some(taciute)` = scriverla (con quante uguali si
/// sono taciute dall'ultima volta), `None` = è la stessa di prima, si tace.
/// `ultima`: il motivo dell'ultima detta, quando, e le taciute da allora.
pub fn da_dire(
    ultima: &mut Option<(String, Instant, u32)>,
    motivo: &str,
    adesso: Instant,
) -> Option<u32> {
    match ultima {
        Some((m, quando, n)) if m == motivo && adesso.duration_since(*quando) < RIPETI_DOPO => {
            *n += 1;
            None
        }
        _ => {
            let taciute = ultima
                .as_ref()
                .filter(|(m, ..)| m == motivo)
                .map_or(0, |u| u.2);
            *ultima = Some((motivo.to_string(), adesso, 0));
            Some(taciute)
        }
    }
}

/// [`da_dire`] with the expected absence of the source (17-12-2026, plan
/// `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, phase P3b).
/// `quiet`: the source is at rest now. Pure.
///
/// - At rest a fall is not said (`None`) and `ultima` does not change: a
///   silence at rest is not an error.
/// - `rested` remembers that a rest was seen since the last fall said.
/// - At the first fall after the rest `ultima` goes back to `None`, so the
///   fall is said even within [`RIPETI_DOPO`] of the same fall said before
///   the rest: it is the real fault, the device that does not wake up.
pub fn da_dire_a_riposo(
    ultima: &mut Option<(String, Instant, u32)>,
    rested: &mut bool,
    quiet: bool,
    motivo: &str,
    adesso: Instant,
) -> Option<u32> {
    if quiet {
        *rested = true;
        return None;
    }
    if std::mem::take(rested) {
        *ultima = None;
    }
    da_dire(ultima, motivo, adesso)
}

/// L'attesa dopo una caduta, data quella di prima e quanto è durata la
/// sessione appena caduta. Pura.
pub fn prossima_attesa(prima: Option<Duration>, durata_sessione: Duration) -> Duration {
    next_wait_capped(prima, durata_sessione, ATTESA_MAX)
}

/// [`prossima_attesa`] with a ceiling of the caller (09-12-2026, the
/// `reconnect_max_s` of Modbus TCP): a test bench wants a device that comes
/// back after a power cycle to be read again within seconds, not within 30 s.
pub fn next_wait_capped(
    prima: Option<Duration>,
    durata_sessione: Duration,
    cap: Duration,
) -> Duration {
    let cap = cap.max(Duration::from_millis(100));
    match prima {
        _ if durata_sessione >= SESSIONE_SANA => ATTESA_MIN.min(cap),
        None => ATTESA_MIN.min(cap),
        Some(p) => (p * 2).min(cap),
    }
}

/// Esegue `sessione` finché `cancel` non scatta. Ogni volta che torna con un
/// errore chiama `alla_caduta` (chi chiama marca Bad i suoi tag), aspetta e la
/// riapre. Una sessione che torna `Ok` è finita per volere suo (cancellata):
/// si esce.
pub async fn con_attesa<S, Fut, C, FutC>(
    sorgente: &str,
    cancel: CancellationToken,
    sessione: S,
    alla_caduta: C,
) where
    S: FnMut() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
    C: FnMut() -> FutC,
    FutC: Future<Output = ()>,
{
    giro(
        sorgente,
        None,
        ATTESA_MAX,
        cancel,
        || false,
        sessione,
        alla_caduta,
    )
    .await
}

/// [`con_attesa`] with the ceiling `cap` on the waits instead of [`ATTESA_MAX`].
pub async fn con_attesa_max<S, Fut, C, FutC>(
    sorgente: &str,
    cap: Duration,
    cancel: CancellationToken,
    sessione: S,
    alla_caduta: C,
) where
    S: FnMut() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
    C: FnMut() -> FutC,
    FutC: Future<Output = ()>,
{
    giro(sorgente, None, cap, cancel, || false, sessione, alla_caduta).await
}

/// [`con_attesa_max`] for a source with an expected absence (17-12-2026,
/// phase P3b). `quiet` says if the source is at rest now: a fall at rest goes
/// to DEBUG, and the first fall after the rest is said again
/// ([`da_dire_a_riposo`]). The backoff and `alla_caduta` do not change: the
/// source tries again as always.
pub async fn con_attesa_max_quiet<Q, S, Fut, C, FutC>(
    sorgente: &str,
    cap: Duration,
    cancel: CancellationToken,
    quiet: Q,
    sessione: S,
    alla_caduta: C,
) where
    Q: FnMut() -> bool,
    S: FnMut() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
    C: FnMut() -> FutC,
    FutC: Future<Output = ()>,
{
    giro(sorgente, None, cap, cancel, quiet, sessione, alla_caduta).await
}

/// Come [`con_attesa`], e in più **dice** se la sorgente risponde (28-10-2026,
/// piano «chi sta dall'altra parte»): la registra in `stato` all'inizio e ne
/// segna la caduta con l'errore. Il «risponde» lo segna la sessione stessa,
/// subito dopo essersi collegata — è lei a sapere quando lo è.
///
/// Modbus non la usa: tiene anche lo stato dei dispositivi, e lo scrive da sé.
pub async fn con_attesa_e_stato<S, Fut, C, FutC>(
    sorgente: &str,
    stato: &crate::stato_sorgenti::StatoSorgenti,
    cancel: CancellationToken,
    sessione: S,
    alla_caduta: C,
) where
    S: FnMut() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
    C: FnMut() -> FutC,
    FutC: Future<Output = ()>,
{
    stato.registra(sorgente, []);
    giro(
        sorgente,
        Some(stato),
        ATTESA_MAX,
        cancel,
        || false,
        sessione,
        alla_caduta,
    )
    .await
}

async fn giro<Q, S, Fut, C, FutC>(
    sorgente: &str,
    stato: Option<&crate::stato_sorgenti::StatoSorgenti>,
    cap: Duration,
    cancel: CancellationToken,
    mut quiet: Q,
    mut sessione: S,
    mut alla_caduta: C,
) where
    Q: FnMut() -> bool,
    S: FnMut() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
    C: FnMut() -> FutC,
    FutC: Future<Output = ()>,
{
    let mut attesa: Option<Duration> = None;
    let mut ultima: Option<(String, Instant, u32)> = None;
    // A rest seen since the last fall said. The rest is looked at when a
    // session opens and when it falls: a rest that begins and ends while one
    // session stays up is not seen, and the next fall follows `da_dire`.
    let mut rested = false;
    loop {
        rested |= quiet();
        let inizio = Instant::now();
        let esito = tokio::select! {
            _ = cancel.cancelled() => return,
            r = sessione() => r,
        };
        match esito {
            Ok(()) => return,
            Err(e) => {
                if let Some(st) = stato {
                    st.caduta(sorgente, format!("{e:#}"));
                }
                alla_caduta().await;
                let a = next_wait_capped(attesa, inizio.elapsed(), cap);
                attesa = Some(a);
                let motivo = format!("{e:#}");
                let at_rest = quiet();
                match da_dire_a_riposo(&mut ultima, &mut rested, at_rest, &motivo, Instant::now()) {
                    Some(0) => {
                        tracing::warn!(source = %sorgente, "sessione caduta: {motivo} — riprovo fra {} s", a.as_secs())
                    }
                    Some(n) => tracing::warn!(source = %sorgente,
                        "sessione caduta: {motivo} — riprovo fra {} s (ancora: {n} volte nell'ultima ora, taciute)", a.as_secs()),
                    None if at_rest => tracing::debug!(source = %sorgente,
                        "session fell during the expected absence: {motivo} — retrying in {} s", a.as_secs()),
                    None => {
                        tracing::debug!(source = %sorgente, "sessione caduta: {motivo} — riprovo fra {} s", a.as_secs())
                    }
                }
                tokio::select! {
                    _ = cancel.cancelled() => return,
                    _ = tokio::time::sleep(a) => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// La stessa caduta si dice una volta l'ora, con quante se ne sono taciute;
    /// un motivo diverso si dice subito.
    #[test]
    fn la_stessa_caduta_si_dice_una_volta_l_ora() {
        let t0 = Instant::now();
        let mut u = None;
        assert_eq!(da_dire(&mut u, "muto", t0), Some(0));
        assert_eq!(da_dire(&mut u, "muto", t0 + Duration::from_secs(30)), None);
        assert_eq!(da_dire(&mut u, "muto", t0 + Duration::from_secs(60)), None);
        assert_eq!(da_dire(&mut u, "muto", t0 + RIPETI_DOPO), Some(2));
        assert_eq!(da_dire(&mut u, "rifiutata", t0 + RIPETI_DOPO), Some(0));
        assert_eq!(da_dire(&mut u, "muto", t0 + RIPETI_DOPO), Some(0));
    }

    /// The expected absence (17-12-2026, phase P3b): at rest no line and
    /// `ultima` does not change; the first fall after the rest is said even
    /// within the hour of the same fall said before the rest; after it, the
    /// usual rule.
    #[test]
    fn at_rest_a_fall_is_not_said_and_the_first_after_is() {
        let t0 = Instant::now();
        let s = |n: u64| t0 + Duration::from_secs(n);
        let (mut u, mut rested) = (None, false);
        assert_eq!(
            da_dire_a_riposo(&mut u, &mut rested, false, "rifiutata", s(0)),
            Some(0)
        );
        let prima = u.clone();
        for n in 1..=10 {
            assert_eq!(
                da_dire_a_riposo(&mut u, &mut rested, true, "rifiutata", s(n)),
                None
            );
        }
        assert_eq!(u, prima, "at rest `ultima` does not change");
        assert_eq!(
            da_dire_a_riposo(&mut u, &mut rested, false, "rifiutata", s(60)),
            Some(0),
            "after the rest, said again within the hour"
        );
        assert_eq!(
            da_dire_a_riposo(&mut u, &mut rested, false, "rifiutata", s(90)),
            None,
            "then the usual rule"
        );
        // A rest seen at the opening of a session, then a fall after it.
        rested = true;
        assert_eq!(
            da_dire_a_riposo(&mut u, &mut rested, false, "rifiutata", s(120)),
            Some(0)
        );
        // Without a rest, the same as `da_dire`.
        let (mut a, mut b) = (None, None);
        let mut no = false;
        for n in [0, 30, 60, 3600, 3601] {
            assert_eq!(
                da_dire_a_riposo(&mut a, &mut no, false, "muto", s(n)),
                da_dire(&mut b, "muto", s(n))
            );
        }
    }

    /// The fall at rest still runs `alla_caduta` and the backoff: the source
    /// tries again as always.
    #[tokio::test(start_paused = true)]
    async fn at_rest_the_source_still_tries_again() {
        let tentativi = Arc::new(AtomicU32::new(0));
        let cadute = Arc::new(AtomicU32::new(0));
        let cancel = CancellationToken::new();
        let (t, c, k) = (tentativi.clone(), cadute.clone(), cancel.clone());
        let h = tokio::spawn(async move {
            con_attesa_max_quiet(
                "prova",
                Duration::from_secs(2),
                k,
                || true,
                || {
                    let t = t.clone();
                    async move {
                        t.fetch_add(1, Ordering::SeqCst);
                        anyhow::bail!("connessione rifiutata")
                    }
                },
                || {
                    let c = c.clone();
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                    }
                },
            )
            .await
        });
        // 1 + 2 + 2 s of waits: at the fourth attempt.
        tokio::time::sleep(Duration::from_millis(5_500)).await;
        assert_eq!(tentativi.load(Ordering::SeqCst), 4);
        assert_eq!(cadute.load(Ordering::SeqCst), 4);
        cancel.cancel();
        h.await.unwrap();
    }

    #[test]
    fn le_attese_crescono_fino_al_tetto_e_ripartono_dopo_una_sessione_sana() {
        let breve = Duration::from_millis(10);
        let mut a = prossima_attesa(None, breve);
        let mut viste = vec![a.as_secs()];
        for _ in 0..7 {
            a = prossima_attesa(Some(a), breve);
            viste.push(a.as_secs());
        }
        assert_eq!(viste, vec![1, 2, 4, 8, 16, 30, 30, 30]);
        assert_eq!(prossima_attesa(Some(ATTESA_MAX), SESSIONE_SANA), ATTESA_MIN);
    }

    #[test]
    fn a_ceiling_of_the_caller_stops_the_growth() {
        let breve = Duration::from_millis(10);
        let cap = Duration::from_secs(2);
        let mut a = next_wait_capped(None, breve, cap);
        let mut seen = vec![a.as_millis()];
        for _ in 0..4 {
            a = next_wait_capped(Some(a), breve, cap);
            seen.push(a.as_millis());
        }
        assert_eq!(seen, vec![1000, 2000, 2000, 2000, 2000]);
        // A ceiling under one second is also the first wait.
        let half = Duration::from_millis(500);
        assert_eq!(next_wait_capped(None, breve, half), half);
    }

    #[tokio::test(start_paused = true)]
    async fn riapre_la_sessione_e_si_ferma_col_cancel() {
        let tentativi = Arc::new(AtomicU32::new(0));
        let cadute = Arc::new(AtomicU32::new(0));
        let cancel = CancellationToken::new();
        let (t, c, k) = (tentativi.clone(), cadute.clone(), cancel.clone());
        let h = tokio::spawn(async move {
            con_attesa(
                "prova",
                k,
                || {
                    let t = t.clone();
                    async move {
                        t.fetch_add(1, Ordering::SeqCst);
                        anyhow::bail!("connessione rifiutata")
                    }
                },
                || {
                    let c = c.clone();
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                    }
                },
            )
            .await
        });
        // 1 + 2 + 4 s di attese: al quarto tentativo.
        tokio::time::sleep(Duration::from_millis(7_500)).await;
        assert_eq!(tentativi.load(Ordering::SeqCst), 4);
        assert_eq!(cadute.load(Ordering::SeqCst), 4);
        cancel.cancel();
        h.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn una_sessione_che_finisce_bene_non_si_riapre() {
        let tentativi = Arc::new(AtomicU32::new(0));
        let t = tentativi.clone();
        con_attesa(
            "prova",
            CancellationToken::new(),
            || {
                let t = t.clone();
                async move {
                    t.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            },
            || async {},
        )
        .await;
        assert_eq!(tentativi.load(Ordering::SeqCst), 1);
    }
}
