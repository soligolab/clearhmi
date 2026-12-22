mod log_file;
mod log_layer;

use anyhow::Context;
use clap::Parser;
use hmi_auth::{AuthState, Role};
use hmi_core::{AlarmDb, LogBus, TagDb, TagQuality, TagWriteBus, DEFAULT_LOG_CAPACITY};
use hmi_historian::Historian;
use hmi_pyscript::Engine as PyEngine;
use hmi_web::{
    router::{DerivedTagsRegistry, GeneratorTagsRegistry, RegistryCell, ScriptSupervisorCell},
    SourceSupervisor,
};
use hyper::body::Incoming;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as ConnBuilder;
use std::{
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
};
use tokio::net::TcpListener;
use tokio_rustls::{
    rustls::{
        pki_types::{CertificateDer, PrivateKeyDer},
        ServerConfig,
    },
    TlsAcceptor,
};
use tower::Service;
use tracing::{debug, error, info, warn};
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

use crate::log_layer::LogBusLayer;

#[derive(Parser, Debug)]
// `version`: `clearhmi-runtime --version` stampa la versione del Cargo.toml. Serve a
// chi ha in mano un'immagine o un binario e vuole sapere cos'è senza avviarlo
// (`podman run --rm <immagine> --version`); fino al 2026-09-10 rispondeva con
// l'uso del comando, come se fosse un errore.
#[command(name = env!("CARGO_BIN_NAME"), about = "HMI runtime", version)]
struct Args {
    /// Runtime config directory (TLS certificates stored here)
    #[arg(long, default_value = hmi_core::prodotto::container_path("config"))]
    config: PathBuf,

    /// La cartella dei progetti (una sottocartella per progetto). La
    /// WelcomeScreen ne elenca il contenuto; creare / aprire / chiudere lavorano
    /// dentro di essa — e da Q46 (2026-09-09) **solo** dentro di essa: il
    /// selettore di cartelle e `parent_path` non escono da qui.
    ///
    /// Si imposta anche con `HMI_PROJECTS_ROOT` (è la chiave che `runtime.env`
    /// usa sui dispositivi). Il default è `~/sws_projects`: **fuori dal repo**,
    /// così un clone pulito non porta con sé i progetti di qualcuno e un `git
    /// clean` non li cancella. Container e script passano il flag esplicito.
    #[arg(long, env = "HMI_PROJECTS_ROOT", default_value_os_t = projects_root_predefinita())]
    projects_root: PathBuf,

    /// Root directory containing bundled project templates (one subfolder
    /// per template, each with `template.yaml` + project files).
    /// Used by `GET /api/templates` and copied into new projects when the
    /// user picks a template in the WelcomeScreen.
    #[arg(long, default_value = hmi_core::prodotto::container_path("templates"))]
    templates_root: PathBuf,

    /// Il catalogo dei dispositivi noti del prodotto: `<marca>/<modello>.json`,
    /// riletti a ogni richiesta. Quelli dell'utente stanno in
    /// `<config>/catalogo-dispositivi` e vincono a parità di id.
    #[arg(long, default_value = hmi_core::prodotto::container_path("catalogo/dispositivi"))]
    catalog_root: PathBuf,

    /// Legacy single-project flag. When set, the runtime auto-opens this
    /// project at boot (backwards compat for the launcher scripts and operator
    /// containers).
    /// When unset, the runtime starts with no active project — the
    /// WelcomeScreen lists candidates from `--projects-root`.
    #[arg(long)]
    project: Option<PathBuf>,

    /// Directory where rotating JSONL log files are written.
    /// Defaults to `<projects_root>/logs`.
    #[arg(long)]
    logs: Option<PathBuf>,

    /// When set, the runtime also serves a static SPA bundle from this
    /// directory at the root path. Used for the single-binary deployment
    /// where the runtime container ships the editor's `dist/` and no
    /// separate Nginx container is needed.
    #[arg(long)]
    www: Option<PathBuf>,

    /// Shell command to spawn once the HTTPS listener answers `/health` OK.
    /// Used for kiosk-mode deployments on PX30 / RK3399: the runtime starts
    /// the browser itself, no operator login required.
    ///
    /// Typical value: `chromium --kiosk --no-sandbox --app=https://localhost:7443`
    /// or `epiphany-browser --application-mode https://localhost:7443`.
    ///
    /// The child process is launched fire-and-forget: it is not monitored,
    /// restarted, or killed by the runtime. If the browser dies, the runtime
    /// keeps running. Stdout/stderr of the child inherit from the runtime's
    /// stdio (visible in journald / podman logs).
    #[arg(long)]
    kiosk_browser: Option<String>,

    /// Spawn clearhmi-kiosk (WebKitGTK native window) once /health answers OK.
    /// Alternative to --kiosk-browser for devices without a full browser
    /// installed (Wayland compositor required, no desktop environment needed).
    /// The clearhmi-kiosk binary must be in the same directory as clearhmi-runtime.
    #[arg(long)]
    kiosk_wayland: bool,

    /// Kiosk mode: bind the viewer port to 127.0.0.1 instead of 0.0.0.0.
    /// The synoptic is then only reachable by a local browser (clearhmi-kiosk or
    /// Chromium kiosk launched on the same machine). The admin port is
    /// always bound to 0.0.0.0 so a technician's laptop can reach it.
    #[arg(long)]
    kiosk: bool,

    /// HTTPS port for the operator viewer (RuntimeViewer SPA, optional_auth).
    /// When omitted, the viewer is not started — only the admin IDE port is
    /// active (IDE-only mode, used by start_editor.sh on the developer's PC).
    /// Pass --viewer-port 7443 to enable the viewer (start_runtime.sh).
    #[arg(long)]
    viewer_port: Option<u16>,

    /// HTTPS port for the admin IDE (full App SPA, required_auth). Default: 7444.
    /// Era 8444 fino al 21-10-2026: la coppia si e spostata per lasciare la
    /// 8443 all'API REST di OpenPLC, che sul dispositivo deve poter girare
    /// accanto a SWS e restare usabile da sola.
    /// Override when running multiple runtime instances on the same host.
    #[arg(long, default_value_t = 7444u16)]
    admin_port: u16,

    /// Operator-only hardening (CRA attack-surface reduction, OPEN_QUESTIONS Q8):
    /// la porta admin porta solo la gestione remota (`deploy_only_app`), niente
    /// IDE servito dal dispositivo. Only the operator viewer + button-bound
    /// functions remain. Requires --viewer-port.
    #[arg(long)]
    no_admin: bool,

    /// Parla **MCP in sola lettura su stdio** invece di aprire i listener HTTP.
    ///
    /// Avvia tutto come sempre — il progetto si apre, il motore Python c'è, i
    /// supervisori partono — e al posto dei server mette un ciclo JSON-RPC su
    /// stdin/stdout che espone gli undici strumenti di lettura dell'assistente
    /// (`hmi_web::mcp`). Nessuno di quegli strumenti scrive.
    ///
    /// Il progetto è quello di `--project`, o quello attivo in
    /// `--projects-root` come in qualunque altro avvio.
    ///
    /// Su stdio il protocollo **è** stdout, quindi questa opzione sposta anche
    /// i log di `tracing` su stderr: due JSON sulla stessa riga non si
    /// distinguono, e il client si stacca.
    ///
    /// Esempio:
    ///   claude mcp add clearhmi -- clearhmi-runtime --mcp --project /percorso/al/progetto
    #[arg(long)]
    mcp: bool,

    /// Shortcut for local development: no authentication, a synthetic Admin
    /// as before 06-10-2026.
    ///
    /// It must be **asked for out loud** on the command line, and the process
    /// **refuses to start on a machine with a public address**. A private LAN
    /// is accepted, because the development IDE is opened from another PC.
    /// The CRA forbids default credentials, not a declared opt-out. The
    /// direction matters: before that date no password was the silent default
    /// of every IDE, now it is something one has to ask for.
    #[arg(long)]
    senza_autenticazione: bool,

    /// **L'autenticazione la fa il gateway**, non questo processo.
    ///
    /// Un progetto aperto nel cloud gira in un container suo, con montata
    /// **solo la cartella del progetto** (decisione 25): l'archivio delle
    /// identita non lo vede, quindi da solo non saprebbe autenticare nessuno.
    /// Chi sei glielo dice il gateway, in un'intestazione.
    ///
    /// Fidarsi di un'intestazione e sicuro **solo** se nessun altro puo'
    /// mandarla. Per questo serve anche il segreto in `HMI_SEGRETO_GATEWAY`,
    /// che il gateway passa al container quando lo crea e rimanda a ogni
    /// richiesta: senza, il processo **rifiuta di partire**. Non parte aperto
    /// e non parte «quasi protetto» — e il verso che conta, lo stesso di
    /// `--senza-autenticazione`.
    #[arg(long)]
    auth_delegata: bool,

    /// **Questo processo e il gateway**: una porta sola davanti a tutti i
    /// progetti, ognuno nel suo container.
    ///
    /// E l'opposto esatto di `--auth-delegata`: qui si conoscono gli utenti e
    /// si comanda podman, la si e comandati e l'identita arriva in
    /// un'intestazione. Le due bandiere insieme non hanno senso e il processo
    /// rifiuta di partire.
    #[arg(long)]
    gateway: bool,

    /// L'immagine da avviare per ogni progetto, con `--gateway`.
    ///
    /// Di norma la stessa immagine che sta girando: il gateway e un container
    /// come gli altri, e un figlio di versione diversa dal padre e una cosa
    /// che si sceglie, non che capita.
    #[arg(
        long,
        default_value = "ghcr.io/soligolab/clearhmi-runtime:latest-amd64"
    )]
    gateway_immagine: String,

    /// La rete podman su cui mettere i container dei progetti.
    ///
    /// Con la rete, il gateway li raggiunge per nome e **nessuna porta viene
    /// pubblicata**: dall'esterno della macchina i progetti non esistono, si
    /// passa di qui o non si passa. Senza, podman pubblica una porta su
    /// `127.0.0.1` — serve quando il gateway gira come processo normale e non
    /// come container, cioe mentre lo si sviluppa.
    #[arg(long)]
    gateway_rete: Option<String>,

    /// Dopo quanti minuti senza nessuna finestra collegata si spegne il
    /// container di un progetto.
    #[arg(long, default_value_t = 20)]
    gateway_fermo_minuti: u64,

    /// Quanti container di progetto possono stare accesi **insieme**, in
    /// tutto. `0` = nessun tetto.
    ///
    /// Diverso dalla quota per azienda (`max_progetti_aperti`): venti aziende
    /// da un progetto ciascuna non si fermano a vicenda, e su una macchina
    /// piccola venti container insieme sono gia' troppi.
    #[arg(long, default_value_t = 0)]
    gateway_max_container: usize,

    /// **Chiunque puo registrarsi da solo** su questo gateway, con la verifica
    /// dell'indirizzo per posta (30-10-2026). Chi si registra nasce con
    /// un'azienda sua, di cui e Sviluppatore, e tre progetti.
    ///
    /// Spenta di default, e va accesa di proposito: prima servono le condizioni
    /// d'uso riviste e una posta d'installazione che non finisca nello spam.
    /// Vedi `docs/archive/2026-10-26-aprire-sws-soligo-net.md`, ramo C.
    #[arg(long, env = "HMI_GATEWAY_REGISTRAZIONE")]
    gateway_registrazione: bool,

    /// **This gateway shows the terms of use and the privacy notice** of the
    /// cloud service at `/condizioni` and `/privacy` (17-12-2026), also while
    /// registration is closed: whoever has an account must still be able to
    /// read the texts that bind them.
    ///
    /// Off by default: the texts are Soligonet's, and a customer's own gateway
    /// does not show them. `--gateway-registrazione` turns them on too.
    ///
    /// The variable takes `1`/`0` as well as `true`/`false` (also `yes`/`no`,
    /// `on`/`off`): clap's default parser accepts only `true` and `false`, and
    /// the quadlet's `=1` would stop the gateway at start.
    #[arg(long, env = "HMI_GATEWAY_TESTI_LEGALI", value_parser = clap::builder::BoolishValueParser::new())]
    gateway_testi_legali: bool,

    /// **The space quota of the companies refuses the writes that grow**
    /// (18-12-2026): a new page, image, backup or project when the company is
    /// already at its `max_byte` (1 GB for whoever signs up). On by default.
    ///
    /// `--gateway-quota-spazio off` (or `HMI_GATEWAY_QUOTA_SPAZIO=0`) turns the
    /// refusals off: the space is still measured and shown in the console and
    /// in the IDE. It is the way out for a gateway where a workspace is already
    /// over its quota on the day the quota arrives.
    #[arg(
        long,
        env = "HMI_GATEWAY_QUOTA_SPAZIO",
        default_value_t = true,
        num_args = 0..=1,
        default_missing_value = "true",
        action = clap::ArgAction::Set,
        value_parser = clap::builder::BoolishValueParser::new()
    )]
    gateway_quota_spazio: bool,

    /// Who gets a mail when someone signs up and waits for approval. Empty =
    /// the platform administrators. The console link in the mail comes from
    /// `--cloud-url`.
    #[arg(long, env = "HMI_GATEWAY_APPROVAL_EMAIL")]
    gateway_approval_email: Option<String>,

    /// **The panel screens on a host of their own** (phase L5 of the remote
    /// link, 18-12-2026), e.g. `hmi.sws.soligo.net`.
    ///
    /// With it the ticket of a screen is an absolute address on this host,
    /// `/screen/*` answers only here (the other hosts send there), and this
    /// host serves nothing else: the page of a panel runs on an origin where
    /// the IDE never runs, so its scripts cannot read the cloud token. Its
    /// pages go back to `--cloud-url`, which must name another host under the
    /// same domain (the screen cookie is `SameSite=Strict`). The DNS record
    /// and the certificate of the host come first.
    ///
    /// Empty or absent = the screens stay on every host, as before.
    #[arg(long, env = "HMI_GATEWAY_SCHERMO_HOST")]
    gateway_schermo_host: Option<String>,

    /// **L'indirizzo del gateway a cui questo pannello si collega.**
    ///
    /// Un pannello sta nella rete di un cliente, dietro NAT: nessuno da fuori
    /// puo' aprire una connessione verso di lui. Quindi chiama lui, una volta,
    /// e tiene aperta quella chiamata — tutto quello che l'IDE nel cloud gli
    /// chiede passa da li' dentro.
    ///
    /// Esempio: `wss://tunnel.soligo.net/tunnel/v1`.
    ///
    /// **Anche da variabile d'ambiente**, ed e' la strada buona sul
    /// dispositivo: nel quadlet bastano tre righe `Environment=`, mentre
    /// aggiungere argomenti vorrebbe dire riscrivere `Exec=` per intero —
    /// cioe' ricomporre a memoria la riga di avvio su un pannello in campo,
    /// che e' il modo migliore per dimenticarsi `--www` e ritrovarsi una
    /// pagina bianca.
    #[arg(long, env = "HMI_TUNNEL_URL")]
    tunnel: Option<String>,

    /// The cloud IDE address (`https://sws.soligo.net`) put in the pairing QR
    /// as `<address>/#pair=<code>`. Used only while the panel waits for
    /// pairing with the tunnel open; empty = no QR, the code alone. Like the
    /// tunnel address it sits in the image (`ENV`) or in the installer's
    /// configuration, so a self-hosted cloud only changes that line.
    #[arg(long, env = "HMI_CLOUD_URL")]
    cloud_url: Option<String>,

    /// Il nome con cui questo pannello si presenta al gateway.
    ///
    /// Nella prima fetta lo si scrive a mano e deve combaciare con una riga di
    /// `pannelli.yaml` sul gateway. Quando ci sara' l'abbinamento col codice,
    /// questo lo scegliera' il gateway e il pannello se lo terra' da parte.
    #[arg(long, env = "HMI_TUNNEL_NOME")]
    tunnel_nome: Option<String>,

    /// Il token che autorizza questo pannello. Anche da `HMI_TUNNEL_TOKEN`,
    /// che e' il modo giusto su una macchina dove altri possono leggere la
    /// riga di comando dei processi.
    #[arg(long, env = "HMI_TUNNEL_TOKEN")]
    tunnel_token: Option<String>,

    /// Plain HTTP port for the TLS certificate acceptance helper page.
    /// Serves a small interactive page (no cert needed) that guides the user
    /// to accept the self-signed certificate and then redirects to the HTTPS IDE.
    /// Used by start_editor.sh and start_runtime.sh as the primary entry point
    /// for first-time or post-.run-reset access.
    #[arg(long)]
    http_port: Option<u16>,

    /// The power-fail input of a device with a UPS: a sysfs GPIO value file
    /// that reads 1 while mains is present. When it falls the device reboots
    /// (`hmi_web::power_fail`). Passed by the Tiny TY launcher on the boards
    /// that have a UPS; absent, nothing is watched.
    #[arg(long, env = "HMI_POWER_FAIL_INPUT")]
    power_fail_input: Option<PathBuf>,

    /// Default automatic-backup interval in minutes when a project doesn't
    /// set its own `auto_backup_interval_minutes` in `project.yaml` (Config →
    /// Backup in the editor). 0 (default) means disabled by default — a
    /// project can still opt in with its own setting. Backups go under
    /// `<project>/backups/<UTC-timestamp>/` and cover `project.yaml`,
    /// `synoptics/`, `users.yaml`, `history/`, `recipes/`. Triggered via the
    /// `/api/backups` POST endpoint on demand regardless of this setting.
    #[arg(long, default_value_t = 0u64)]
    auto_backup_interval_minutes: u64,

    /// Default retention (how many auto-backups to keep) when a project
    /// doesn't set its own `auto_backup_retention`. Older ones are pruned
    /// after each auto-backup. Manual backups created via the API are also
    /// subject to this cap. 0 disables pruning (keep everything — careful on
    /// small disks).
    #[arg(long, default_value_t = 20u64)]
    auto_backup_retention: u64,
}

// HTML page served on the plain-HTTP companion port to guide certificate acceptance.
// Placeholders replaced at startup: __ADMIN_PORT__ with the actual admin port,
// __VIEWER_PORT__ with the viewer port or the empty string when no viewer is
// bound (start_editor.sh). Ogni PORTA e' un origin TLS separato per il
// browser: accettare il certificato per :7444 non copre :7443 — visto dal
// vivo (il pulsante Viewer restava "irraggiungibile" a IDE funzionante), la
// pagina deve guidare all'accettazione di ENTRAMBI e reindirizzare solo
// quando tutti gli origin rispondono.
// /cert on this HTTP port serves the TLS cert file for direct download.
const CERT_PAGE_TEMPLATE: &str = r##"<!DOCTYPE html>
<html lang="it">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>ClearHMI — Certificato TLS</title>
  <style>
    *{box-sizing:border-box}
    body{font-family:system-ui,sans-serif;background:#0f172a;color:#e2e8f0;
         display:flex;flex-direction:column;align-items:center;justify-content:center;
         min-height:100vh;margin:0;padding:24px;gap:0}
    h2{margin:0 0 8px;font-size:20px;font-weight:600;text-align:center}
    .lead{margin:0 0 28px;color:#94a3b8;text-align:center;max-width:400px;line-height:1.5;font-size:14px}
    .card{background:#1e293b;border:1px solid #334155;border-radius:10px;
          padding:20px 24px;max-width:480px;width:100%;margin-bottom:16px}
    .card h3{margin:0 0 10px;font-size:14px;font-weight:600;color:#cbd5e1}
    .card p{margin:0 0 12px;font-size:13px;color:#94a3b8;line-height:1.5}
    .row{display:flex;gap:8px;align-items:center}
    input[type=text]{flex:1;background:#0f172a;border:1px solid #334155;border-radius:6px;
                     padding:7px 10px;color:#e2e8f0;font-size:13px;font-family:monospace}
    .btn{padding:7px 16px;border:none;border-radius:6px;cursor:pointer;
         font-size:13px;font-weight:500;white-space:nowrap}
    .btn-blue{background:#2563eb;color:#fff}
    .btn-blue:hover{background:#1d4ed8}
    .btn-slate{background:#334155;color:#e2e8f0}
    .btn-slate:hover{background:#475569}
    a.btn{text-decoration:none;display:inline-block}
    #status{margin-top:4px;font-size:12px;color:#64748b;text-align:center;min-height:18px}
    .divider{color:#334155;margin:0 0 16px;text-align:center;font-size:12px}
  </style>
</head>
<body>
  <svg width="40" height="40" viewBox="0 0 24 24" fill="none" stroke="#3b82f6"
       stroke-width="1.5" style="margin-bottom:12px">
    <rect x="3" y="11" width="18" height="11" rx="2" ry="2"/>
    <path d="M7 11V7a5 5 0 0110 0v4"/>
  </svg>
  <h2>Certificato TLS non approvato</h2>
  <p class="lead">ClearHMI usa un certificato self-signed. Il browser deve approvarlo una volta prima di poter accedere all'IDE.</p>

  <div class="card">
    <h3>Opzione A — accettazione rapida (una sessione)</h3>
    <p>Apri (o copia nella <strong>barra degli indirizzi</strong>) ciascun indirizzo qui sotto e
       clicca "Avanzate" &rarr; "Procedi" per accettare il certificato.
       <strong>Ogni porta va accettata separatamente</strong>: sono origin diversi per il browser.</p>
    <div class="row" style="margin-bottom:8px">
      <span id="ok-admin" style="width:18px;text-align:center">•</span>
      <input id="url" type="text" readonly value="">
      <a id="open-admin" class="btn btn-slate" href="#" target="_blank">Apri ↗</a>
    </div>
    <div class="row" id="viewer-row" style="display:none">
      <span id="ok-viewer" style="width:18px;text-align:center">•</span>
      <input id="url-viewer" type="text" readonly value="">
      <a id="open-viewer" class="btn btn-slate" href="#" target="_blank">Apri ↗</a>
    </div>
    <p id="status" style="margin-top:8px"></p>
  </div>

  <div class="divider">— oppure —</div>

  <div class="card">
    <h3>Opzione B — installazione permanente (consigliata)</h3>
    <p>Scarica il certificato e importalo nel browser. Dopo l'importazione non verrà mai più chiesto.</p>
    <div class="row">
      <a class="btn btn-blue" href="/cert" download="sws.crt">Scarica sws.crt</a>
      <span style="font-size:12px;color:#64748b">
        Chrome: Impostazioni &rarr; Privacy &rarr; Sicurezza &rarr; Gestisci certificati &rarr; Importa &rarr; seleziona sws.crt &rarr; "Autorità di certificazione"
      </span>
    </div>
  </div>

  <script>
    var ADMIN_PORT = '__ADMIN_PORT__';
    var VIEWER_PORT = '__VIEWER_PORT__';
    var host = window.location.hostname;
    var ADMIN_ORIGIN = 'https://' + host + ':' + ADMIN_PORT;
    var VIEWER_ORIGIN = VIEWER_PORT ? ('https://' + host + ':' + VIEWER_PORT) : null;

    document.getElementById('url').value = ADMIN_ORIGIN + '/health';
    document.getElementById('open-admin').href = ADMIN_ORIGIN + '/health';
    if (VIEWER_ORIGIN) {
      document.getElementById('viewer-row').style.display = 'flex';
      document.getElementById('url-viewer').value = VIEWER_ORIGIN + '/health';
      document.getElementById('open-viewer').href = VIEWER_ORIGIN + '/health';
    }

    // Un fetch per origin: il browser blocca ciascuno finche' il SUO
    // certificato non e' accettato. Si reindirizza solo quando TUTTI gli
    // origin rispondono — reindirizzare al primo ok lascerebbe il viewer non
    // accettato, che e' esattamente il problema visto dal vivo.
    var okAdmin = false, okViewer = !VIEWER_ORIGIN;
    function check(origin, markId, done) {
      fetch(origin + '/health').then(function(r) { done(r.ok); }).catch(function() { done(false); });
    }
    function mark(id, ok) {
      var el = document.getElementById(id);
      el.textContent = ok ? '✓' : '•';
      el.style.color = ok ? '#22c55e' : '#64748b';
    }
    function poll() {
      check(ADMIN_ORIGIN, 'ok-admin', function(ok) {
        okAdmin = ok; mark('ok-admin', ok);
        var proceed = function() {
          if (okAdmin && okViewer) {
            document.getElementById('status').textContent = 'Certificati approvati - reindirizzamento...';
            setTimeout(function() { window.location.href = ADMIN_ORIGIN + '/'; }, 800);
          } else {
            var missing = [];
            if (!okAdmin) missing.push('IDE :' + ADMIN_PORT);
            if (!okViewer) missing.push('viewer :' + VIEWER_PORT);
            document.getElementById('status').textContent = 'In attesa di accettazione: ' + missing.join(', ');
            setTimeout(poll, 1200);
          }
        };
        if (VIEWER_ORIGIN) {
          check(VIEWER_ORIGIN, 'ok-viewer', function(ok2) { okViewer = ok2; mark('ok-viewer', ok2); proceed(); });
        } else {
          proceed();
        }
      });
    }
    poll();
  </script>
</body>
</html>"##;

/// `~/sws_projects`, o `./sws_projects` se HOME non c'è (container spogli,
/// servizi senza home): mai una cartella dentro il repo, mai `/var/hmi` a caso.
fn projects_root_predefinita() -> PathBuf {
    match std::env::var_os("HOME") {
        Some(h) if !h.is_empty() => PathBuf::from(h).join("sws_projects"),
        _ => PathBuf::from("sws_projects"),
    }
}

fn main() -> anyhow::Result<()> {
    // The SWS_* names before the rename become HMI_* here, before any thread
    // (plan docs/plans/2026-12-20-rinomina-clearhmi.md, step B3).
    let old_names = hmi_core::env::adopt_old_names();
    run(old_names)
}

#[tokio::main]
async fn run(old_names: Vec<String>) -> anyhow::Result<()> {
    // Rustls 0.23 panics if multiple crypto providers end up in the dep graph
    // (e.g., `ring` via rcgen + `aws-lc-rs` via hyper-rustls/reqwest) without
    // an explicit call here.  `.ok()` silently accepts "already installed" in
    // case any upstream crate calls this first.
    rustls::crypto::ring::default_provider()
        .install_default()
        .ok();

    let args = Args::parse();

    // LogBus is built first so the tracing subscriber can hold an Arc clone.
    // Anything emitted by tracing from here on is captured in-memory in addition
    // to the JSON-to-stdout fmt layer.
    let log_bus = Arc::new(LogBus::new(DEFAULT_LOG_CAPACITY));

    // `from_default_env()` with RUST_LOG unset yields an empty filter that
    // rejects every event — that silently disabled the log panel until now.
    // Fall back to INFO so the launcher scripts and the container both produce logs out
    // of the box; power users still override with RUST_LOG=debug etc.
    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    // Il bus dei log ha un filtro suo (18-10-2026): il livello di base, che sale a
    // DEBUG per i soli moduli di SWS finché un amministratore di piattaforma lo
    // chiede dall'IDE (`hmi_core::logbus::richiedi_debug`). Le librerie (hyper,
    // rustls…) restano al livello di base: il loro DEBUG nel tunnel è rumore.
    // `reload` ricalcola da sé la cache dei punti di log a ogni cambio.
    use tracing_subscriber::{
        filter::{LevelFilter, Targets},
        reload, Layer,
    };
    let base = env_filter.max_level_hint().unwrap_or(LevelFilter::INFO);
    let filtro_bus = move |alzato: bool| {
        let t = Targets::new().with_default(base);
        if alzato && base < LevelFilter::DEBUG {
            t.with_target("sws", LevelFilter::DEBUG)
        } else {
            t
        }
    };
    let (bus_livello, bus_handle) = reload::Layer::new(filtro_bus(false));
    // Con `--mcp` stdout porta il protocollo: i log vanno su stderr, o il
    // JSON di `tracing` finisce in mezzo a quello di JSON-RPC.
    let strato_fmt = if args.mcp {
        fmt::layer()
            .json()
            .with_writer(std::io::stderr)
            .with_filter(env_filter)
            .boxed()
    } else {
        fmt::layer().json().with_filter(env_filter).boxed()
    };
    tracing_subscriber::registry()
        .with(strato_fmt)
        .with(LogBusLayer::new(log_bus.clone()).with_filter(bus_livello))
        .init();
    hmi_core::env::warn_old_names(&old_names);
    hmi_core::logbus::registra_alzatore(
        Box::new(move |alza| {
            let _ = bus_handle.reload(filtro_bus(alza));
        }),
        base >= LevelFilter::DEBUG,
    );

    // Mirror every captured event onto disk as JSONL, rotated by date.
    // Independent of the stdout fmt layer so the file survives orchestrator
    // log-capture quirks (podman/journald wrap policies). Errors inside the
    // writer go to stderr to avoid feedback loops via tracing → LogBus.
    // Default logs dir is a sibling of projects_root (not inside it), so that
    // list_projects never mistakes the log directory for a project.
    let logs_dir = args.logs.clone().unwrap_or_else(|| {
        args.projects_root
            .parent()
            .unwrap_or(&args.projects_root)
            .join("logs")
    });
    let retention_days = std::env::var("HMI_LOG_RETENTION_DAYS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(7u32);
    log_file::spawn_file_writer(log_bus.clone(), logs_dir.clone(), retention_days);

    info!(
        version        = hmi_core::project::runtime_version(),
        config         = %args.config.display(),
        projects_root  = %args.projects_root.display(),
        templates_root = %args.templates_root.display(),
        catalog_root = %args.catalog_root.display(),
        project        = ?args.project.as_ref().map(|p| p.display().to_string()),
        logs           = %logs_dir.display(),
        retention      = retention_days,
        www            = ?args.www.as_ref().map(|p| p.display().to_string()),
        "runtime starting"
    );

    // TLS follows config_dir/tls.crt: if it exists, start in HTTPS mode.
    // Otherwise serve plain HTTP — localhost is a "secure context" in all
    // modern browsers, so the editor works without any cert acceptance step.
    // The certificate comes from an Admin, who generates or uploads it from
    // the IDE, or from the block below: where the installer left the
    // browser-trust marker, the runtime generates it at first start.
    std::fs::create_dir_all(&args.config).context("creating config directory")?;
    // La cartella dei progetti deve esistere prima che qualcuno la elenchi: il
    // default è fuori dal repo (Q46) e su una macchina nuova non c'è ancora.
    std::fs::create_dir_all(&args.projects_root)
        .with_context(|| format!("creating projects root {}", args.projects_root.display()))?;
    // **HTTPS acceso da sé dove il browser del pannello si fida** (26-10-2026).
    // Il marcatore lo scrive l'installatore quando sull'host c'è `certutil` e
    // l'archivio NSS di `user` è scrivibile; da lì in poi un certificato nostro
    // viene importato come peer fidato e il kiosk non mostra avvisi. Senza
    // quella condizione il TLS resta una scelta, perché accenderlo
    // regalerebbe l'interstiziale al posto del sinottico — che è esattamente
    // ciò che la regola del 25-10 evitava pretendendo il certificato del
    // dispositivo. Quella strada è stata ritirata: la chiave che le serviva è
    // dichiarata un errore da chi fa PixsysOS.
    if !args.config.join("tls.crt").exists()
        && args
            .config
            .join(hmi_web::system::FILE_FIDUCIA_BROWSER)
            .exists()
    {
        match hmi_web::system::genera_certificato(&args.config) {
            Ok(()) => {
                info!("primo avvio con la fiducia del browser: certificato generato, HTTPS acceso")
            }
            Err(e) => warn!("non sono riuscito a generare il certificato ({e}): resto in chiaro"),
        }
    }
    let acceptor: Option<TlsAcceptor> = if args.config.join("tls.crt").exists() {
        Some(build_tls_acceptor(&args.config)?)
    } else {
        info!("no TLS certificate found — plain HTTP mode (enable via Device → Stato → Certificato TLS)");
        None
    };

    // Computed here (before the project auto-open below, which needs it to
    // resolve MQTT client ids) rather than nearer its other uses further
    // down — see `apply_loaded_project` in hmi-web::projects.
    let config_dir = Arc::new(args.config.clone());
    let instance_id = Arc::new(load_or_create_instance_id(&config_dir));
    info!(instance_id = %instance_id, "runtime instance id (used for random MQTT client ids)");

    let tag_db = Arc::new(TagDb::new(256));
    let bus = Arc::new(TagWriteBus::new());
    let alarm_db = Arc::new(AlarmDb::new(64));
    // 5_000 samples × ~100 tags ≈ a few MB. Adjust per-tag cap when we learn
    // realistic project sizes — for now this is the PoC sizing.
    // Historian starts RAM-only. open_project calls historian.swap_store() to
    // attach the per-project SQLite so history is isolated between projects.
    let historian = Arc::new(Historian::new(5_000));
    // CRA, onda 1 (15-10-2026): senza RestrictedPython gli script non partono.
    // Deroga solo esplicita, per lo sviluppo: l'immagine ufficiale la sandbox ce l'ha.
    let senza_sandbox = std::env::var("HMI_SCRIPT_SENZA_SANDBOX").as_deref() == Ok("1");
    hmi_pyscript::imposta_sandbox_obbligatoria(!senza_sandbox);
    if senza_sandbox {
        warn!("pyscript: HMI_SCRIPT_SENZA_SANDBOX=1 — gli script possono girare SENZA sandbox (solo sviluppo)");
    }
    let py_engine = PyEngine::new(tag_db.clone(), bus.clone());
    // Q49 — impronte TLS dei broker MQTT (TOFU), archivio a sé rispetto a
    // quello dei dispositivi (certificati::store_dispositivi): un broker non
    // è la stessa fiducia di un dispositivo, anche sullo stesso host.
    let mqtt_certificati = Arc::new(hmi_core::pin_tls::ImprontaStore::in_config(
        &config_dir,
        "mqtt_broker_conosciuti.yaml",
    ));
    let supervisor = SourceSupervisor::new(tag_db.clone(), bus.clone(), mqtt_certificati);
    // Il container di un progetto nel cloud non avvia sorgenti (25-10-2026):
    // l'impianto lo tocca il pannello collegato. Vedi `imposta_nel_cloud`.
    // **Qui, subito**: il progetto si apre al boot poche righe sotto, e il
    // primo collaudo l'aveva trovato impostato dopo — le sorgenti partivano.
    supervisor.imposta_nel_cloud(args.auth_delegata);
    // Empty registries — populated below from project.yaml (if present).
    let functions: hmi_web::router::FunctionsRegistry =
        Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new()));
    let derived_tags: DerivedTagsRegistry = Arc::new(tokio::sync::RwLock::new(Vec::new()));
    let generator_tags: GeneratorTagsRegistry = Arc::new(tokio::sync::RwLock::new(Vec::new()));
    let script_supervisor: ScriptSupervisorCell = Arc::new(tokio::sync::RwLock::new(None));

    // Env-var credentials are optional. Since 11-10-2026 a device without
    // users is **not** open: it is "waiting for pairing" and shows a code
    // (see `abbinamento.rs`). The old "no-auth mode, all routes are open"
    // survives only with `--senza-autenticazione`, which this file refuses
    // on a machine with a public address (a private LAN is accepted). Set
    // HMI_ADMIN_PASSWORD to seed a recovery admin account into a project
    // that has no users.
    let admin_user = std::env::var("HMI_ADMIN_USER").unwrap_or_else(|_| "admin".into());
    let admin_pwd = std::env::var("HMI_ADMIN_PASSWORD").unwrap_or_default();
    let mut accounts: Vec<(String, Role, String)> = vec![(admin_user, Role::Admin, admin_pwd)];
    if let Ok(pwd) = std::env::var("HMI_SUPERVISOR_PASSWORD") {
        let user = std::env::var("HMI_SUPERVISOR_USER").unwrap_or_else(|_| "supervisor".into());
        accounts.push((user, Role::Supervisor, pwd));
    }
    if let Ok(pwd) = std::env::var("HMI_OPERATOR_PASSWORD") {
        let user = std::env::var("HMI_OPERATOR_USER").unwrap_or_else(|_| "operator".into());
        accounts.push((user, Role::Operator, pwd));
    }
    if let Ok(pwd) = std::env::var("HMI_VIEWER_PASSWORD") {
        let user = std::env::var("HMI_VIEWER_USER").unwrap_or_else(|_| "viewer".into());
        accounts.push((user, Role::Viewer, pwd));
    }
    let ttl_secs = std::env::var("HMI_SESSION_TTL_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8 * 3600);
    let rate_limit = std::env::var("HMI_LOGIN_RATE_LIMIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let rate_window = std::env::var("HMI_LOGIN_RATE_WINDOW_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    let ttl = std::time::Duration::from_secs(ttl_secs);
    let rate_window_dur = std::time::Duration::from_secs(rate_window);

    // Active project handle — None until the user opens one (or until
    // --project auto-opens below for legacy single-project deploys).
    let active_dir: hmi_web::router::ActiveProjectDir = Arc::new(tokio::sync::RwLock::new(None));

    // Datastore registry: hot-swappable cell initialised empty.
    // Populated below from project.yaml (if --project was passed) or later
    // by open_project when the user opens a project via WelcomeScreen.
    let registry: RegistryCell = Arc::new(tokio::sync::RwLock::new(None));
    // Una copia che sopravvive a tutto: all'uscita serve ancora, per svuotare
    // la coda dello storico, e il `registry` di sopra se lo prendono le rotte.
    let registry_uscita = registry.clone();

    // Auth state: empty until a project is opened. When --project is set,
    // we swap to its users.yaml; otherwise the WelcomeScreen does it via
    // POST /api/projects/:name/open later.
    let auth = AuthState::empty(ttl, rate_limit, rate_window_dur);

    // Resolve which project to auto-open. The runtime is single-project: it
    // should always come back up serving the project on disk, in this order:
    //   1. explicit --project flag
    //   2. .active-project marker (written on every open, persistent)
    //   3. legacy .last-opened reboot marker (consumed once)
    //   4. the only project directory present under projects_root
    // Un'istanza IDE **non riapre niente da sola**: parte dalla schermata dei
    // progetti e aspetta che si scelga.
    //
    // Decisione del maintainer, 16-09-2026, dopo aver avviato l'editor e aver
    // visto il runtime collegarsi da solo al broker MQTT di casa sua, armare
    // sei allarmi e tenere aperti quattro tag in scrittura verso delle
    // tapparelle vere. Un IDE serve a modificare un progetto, non a governare
    // un impianto — e l'apertura automatica esiste per il caso opposto: un
    // pannello che riparte dopo un riavvio e deve tornare a far vedere
    // l'impianto senza che nessuno tocchi niente.
    //
    // `--project` esplicito continua a valere: chi lo passa lo ha chiesto.
    let ide_only = args.viewer_port.is_none();
    let project_arg = args.project.clone().or_else(|| {
        if ide_only {
            info!(
                "istanza IDE: nessun progetto riaperto automaticamente — si parte dalla \
                 schermata dei progetti"
            );
            return None;
        }
        // 2. Persistent "last active project" marker — NOT consumed, so a plain
        //    restart reopens the same project.
        let active = args.projects_root.join(".active-project");
        if let Ok(s) = std::fs::read_to_string(&active) {
            let p = std::path::PathBuf::from(s.trim());
            if p.is_dir() {
                info!(path = %p.display(), "auto-opening last active project (.active-project)");
                return Some(p);
            }
            warn!(path = %p.display(), ".active-project path no longer exists, ignoring");
        }
        // 3. Legacy reboot marker — consume so a clean start ignores it.
        let legacy = args.projects_root.join(".last-opened");
        if let Ok(s) = std::fs::read_to_string(&legacy) {
            let p = std::path::PathBuf::from(s.trim());
            let _ = std::fs::remove_file(&legacy);
            if p.is_dir() {
                info!(path = %p.display(), "auto-reopening project from .last-opened");
                return Some(p);
            }
            warn!(path = %p.display(), ".last-opened path no longer exists, ignoring");
        }
        // 4. Single-project fallback: open the only project on disk.
        match single_project_dir(&args.projects_root) {
            Some(p) => {
                info!(path = %p.display(), "auto-opening the only project present");
                Some(p)
            }
            None => None,
        }
    });

    // Servizi da avviare dopo router::build() per il progetto aperto al boot:
    // (notifiche, script globali). `None` = nessun progetto auto-aperto.
    let mut boot_services: Option<(
        Option<hmi_core::NotificationConfig>,
        Vec<hmi_core::GlobalScriptDef>,
        // La tabella lingue: le notifiche risolvono i token del messaggio
        // d'allarme, e al boot non c'è nessuno che riapra il progetto per
        // fargliela avere.
        hmi_core::LanguageTable,
    )> = None;

    if let Some(project_path) = project_arg {
        // Legacy auto-open path: bootstrap exactly as the single-project
        // runtime did, then mark this dir as active.
        //
        // Migrate legacy dot-prefixed dirs (.history/.bak/.opcua-pki) to
        // their visible names BEFORE resolving the PKI root below — same
        // migration `open_project` runs, see its doc comment for why these
        // two call sites are the only ones that need it.
        hmi_web::projects::migrate_legacy_project_dirs(&project_path);
        hmi_web::projects::migra_segreti_se_serve(&project_path);
        supervisor
            .set_pki_root(project_path.join("opcua-pki"))
            .await;
        match hmi_core::project::Project::load(&project_path) {
            Ok(mut project) => {
                // Notifiche e script globali si mettono da parte: i loro
                // supervisori vivono in AppState, che nasce in router::build()
                // più sotto, quindi non si possono avviare adesso — vedi
                // start_project_services.
                //
                // Il resto del caricamento passa da `apply_loaded_project`,
                // condivisa con `open_project` (hmi-web/src/projects.rs): prima
                // questo percorso ricopiava quella logica a mano, e ogni pezzo
                // dimenticato restava invisibile finché non serviva — storico,
                // notifiche e più di recente la risoluzione del client_id MQTT
                // sono finiti mancanti così, in tre occasioni separate.
                //
                // Stesso motivo per l'iniezione qui sotto: `open_project`
                // inietta un datastore SQLite di default quando il progetto
                // non ne ha uno esplicito in project.yaml, ma questo path di
                // auto-apertura al boot — il caso normale in un device in
                // campo — non lo faceva. Un progetto senza `datastores:`
                // esplicito partiva quindi senza storico allarmi, in
                // silenzio: nessuno store SQLite, nessun `journal_callback`
                // agganciato in `apply_loaded_project`.
                if project.datastores.is_empty() {
                    project
                        .datastores
                        .push(hmi_web::projects::default_datastore());
                }
                let languages = project.languages.clone();
                let (notifications, global_scripts) = hmi_web::projects::apply_loaded_project(
                    &project_path,
                    project,
                    &tag_db,
                    &registry,
                    &historian,
                    &alarm_db,
                    &supervisor,
                    &derived_tags,
                    &generator_tags,
                    &functions,
                    &config_dir,
                    &instance_id,
                    ide_only,
                )
                .await;
                boot_services = Some((notifications, global_scripts, languages));
            }
            Err(e) => {
                warn!(
                    "project.yaml not found or invalid — starting with empty tag database: {e:#}"
                );
            }
        }
        // Swap auth to point at this project's users.yaml, seeded from env.
        if let Err(e) = auth
            .swap_store(project_path.join("users.yaml"), accounts)
            .await
        {
            anyhow::bail!("failed to bootstrap auth from --project: {e}");
        }
        // Persist the choice so a plain restart reopens the same project.
        let marker = args.projects_root.join(".active-project");
        if let Err(e) = std::fs::write(&marker, project_path.to_string_lossy().as_bytes()) {
            warn!("could not write .active-project marker: {e}");
        }
        *active_dir.write().await = Some(project_path);
    } else {
        info!("no --project specified — starting with no active project (WelcomeScreen will list /api/projects)");
    }

    // Auto-backup loop. Always spawned (not gated on the CLI flag anymore):
    // a project's own `auto_backup_interval_minutes` (project.yaml) can
    // enable/override this even when the CLI default is 0, and a project can
    // be opened/switched/reconfigured at any point during the process
    // lifetime without a restart — so the effective interval/retention are
    // re-read from the currently-active project on every tick instead of
    // being fixed once at startup. Ticks every minute (the flag's own unit),
    // tracking per-project elapsed time so switching projects doesn't
    // immediately trigger a backup based on the previous project's clock.
    {
        let dir_handle = active_dir.clone();
        let cli_interval_min = args.auto_backup_interval_minutes;
        let cli_retention = args.auto_backup_retention as usize;
        // Thread suo e priorità bassa (27-10-2026): un backup copia file e può
        // aspettare. `sws-backup` in `htop`.
        hmi_core::motori::motore("hmi-backup", hmi_core::motori::GENTILEZZA_FONDO).spawn(
            async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
                tick.tick().await; // skip the immediate first tick
                let mut last_fired: Option<(PathBuf, std::time::Instant)> = None;
                loop {
                    tick.tick().await;
                    let dir_opt = dir_handle.read().await.clone();
                    let Some(dir) = dir_opt else {
                        last_fired = None;
                        continue;
                    }; // no project open

                    let dir_for_load = dir.clone();
                    let project = tokio::task::spawn_blocking(move || {
                        hmi_core::Project::load(&dir_for_load).ok()
                    })
                    .await
                    .unwrap_or(None);
                    let interval_min = project
                        .as_ref()
                        .and_then(|p| p.auto_backup_interval_minutes)
                        .unwrap_or(cli_interval_min);
                    if interval_min == 0 {
                        last_fired = None;
                        continue;
                    } // disabled for this project
                    let retention = project
                        .as_ref()
                        .and_then(|p| p.auto_backup_retention)
                        .map(|v| v as usize)
                        .unwrap_or(cli_retention);

                    let due = match &last_fired {
                        Some((last_dir, at)) if *last_dir == dir => {
                            at.elapsed() >= std::time::Duration::from_secs(interval_min * 60)
                        }
                        // Project just became active (or first tick since open):
                        // start the clock now rather than firing immediately, same
                        // "don't snapshot the moment it starts" spirit as before.
                        _ => {
                            last_fired = Some((dir.clone(), std::time::Instant::now()));
                            false
                        }
                    };
                    if !due {
                        continue;
                    }

                    let dir2 = dir.clone();
                    let result =
                        tokio::task::spawn_blocking(move || hmi_web::backups::backup_now(&dir2))
                            .await;
                    last_fired = Some((dir.clone(), std::time::Instant::now()));
                    match result {
                        Ok(Ok(path)) => {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("?")
                                .to_string();
                            info!(backup = %name, interval_min, retention, "auto-backup created");
                            if retention > 0 {
                                let dir3 = dir.clone();
                                let _ = tokio::task::spawn_blocking(move || {
                                    hmi_web::backups::prune_backups(&dir3, retention);
                                })
                                .await;
                            }
                        }
                        Ok(Err(e)) => warn!("auto-backup failed: {e}"),
                        Err(e) => warn!("auto-backup task panicked: {e}"),
                    }
                }
            },
        );
        info!(
            cli_interval_min = args.auto_backup_interval_minutes,
            cli_retention = args.auto_backup_retention,
            "auto-backup loop started (per-project override via project.yaml checked every tick)",
        );
    }

    // Alarm evaluator: every TagDb update is fed to AlarmDb, which re-evaluates
    // the alarms watching that tag and broadcasts any transitions.
    {
        let adb = alarm_db.clone();
        let tdb = tag_db.clone();
        let mut tag_rx = tag_db.subscribe();
        tokio::spawn(async move {
            loop {
                match tag_rx.recv().await {
                    // Fase 1b: un aggiornamento di una radice composita porta
                    // la struttura intera, ma un allarme sta su una **foglia**
                    // (`motore1.velocita`). Si espande: per un tag scalare
                    // `espandi_foglie` ritorna l'aggiornamento stesso, quindi
                    // il caso di sempre costa una `Vec` di un elemento.
                    Ok(update) => {
                        let t0 = std::time::Instant::now();
                        for (id, st) in tdb.espandi_foglie(&update).await {
                            adb.evaluate(&id, &st).await;
                        }
                        hmi_core::prestazioni::registra("allarmi", t0.elapsed());
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        warn!("alarm evaluator lagged by {n}");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    // I ritardi degli allarmi che scadono senza un valore nuovo (08-11-2026):
    // vedi `AlarmDb::scadenze`. Un secondo di granularità basta a un ritardo
    // che si scrive in secondi.
    {
        let adb = alarm_db.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
            loop {
                tick.tick().await;
                adb.scadenze().await;
            }
        });
    }

    // Derived tag evaluator. The round — which expressions, the quality of
    // each result (the worst of its inputs since the rc.30, test of the
    // rc.29, 23-11-2026), the writes — is `hmi_pyscript::run_derived_round`;
    // here stay the wake-ups.
    // - A burst of updates is drained into one batch: N source updates (e.g.
    //   populate_tags) cost one Python round, not N.
    // - A normal round evaluates the expressions that read a tag of the
    //   batch. Derived tags chain (17-11-2026); the round is skipped when
    //   every change is a derived tag it would write itself.
    // - A full round evaluates every expression, constants included: at
    //   start (the project opened, and its sources wrote, before this
    //   subscription), when the registry differs from the previous round
    //   (deploy, save, an edited expression) and after a `Lagged`, which loses
    //   transitions without saying which.
    {
        let db = tag_db.clone();
        let derived = derived_tags.clone();
        let mut tag_rx = tag_db.subscribe();
        tokio::spawn(async move {
            use tokio::sync::broadcast::error::{RecvError, TryRecvError};
            let mut state = hmi_pyscript::DerivedState::default();
            // The registry of the previous round; `None` makes the first full.
            let mut registry: Option<Vec<(String, String)>> = None;
            let mut changed: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut lagged = false;
            // A derived tag seeded again: a deploy reopened the project with
            // the same expressions, which the registry comparison can't see.
            let mut reseeded = false;
            loop {
                let registry_changed = {
                    let now = derived.read().await;
                    let differs = registry.as_deref() != Some(now.as_slice());
                    if differs {
                        registry = Some(now.clone());
                    }
                    differs
                };
                if registry_changed {
                    state.registry_changed();
                }
                if let Some(pairs) = registry.as_deref().filter(|p| !p.is_empty()) {
                    let full = registry_changed || lagged || reseeded;
                    hmi_pyscript::run_derived_round(&db, pairs, &changed, full, &mut state).await;
                }
                changed.clear();
                lagged = false;
                reseeded = false;
                match tag_rx.recv().await {
                    Ok(first) => {
                        reseeded |= hmi_pyscript::reseeds_a_derived(&first, registry.as_deref());
                        changed.insert(first.id);
                    }
                    Err(RecvError::Lagged(n)) => {
                        debug!("derived tag evaluator lagged by {n}: full round");
                        lagged = true;
                    }
                    Err(RecvError::Closed) => break,
                }
                loop {
                    match tag_rx.try_recv() {
                        Ok(u) => {
                            reseeded |= hmi_pyscript::reseeds_a_derived(&u, registry.as_deref());
                            changed.insert(u.id);
                        }
                        Err(TryRecvError::Lagged(_)) => lagged = true,
                        Err(_) => break,
                    }
                }
            }
        });
    }

    // Generator tag supervisor (T-69 Fase D): a differenza dei tag derivati
    // sopra (event-driven, reagisce ai cambi di TagDb), un generatore è
    // funzione PURA del tempo — serve un tick proprio, non un evento a cui
    // agganciarsi. Tick fisso a 100ms indipendente dal periodo del singolo
    // generatore: abbastanza fitto per un'onda liscia anche a periodi brevi
    // (es. 1s), senza sprecare un thread per generatore.
    //
    // The ticks sit on the wall clock (27-11-2026, `next_generator_tick`):
    // each turn sleeps to the next multiple of 100 ms and computes the value
    // at that instant, not at the moment it wakes up. So a peak falls on a
    // tick, and a late wake-up or an NTP correction does not move the wave.
    {
        let db = tag_db.clone();
        let generators = generator_tags.clone();
        tokio::spawn(async move {
            let wall_ms = || {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0)
            };
            loop {
                let tick_ms = hmi_core::project::next_generator_tick(wall_ms());
                let wait = (tick_ms - wall_ms()).clamp(0, hmi_core::project::GENERATOR_TICK_MS);
                tokio::time::sleep(std::time::Duration::from_millis(wait as u64)).await;
                let pairs = generators.read().await.clone();
                if pairs.is_empty() {
                    continue;
                }
                for (id, spec) in pairs {
                    let value = spec.value_at(tick_ms);
                    // Il generatore calcola in virgola mobile — una rampa e
                    // una funzione continua del tempo — ma il tag ha un tipo
                    // dichiarato, e quello comanda: una rampa 0..100 su un
                    // `u8` vale 41, non 41,333333333333336. Segnalato dal
                    // maintainer l'08-10-2026.
                    db.set_tipizzato(id, hmi_core::TagValue::Float(value), TagQuality::Good)
                        .await;
                }
            }
        });
    }

    // Alarm webhook dispatcher: subscribe to the alarm broadcast; for every
    // transition to ACTIVE fire an HTTP POST to `notify_url` (best-effort).
    {
        let mut alarm_rx = alarm_db.subscribe();
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .build()
            .unwrap_or_default();
        tokio::spawn(async move {
            loop {
                match alarm_rx.recv().await {
                    Ok(state) => {
                        // Bump the Prometheus counter on every transition we
                        // observe (active or recovery), labelled by direction
                        // + severity. This is the single broadcast all alarms
                        // flow through, so it's the right spot for the metric.
                        let direction = if state.active {
                            "activated"
                        } else {
                            "recovered"
                        };
                        let severity = format!("{:?}", state.severity);
                        metrics::counter!("sws_alarm_transitions_total",
                            "direction" => direction.to_string(),
                            "severity"  => severity,
                        )
                        .increment(1);
                        // Only notify on fresh activation (not ack or recovery).
                        if !state.active {
                            continue;
                        }
                        let Some(url) = &state.def.notify_url else {
                            continue;
                        };
                        if url.trim().is_empty() {
                            continue;
                        }
                        let payload = serde_json::json!({
                            "id":       state.def.id,
                            "message":  state.message,
                            "severity": format!("{:?}", state.severity),
                            "tag":      state.def.tag,
                            "ts_ms":    state.activated_at_ms,
                            "value":    state.last_value,
                        });
                        let url = url.clone();
                        let client = http.clone();
                        tokio::spawn(async move {
                            match client.post(&url).json(&payload).send().await {
                                Ok(r) => {
                                    info!(alarm = %payload["id"], status = r.status().as_u16(), "alarm webhook sent")
                                }
                                Err(e) => {
                                    warn!(alarm = %payload["id"], url, "alarm webhook failed: {e}")
                                }
                            }
                        });
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                        warn!("alarm webhook dispatcher lagged by {n}");
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    // Historian recorder: append every TagDb update to the per-tag ring buffer.
    historian.clone().spawn_recorder(tag_db.clone());

    // Datastore registry recorder: routes updates to external backends.
    // Spawned at startup if --project already has datastores; also spawned
    // dynamically by open_project when the user opens a project later.
    // Già avviato da `apply_loaded_project` se il progetto è stato aperto qui
    // sopra: `spawn_recorder` non ne avvia un secondo (26-09-2026, prima erano
    // due sullo stesso registro). Mai nell'IDE, che non registra dati.
    if !ide_only {
        if let Some(reg) = registry.read().await.as_ref().map(Arc::clone) {
            reg.spawn_recorder(tag_db.clone());
        }
    }

    let started_at = std::time::Instant::now();

    // Parse HMI_IP_ALLOWLIST="10.0.1.0/24,10.0.0.0/8".
    // Empty / unset → no restriction (all IPs allowed).
    let ip_allowlist: Arc<Vec<(IpAddr, u8)>> = Arc::new(
        std::env::var("HMI_IP_ALLOWLIST")
            .unwrap_or_default()
            .split(',')
            .filter_map(|entry| {
                let entry = entry.trim();
                if entry.is_empty() {
                    return None;
                }
                let (addr_str, prefix_str) = if let Some(pos) = entry.find('/') {
                    (&entry[..pos], &entry[pos + 1..])
                } else {
                    (entry, "32")
                };
                let addr: IpAddr = addr_str.parse().ok()?;
                let prefix: u8 = prefix_str.parse().ok()?;
                Some((addr, prefix))
            })
            .collect(),
    );
    if !ip_allowlist.is_empty() {
        info!(
            entries = ip_allowlist.len(),
            "IP allowlist active for /api/auth/login"
        );
    }

    let cert_path: Option<Arc<PathBuf>> = acceptor
        .as_ref()
        .map(|_| Arc::new(args.config.join("tls.crt")));
    let http_cert_path: Option<PathBuf> = cert_path.as_ref().map(|p| (**p).clone());

    // Append-only audit log (OPEN_QUESTIONS Q8). One file spanning the process
    // lifetime (not per-project) so the trail survives project switches.
    // HMI_AUDIT_KEY (if set) enables HMAC signing on top of the hash chain.
    let audit_key = std::env::var("HMI_AUDIT_KEY")
        .ok()
        .filter(|k| !k.is_empty())
        .map(|k| k.into_bytes());
    if audit_key.is_none() {
        info!("HMI_AUDIT_KEY not set — audit log is hash-chained but unsigned (tamper-evident, not tamper-resistant)");
    }
    // A device keeps at most 16 MB of log (review of the rc.30: it was never
    // pruned). The gateway prunes by age instead (12 months, `ciclo_account`).
    let audit = hmi_audit::AuditLog::open(config_dir.join("audit.jsonl"), audit_key);
    let audit = Arc::new(if args.gateway {
        audit
    } else {
        audit.with_size_cap(16 * 1024 * 1024)
    });

    // Ritenzione automatica dei datastore (20-10-2026, piano
    // docs/archive/2026-10-20-ritenzione-automatica.md). Come i backup automatici:
    // batte ogni minuto e rilegge il progetto attivo a ogni giro, così un'ora
    // cambiata o un progetto riaperto valgono senza riavvio. Il giro vero è una
    // volta al giorno, all'ora del progetto, e solo sui datastore confermati.
    {
        let dir_handle = active_dir.clone();
        let reg = registry.clone();
        let audit = audit.clone();
        // Thread suo e priorità bassa (27-10-2026): la ritenzione cancella
        // righe una volta al giorno. `sws-ritenzione` in `htop`.
        hmi_core::motori::motore("hmi-ritenzione", hmi_core::motori::GENTILEZZA_FONDO).spawn(
            async move {
                let mut tick = tokio::time::interval(std::time::Duration::from_secs(60));
                tick.tick().await; // non all'avvio: il progetto si sta ancora aprendo
                loop {
                    tick.tick().await;
                    let Some(dir) = dir_handle.read().await.clone() else {
                        continue;
                    };
                    hmi_web::ritenzione::giro_se_dovuto(&dir, &reg, &audit).await;
                }
            },
        );
    }

    // Known-projects registry (recent projects list + custom-path projects
    // outside projects_root). Borrows config_dir; build() below takes it by
    // value afterward, so this must load first.
    let known_projects = Arc::new(
        hmi_web::project_registry::ProjectRegistry::load(&config_dir, &args.projects_root).await,
    );

    // ── L'autenticazione delegata non parte senza il suo segreto ───────────
    //
    // Fidarsi di un'intestazione va bene solo se nessun altro puo' mandarla.
    // Il segreto e' cio' che lo garantisce: lo genera il gateway, lo passa al
    // container quando lo crea, e lo rimanda a ogni richiesta. Senza, qui si
    // **rifiuta di partire** invece di accettare chiunque dica di essere
    // chiunque — fallire chiuso e il punto di tutta la riga.
    let segreto_gateway = if args.auth_delegata {
        match std::env::var("HMI_SEGRETO_GATEWAY")
            .ok()
            .filter(|v| v.len() >= 16)
        {
            Some(v) => Some(v),
            None => {
                error!(
                    "--auth-delegata rifiutato: manca HMI_SEGRETO_GATEWAY (o e piu corto di 16 \
                     caratteri). Senza, chiunque raggiunga questa istanza potrebbe dichiararsi \
                     chi vuole in un'intestazione."
                );
                anyhow::bail!("--auth-delegata senza HMI_SEGRETO_GATEWAY");
            }
        }
    } else {
        None
    };

    // ── La scorciatoia di sviluppo non deve poter vivere su un server ───────
    if args.senza_autenticazione {
        match detect_lan_ip() {
            Some(ip) if raggiungibile_da_internet(ip) => {
                error!(
                    "--senza-autenticazione rifiutato: questa macchina e raggiungibile da \
                     Internet ({ip}). E una scorciatoia per lo sviluppo locale, non una \
                     configurazione: su un server esporrebbe l'IDE a chiunque."
                );
                anyhow::bail!("--senza-autenticazione su una macchina con indirizzo pubblico");
            }
            _ => {
                warn!(
                    "AUTENTICAZIONE DISATTIVATA (--senza-autenticazione): chiunque raggiunga \
                     questa istanza ha i poteri di amministratore. Solo per lo sviluppo locale."
                );
            }
        }
    }

    // ── Identita dell'installazione (chi apre l'IDE) ────────────────────────
    //
    // Solo sulle istanze IDE: su un dispositivo gli utenti sono quelli del
    // progetto, che viaggiano col deploy. Due archivi, due scopi — mescolarli
    // e il guasto del 14-09-2026 (vedi il crate `hmi-identita`).
    //
    // **Non dietro il gateway.** Li l'identita la dice chi sta davanti, e
    // aprire un archivio in un container di progetto vorrebbe dire crearne
    // uno vuoto a ogni apertura — con dentro un codice di primo accesso che
    // non serve a nessuno e che comparirebbe nei log.
    let identita = if ide_only && segreto_gateway.is_none() {
        match hmi_identita::Identita::apri(config_dir.join("identita.db")).await {
            Ok(i) => Some(i),
            Err(e) => {
                error!("archivio delle identita non apribile: {e}");
                return Err(e);
            }
        }
    } else {
        None
    };

    // Codice monouso del primo accesso: si genera solo se non c'e ancora
    // nessun utente, e si stampa dove lo legge chi ha accesso alla macchina.
    // E la prova di presenza fisica che sostituisce la fiducia in chi arriva
    // per primo alla pagina (decisione 42).
    let token_primo_accesso = match identita.as_ref() {
        Some(id) if !id.ha_utenti().await.unwrap_or(true) => {
            let t = uuid::Uuid::new_v4().simple().to_string();
            let riga = "  ════════════════════════════════════════════════════════════";
            let avviso = format!(
                "\n{riga}\n  PRIMO ACCESSO — nessun utente in questa installazione.\n\n    codice: {t}\n\n  \
                 Aprilo nell'IDE e crea l'amministratore. Il codice vale\n  finche non esiste un utente, \
                 poi smette da se.\n{riga}\n\n"
            );
            // Con `--mcp` stdout porta il protocollo JSON-RPC: un banner lì in
            // mezzo stacca il client, e il difetto non si vede nei log perché
            // è il client a chiudere. Misurato il 22-10-2026, provandolo: sei
            // righe di banner prima della prima risposta.
            if args.mcp {
                eprint!("{avviso}");
            } else {
                print!("{avviso}");
            }
            Some(std::sync::Arc::new(t))
        }
        _ => None,
    };

    // ── Il gateway ──────────────────────────────────────────────────────────
    //
    // Si costruisce qui perche' deve esistere **prima** del router: le rotte
    // `/p/<azienda>/<progetto>/…` si registrano solo se c'e' una regia, e un
    // gateway senza podman e' una porta che si apre sul vuoto.
    let regia = if args.gateway {
        if args.auth_delegata {
            error!(
                "--gateway e --auth-delegata insieme non hanno senso: il primo comanda i                  container, il secondo e' comandato da chi li ha creati."
            );
            anyhow::bail!("--gateway con --auth-delegata");
        }
        let Some(podman) = hmi_web::gateway::podman::Podman::predefinito() else {
            error!(
                "--gateway rifiutato: nessun socket di podman. Su un utente normale si accende                  con `systemctl --user start podman.socket`."
            );
            anyhow::bail!("--gateway senza socket podman");
        };
        if !podman.raggiungibile().await {
            error!("--gateway rifiutato: il socket di podman c'e' ma non risponde.");
            anyhow::bail!("--gateway con podman muto");
        }
        // Il segreto sta su disco e non cambia fra due avvii: i container
        // sopravvivono al gateway, e dopo un riavvio li si riprende in carico
        // (`riadotta`) — con un segreto nuovo sarebbero tutti da buttare.
        let segreto = hmi_web::gateway::segreto_persistente(&config_dir)?;
        let schermo_host = match gateway_schermo_host(
            args.gateway_schermo_host.as_deref(),
            args.cloud_url.as_deref(),
        ) {
            Ok(h) => h,
            Err(e) => {
                error!("--gateway-schermo-host refused: {e}");
                anyhow::bail!("--gateway-schermo-host: {e}");
            }
        };
        match (&schermo_host, args.cloud_url.as_deref()) {
            (Some(h), Some(c)) => {
                info!("gateway: the panel screens answer only on https://{h}");
                if schermo_su_un_altro_sito(h, Some(c)) {
                    warn!(
                        "gateway: https://{h} and --cloud-url {c} are not on the same site: the screen cookie (SameSite=Strict) will not come back after the ticket, use a name under the same domain"
                    );
                }
            }
            (Some(h), None) => warn!(
                "gateway: the panel screens answer only on https://{h}, but without --cloud-url an expired screen gives 401 instead of going back to the link"
            ),
            (None, _) => {}
        }
        let come = match &args.gateway_rete {
            Some(r) => hmi_web::gateway::progetti::ComeRaggiungere::Rete(r.clone()),
            None => hmi_web::gateway::progetti::ComeRaggiungere::PortaPubblicata,
        };
        let r = hmi_web::gateway::progetti::Regia::nuova(
            podman,
            args.gateway_immagine.clone(),
            args.projects_root.clone(),
            come,
            segreto,
            // Its own file, not derived from the gateway's secret (D10).
            hmi_web::gateway::persistent_container_key(&config_dir)?,
        )
        .con_fermo_dopo(std::time::Duration::from_secs(
            args.gateway_fermo_minuti * 60,
        ))
        .con_massimo_container(args.gateway_max_container)
        .con_registrazione(args.gateway_registrazione)
        .con_testi_legali(args.gateway_testi_legali)
        .con_quota_spazio(args.gateway_quota_spazio)
        .with_approval_notice(args.gateway_approval_email.clone(), args.cloud_url.clone())
        .con_schermo_host(schermo_host.clone())
        .with_price_list(hmi_web::ai::price_list::path(&config_dir));
        if !args.gateway_quota_spazio {
            warn!("gateway: the space quota is off (--gateway-quota-spazio off): sizes are measured, no write is refused");
        }
        let r = Arc::new(r);
        match r.riadotta().await {
            Ok(0) => info!("gateway acceso, nessun progetto da riprendere"),
            Ok(n) => info!("gateway acceso, {n} progetti ripresi da prima del riavvio"),
            Err(e) => warn!("gateway: non sono riuscito a rileggere i container esistenti: {e}"),
        }
        // Il giro di pulizia: un minuto e' abbastanza fitto perche' il tetto
        // si liberi in fretta e abbastanza largo da non pesare.
        let pulitore = r.clone();
        tokio::spawn(async move {
            let mut t = tokio::time::interval(std::time::Duration::from_secs(60));
            loop {
                t.tick().await;
                for chiuso in pulitore.spegni_i_fermi().await {
                    info!("gateway: {chiuso} spento, nessuno collegato");
                }
            }
        });
        Some(r)
    } else {
        None
    };

    // Chi puo' entrare nel tunnel, letto una volta all'avvio. Senza il file
    // non entra nessuno, ed e' il verso giusto: un gateway che accetta tunnel
    // da chiunque e' peggio di uno che non ne accetta nessuno.
    let pannelli_ammessi = args.gateway.then(|| {
        let f = config_dir.join("pannelli.yaml");
        let a = hmi_web::tunnel::gateway::Ammessi::da_file(&f);
        if a.0.is_empty() {
            info!(file = %f.display(), "nessun pannello dichiarato: il tunnel non accettera' nessuno");
        } else {
            info!(file = %f.display(), quanti = a.0.len(), "pannelli ammessi al tunnel");
        }
        Arc::new(a)
    });

    let (runtime_app, admin_app, app_state) = hmi_web::router::build(
        tag_db,
        bus,
        alarm_db,
        historian,
        registry,
        py_engine,
        auth,
        supervisor.clone(),
        script_supervisor,
        functions,
        derived_tags.clone(),
        generator_tags.clone(),
        active_dir,
        Arc::new(args.projects_root.clone()),
        Arc::new(args.templates_root.clone()),
        Arc::new(args.catalog_root.clone()),
        log_bus,
        Arc::new(logs_dir),
        started_at,
        ip_allowlist,
        config_dir,
        cert_path,
        args.www.clone(),
        args.no_admin,
        // IDE-only: nessun viewer, cioè `start_editor.sh`. È la stessa
        // condizione che decide il listener a riga 844, e da lì in poi vive in
        // `AppState.ide_only`.
        ide_only,
        audit,
        known_projects,
        instance_id,
        identita,
        args.senza_autenticazione,
        token_primo_accesso,
        segreto_gateway,
        regia,
        pannelli_ammessi,
    );

    // Servizi del progetto auto-aperto al boot: canale Telegram, script globali,
    // supervisore delle notifiche. Vanno qui perché vivono in AppState, che
    // esiste solo da build() in poi.
    //
    // Senza questo, dopo ogni riavvio del dispositivo gli allarmi non mandavano
    // né email né Telegram e gli script globali non partivano, finché qualcuno
    // non riapriva il progetto dall'IDE — e riaprirlo non è qualcosa che si
    // faccia su un pannello in servizio. Verificato sul dispositivo: al boot
    // nessuna riga "notification supervisor started", dopo un POST
    // /api/projects/<n>/open la riga compare e l'allarme manda il messaggio.
    // Su un'istanza IDE le sorgenti partono in sola lettura: l'IDE modifica il
    // progetto, non governa l'impianto. Si dichiara qui, dove si sa se è un IDE,
    // e vale per tutte le aperture successive — compresa quella di un progetto
    // creato adesso da un template, che porta con sé le sorgenti della casa in
    // cui il template è nato.
    app_state.supervisor.imposta_sola_lettura(ide_only);
    // Il giro quotidiano sugli account registrati e sul registro delle attività
    // (30-10-2026): solo sul gateway, dove ci sono utenti che si registrano da sé
    // e dove l'informativa promette i 12 mesi.
    if args.gateway {
        hmi_web::ciclo_account::avvia(app_state.clone());
    }

    // The project trash (13-11-2026): deleted for good after 30 days, wherever
    // there is a project list — the gateway and an IDE. Not on a panel (no
    // list) nor in a project container behind the gateway (the gateway does it).
    if args.gateway || (ide_only && !args.no_admin && !args.auth_delegata) {
        hmi_web::trash::start(app_state.clone());
    }

    // The AI price list (17-11-2026): refreshed daily from models.dev by the
    // gateway, which pushes it into the containers, and by an instance without
    // a gateway that has the IDE (a panel's admin port, a local IDE). Never in
    // a project container (`--auth-delegata`): it gets the gateway's file.
    if args.gateway || (!args.auth_delegata && !args.no_admin) {
        hmi_web::ai::price_list::start(app_state.clone());
    }

    // Il codice di abbinamento (11-10-2026): un pannello senza nessun utente
    // non lascia entrare nessuno, e questa riga è il primo posto in cui chi lo
    // ha appena installato lo trova (`journalctl`, `podman logs`, l'installer).
    let access = hmi_web::router::fonte_auth_corrente(&app_state).await;
    // The cloud message only when the tunnel really starts: a paired panel
    // installed again `--senza-cloud` keeps its pairing file but calls
    // nobody, and there the code is the only way in (review of 25-11-2026).
    let tunnel_configured = args.tunnel.as_deref().is_some_and(|u| !u.trim().is_empty());
    if access == hmi_web::router::FonteAutenticazione::InAttesa {
        if tunnel_configured && app_state.abbinamento.tunnel().is_some() {
            // Paired from the cloud, no project with users yet (rc.30: the
            // PLX800 said only «no-auth mode (all routes open)», which was false).
            // This comes first: the pairing file always keeps a code (one use,
            // then a new one), and after «delete only the project» the log said
            // «waiting for pairing» with that code on a paired panel (collaudo
            // of 2.27.0-dev.3, 25-11-2026). The status page does not show it
            // either, and since 04-12-2026 it does not open a local pairing
            // (`abbinamento::rivendica`, plan docs/archive/2026-12-04-deploy-utenti-e-connessione.md).
            warn!(
                "paired to the cloud and without users: closed on the local network, \
                 open to the cloud gateway until a project brings its users"
            );
        } else if let Some(c) = app_state.abbinamento.codice() {
            warn!(
                codice = %c,
                "pannello in attesa di abbinamento: nessun utente, non entra nessuno. \
                 Codice di abbinamento: {c} — inseriscilo nell'IDE («Connetti») o nella pagina \
                 di questo pannello per creare l'amministratore"
            );
        }
    } else {
        // The state that decides who gets in, said once at start (rc.30).
        info!(source = ?access, "access: who gets in is decided by this source");
    }

    if let Some((notifications, global_scripts, languages)) = boot_services {
        hmi_web::projects::start_project_services(
            &app_state,
            notifications,
            global_scripts,
            languages,
        )
        .await;
    }

    // Q25: quale motore vuole a schermo il progetto già aperto.
    //
    // Serve anche al boot, e non solo quando il progetto cambia: su un
    // dispositivo in servizio il progetto è già aperto da prima del riavvio, e
    // `signal_project_changed` — che è l'altro punto in cui si pubblica — non
    // passa mai. Senza questa riga il file resterebbe fermo al valore scritto
    // l'ultima volta che qualcuno ha toccato il progetto, e dopo un riavvio lo
    // schermo seguirebbe una decisione vecchia.
    // La finestra dell'aggiornamento del runtime (piano 2026-09-27, Fase 2):
    // solo su un dispositivo. Un'istanza IDE non si aggiorna da sé, e il task
    // non avrebbe niente da far scattare.
    if !ide_only {
        tokio::spawn(hmi_web::aggiornamento_finestra::esegui(
            app_state.config_dir.as_ref().clone(),
        ));
        // Fase 3: se questo avvio viene da un aggiornamento, com'è andato.
        tokio::spawn(hmi_web::aggiornamento_esito::all_avvio(app_state.clone()));
        // Il quadlet che viaggia (02-10-2026): com'è andato un aggiornamento dei
        // quadlet chiesto prima di questo riavvio.
        tokio::spawn(hmi_web::quadlet::all_avvio(
            app_state.config_dir.as_ref().clone(),
        ));
        // Dopo un aggiornamento (03-10-2026): confermare, rimandare, tornare
        // indietro. Le cartelle dei dati servono all'istantanea presa prima di
        // ogni aggiornamento.
        hmi_web::istantanea_dati::imposta_radici(
            app_state.config_dir.as_ref().clone(),
            app_state.projects_root.as_ref().clone(),
        );
        tokio::spawn(hmi_web::conferma_aggiornamento::all_avvio(
            app_state.config_dir.as_ref().clone(),
        ));
        // E la versione nuova, una volta per versione, sui canali scelti.
        tokio::spawn(hmi_web::aggiornamento_esito::versione_nuova_all_avvio(
            app_state.clone(),
        ));
        // OpenPLC installed before 18-11-2026 may still have no Editor user:
        // the first one to connect would create it (CRA D20). It waits for
        // OpenPLC to come up with the panel.
        let config = app_state.config_dir.as_ref().clone();
        tokio::spawn(async move {
            hmi_web::openplc::ensure_editor_user(&config).await;
        });
        // The ports of SWS in firewalld, once (PixsysOS 2.2.0, 26-11-2026):
        // a panel that updates from the registry never runs the installer.
        if app_state.is_device() {
            tokio::spawn(hmi_web::firewall::at_startup(app_state.clone()));
        }
    }

    if let Ok(dir) = hmi_web::router::active_dir(&app_state).await {
        if !ide_only {
            hmi_web::display_target::publish(
                &app_state.config_dir,
                &dir,
                hmi_web::display_target::Motivo::Avvio,
            )
            .await;
        }
        // T-72 F5: e l'immagine di boot abilitata, per lo stesso motivo — ma
        // come «avvio»: un ripristino di fabbrica resta fino al prossimo deploy.
        hmi_web::boot_image::publish(
            &app_state.config_dir,
            &dir,
            hmi_web::boot_image::Occasione::Avvio,
        )
        .await;
        hmi_web::control_panel::enforce_project(&app_state.config_dir, &dir).await;
        // The page backgrounds at the panel's size, in the background: the
        // first visit of a page then finds its variant ready.
        if !ide_only {
            let config = app_state.config_dir.as_ref().clone();
            tokio::task::spawn_blocking(move || hmi_web::sized_image::prepare(&dir, &config));
        }
    }

    if let Some(input) = args.power_fail_input.clone() {
        info!("power-fail input watched: {}", input.display());
        let tokio = tokio::runtime::Handle::current();
        hmi_web::power_fail::watch(input, move || {
            warn!("mains power lost: rebooting");
            tokio.spawn(async {
                if let Err(e) = hmi_web::control_panel::dbus::reboot(false).await {
                    error!("reboot on power loss failed: {e}");
                }
            });
        });
    }

    // `--mcp`: da qui in poi non si apre nessuna porta. Il bivio sta **dopo**
    // tutto l'avvio — progetto aperto, servizi su — perché gli strumenti di
    // lettura vogliono esattamente quello stato: `valida` carica dal disco,
    // `controlla_python` vuole un motore vivo, `elenca_tag` vuole il TagDb.
    if args.mcp {
        return hmi_web::mcp::servi_stdio(app_state).await;
    }

    // Runtime listener (synoptic, optional-auth): only started when --viewer-port is given.
    // Omitting --viewer-port starts in IDE-only mode (start_editor.sh on developer's PC).
    let runtime_listener: Option<TcpListener> = if let Some(vport) = args.viewer_port {
        let bind = if args.kiosk {
            format!("127.0.0.1:{vport}")
        } else {
            format!("0.0.0.0:{vport}")
        };
        let addr: SocketAddr = bind.parse()?;
        let l = TcpListener::bind(addr).await?;
        info!(addr = %addr, kiosk = args.kiosk, tls = acceptor.is_some(), "runtime listener ready");
        // Lo schermo remoto (29-10-2026): la porta di gestione gira qui chi
        // arriva dal tunnel con la firma del gateway.
        hmi_web::schermo::imposta_pagina_operatore(vport, acceptor.is_some());
        Some(l)
    } else {
        info!("--viewer-port not set — IDE-only mode (admin port only)");
        None
    };

    // Admin listener: 0.0.0.0. In operator-only mode (`--no-admin`) la porta
    // resta ma serve un router **ristretto** — solo la gestione remota che l'IDE
    // chiama sul dispositivo, nessuna interfaccia. Vedi `deploy_only_app` in
    // `hmi-web/src/router.rs` e OPEN_QUESTIONS Q8.
    //
    // Prima non veniva legata affatto, e quella scelta si portava via il
    // **Deploy**: `remote_deploy` va proprio su questa porta, perché il ciclo
    // di vita del progetto vive solo qui. Un dispositivo in operator-only non si
    // poteva più aggiornare dall'editor, e non c'era niente che lo dicesse —
    // l'errore arrivava come una connessione rifiutata.
    if args.no_admin && args.viewer_port.is_none() {
        anyhow::bail!(
            "--no-admin richiede --viewer-port (altrimenti nessuna porta verrebbe servita)"
        );
    }
    let admin_listener: Option<TcpListener> = {
        let admin_addr: SocketAddr = format!("0.0.0.0:{}", args.admin_port).parse()?;
        let l = TcpListener::bind(admin_addr).await?;
        if args.no_admin {
            warn!(addr = %admin_addr, tls = acceptor.is_some(),
                  "--no-admin: nessun IDE su questa porta — solo gestione remota \
                   (deploy, backup, utenti, datastore), tutto autenticato");
        } else {
            info!(addr = %admin_addr, tls = acceptor.is_some(), "admin listener ready");
        }
        Some(l)
    };

    // ── Il tunnel verso il gateway, se questo e' un pannello ────────────────
    //
    // Dopo che la porta di gestione e' in ascolto, perche' e' li' che il
    // tunnel gira quello che riceve: aprirlo prima vorrebbe dire la prima
    // richiesta su una porta che non risponde ancora.
    //
    // Tre cose devono esserci insieme: l'indirizzo, il nome e il token.
    // Mancandone una il processo **non parte**, invece di partire senza
    // tunnel: un pannello che crede di essere raggiungibile e non lo e' si
    // scopre il giorno che serve, e quel giorno di solito si e' lontani.
    // Dall'11-10-2026 c'è una quarta forma, la normale per un pannello nuovo:
    // **solo l'indirizzo** (che sta nell'immagine, decisione 13). Nome e token
    // li dà il gateway quando qualcuno abbina il pannello col codice; fino ad
    // allora il pannello si presenta in attesa. Un indirizzo vuoto spegne il
    // tunnel: è il modo di dire «questo pannello non chiama fuori».
    let tunnel_url = args
        .tunnel
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string);
    let tunnel_nome = args
        .tunnel_nome
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string);
    let tunnel_token = args
        .tunnel_token
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string);
    match (&tunnel_url, &tunnel_nome, &tunnel_token) {
        (None, None, None) => {}
        (Some(url), None, None) => {
            // Solo su un pannello: un IDE, il gateway e i container dietro il
            // gateway non hanno un codice di abbinamento, e non chiamano.
            if app_state.abbinamento.codice().is_some() {
                let nome_proposto = std::fs::read_to_string("/etc/hostname")
                    .map(|h| h.trim().to_string())
                    .ok()
                    .filter(|h| !h.is_empty())
                    .unwrap_or_else(|| "pannello".to_string());
                match app_state.abbinamento.tunnel() {
                    Some((nome, _)) => {
                        info!(%url, pannello = %nome, "tunnel: chiamo il gateway (abbinato)")
                    }
                    None => info!(
                        %url,
                        codice = ?app_state.abbinamento.codice(),
                        "tunnel: chiamo il gateway in attesa di abbinamento — il codice si inserisce nell'IDE nel cloud («Abbina un pannello»)"
                    ),
                }
                if let Some(cloud) = args.cloud_url.as_deref() {
                    app_state.abbinamento.set_cloud_url(cloud);
                }
                hmi_web::tunnel::pannello::tieni_aperto_abbinabile(
                    url.clone(),
                    app_state.abbinamento.clone(),
                    nome_proposto,
                    args.admin_port,
                    acceptor.is_some(),
                );
            }
        }
        (Some(url), Some(nome), Some(token)) if token.len() >= 16 => {
            if args.no_admin || !ide_only {
                info!(%url, pannello = %nome, "tunnel: chiamo il gateway");
            }
            hmi_web::tunnel::pannello::tieni_aperto(
                url.clone(),
                nome.clone(),
                token.clone(),
                args.admin_port,
                acceptor.is_some(),
            );
        }
        (Some(_), Some(_), Some(_)) => {
            error!("--tunnel-token e' piu corto di 16 caratteri: non e' un segreto");
            anyhow::bail!("token del tunnel troppo corto");
        }
        _ => {
            error!(
                "il tunnel vuole tutti e tre: --tunnel, --tunnel-nome e --tunnel-token                  (o HMI_TUNNEL_TOKEN). Con uno solo non si collega niente."
            );
            anyhow::bail!("configurazione del tunnel incompleta");
        }
    }

    // HTTP companion listener: plain HTTP, no TLS. Serves a cert-acceptance helper
    // page so users can approve the self-signed cert without knowing the /health URL.
    // Only useful (and only started) when TLS is active — in plain HTTP mode the main
    // ports are already plain HTTP so no companion is needed.
    let http_listener: Option<TcpListener> =
        if let (Some(hp), true) = (args.http_port, acceptor.is_some()) {
            let addr: SocketAddr = format!("0.0.0.0:{hp}").parse()?;
            let l = TcpListener::bind(addr).await?;
            info!(addr = %addr, "HTTP cert-acceptance listener ready");
            Some(l)
        } else {
            None
        };

    // Build the HTTP app: cert-acceptance page at "/" and cert download at "/cert".
    let http_app: Option<axum::Router> = http_listener.as_ref().map(|_| {
        let page = CERT_PAGE_TEMPLATE
            .replace("__ADMIN_PORT__", &args.admin_port.to_string())
            .replace(
                "__VIEWER_PORT__",
                &args.viewer_port.map(|p| p.to_string()).unwrap_or_default(),
            );
        let cert_file = http_cert_path.clone();
        axum::Router::new()
            .route(
                "/",
                axum::routing::get(move || {
                    let body = page.clone();
                    async move {
                        axum::response::Response::builder()
                            .header(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")
                            .header(axum::http::header::CACHE_CONTROL, "no-store")
                            .body(axum::body::Body::from(body))
                            .unwrap()
                    }
                }),
            )
            .route(
                "/cert",
                axum::routing::get(move || {
                    let path = cert_file.clone();
                    async move {
                        match path {
                            Some(p) => match tokio::fs::read(&p).await {
                                Ok(bytes) => axum::response::Response::builder()
                                    .header(
                                        axum::http::header::CONTENT_TYPE,
                                        "application/x-x509-ca-cert",
                                    )
                                    .header(
                                        "Content-Disposition",
                                        "attachment; filename=\"sws.crt\"",
                                    )
                                    .header(axum::http::header::CACHE_CONTROL, "no-store")
                                    .body(axum::body::Body::from(bytes))
                                    .unwrap(),
                                Err(e) => axum::response::Response::builder()
                                    .status(500)
                                    .body(axum::body::Body::from(format!("cert not found: {e}")))
                                    .unwrap(),
                            },
                            None => axum::response::Response::builder()
                                .status(404)
                                .body(axum::body::Body::from("no TLS certificate"))
                                .unwrap(),
                        }
                    }
                }),
            )
    });

    // Announce this runtime on the local network via mDNS (viewer port only).
    // Skipped in IDE-only mode (no viewer port = no service to discover).
    let _mdns_svc = args
        .viewer_port
        .map(|vp| announce_mdns(vp, args.admin_port, acceptor.is_some()));

    // Kiosk-mode browser spawn: once /health answers OK, run the operator-
    // provided shell command (typically a kiosk browser). Fire-and-forget —
    // the runtime never restarts or kills the child, and the child's death
    // doesn't stop the runtime. PoC-grade: no retries beyond the initial
    // health-check poll, no log capture (stdio inherits).
    if let (Some(cmd), Some(vport)) = (args.kiosk_browser.clone(), args.viewer_port) {
        tokio::spawn(async move {
            // Tolerate self-signed cert (rcgen-generated on first run).
            let client = reqwest::Client::builder()
                .danger_accept_invalid_certs(true)
                .timeout(std::time::Duration::from_millis(500))
                .build()
                .unwrap_or_default();
            let health_url = format!("https://localhost:{vport}/health");
            let mut ready = false;
            for _ in 0..50 {
                if let Ok(r) = client.get(&health_url).send().await {
                    if r.status().is_success() {
                        ready = true;
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            if !ready {
                warn!(kiosk = %cmd, "kiosk: /health didn't answer in 5s — skipping browser spawn");
                return;
            }
            info!(kiosk = %cmd, "kiosk: spawning browser");
            match tokio::process::Command::new("sh")
                .arg("-c")
                .arg(&cmd)
                .stdin(std::process::Stdio::null())
                .spawn()
            {
                Ok(_child) => { /* fire-and-forget, child inherits stdout/stderr */ }
                Err(e) => warn!(kiosk = %cmd, "kiosk: spawn failed: {e}"),
            }
        });
    }

    if let (true, Some(vport)) = (args.kiosk_wayland, args.viewer_port) {
        tokio::spawn(async move {
            let client = reqwest::Client::builder()
                .danger_accept_invalid_certs(true)
                .timeout(std::time::Duration::from_millis(500))
                .build()
                .unwrap_or_default();
            let health_url = format!("https://localhost:{vport}/health");
            let mut ready = false;
            for _ in 0..50 {
                if let Ok(r) = client.get(&health_url).send().await {
                    if r.status().is_success() {
                        ready = true;
                        break;
                    }
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            if !ready {
                warn!("kiosk-wayland: /health didn't answer in 5s — skipping the kiosk");
                return;
            }
            // Look for the kiosk binary next to the current executable, fall back to PATH.
            let kiosk = hmi_core::prodotto::part_name("kiosk");
            let binary = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join(&kiosk)))
                .unwrap_or_else(|| kiosk.clone().into());
            info!(binary = %binary.display(), "kiosk-wayland: spawning the kiosk");
            match tokio::process::Command::new(&binary)
                .arg(format!("https://localhost:{vport}"))
                .arg("--allow-insecure-tls")
                .stdin(std::process::Stdio::null())
                .spawn()
            {
                Ok(_child) => { /* fire-and-forget */ }
                Err(e) => warn!(binary = %binary.display(), "kiosk-wayland: spawn failed: {e}"),
            }
        });
    }

    loop {
        // Accept on all listeners in parallel.
        // kind=0 → viewer (HTTPS), kind=1 → admin (HTTPS), kind=2 → HTTP companion.
        // Listeners that are not configured use std::future::pending() so their
        // branch never fires without blocking the others.
        let (stream, peer, kind) = tokio::select! {
            res = async {
                match runtime_listener.as_ref() {
                    Some(l) => l.accept().await.map(|(s, p)| (s, p, 0u8)),
                    None    => std::future::pending::<std::io::Result<_>>().await,
                }
            } => match res {
                Ok(x) => x,
                Err(e) => { warn!("runtime accept error: {e}"); continue; }
            },
            res = async {
                match admin_listener.as_ref() {
                    Some(l) => l.accept().await.map(|(s, p)| (s, p, 1u8)),
                    None    => std::future::pending::<std::io::Result<_>>().await,
                }
            } => match res {
                Ok(x) => x,
                Err(e) => { warn!("admin accept error: {e}"); continue; }
            },
            res = async {
                match http_listener.as_ref() {
                    Some(l) => l.accept().await.map(|(s, p)| (s, p, 2u8)),
                    None    => std::future::pending::<std::io::Result<_>>().await,
                }
            } => match res {
                Ok(x) => x,
                Err(e) => { warn!("http accept error: {e}"); continue; }
            },
            // SIGINT (Ctrl-C, interactive) *and* SIGTERM (podman stop,
            // systemctl stop, container OOM handling). Handling only SIGINT
            // meant every supervised stop waited out the grace period and
            // ended in SIGKILL — 10 s per `podman stop` and, worse, a hard
            // kill in the middle of a project.yaml / SQLite write.
            _ = shutdown_signal() => {
                info!("shutdown signal received");
                // The sources that hold their outputs at their own stop put
                // them in the safe state now (`on_stop: hold`, 13-12-2026).
                hmi_core::shutdown::begin();
                break;
            }
        };

        // HTTP companion: serve plain (no TLS), then continue to next accept.
        if kind == 2 {
            if let Some(ref app) = http_app {
                let app = app.clone();
                tokio::spawn(async move {
                    let io = TokioIo::new(stream);
                    let svc = hyper::service::service_fn(move |req| app.clone().call(req));
                    if let Err(e) = ConnBuilder::new(TokioExecutor::new())
                        .serve_connection(io, svc)
                        .await
                    {
                        debug!(%peer, "http connection closed: {e}");
                    }
                });
            }
            continue;
        }

        // Pick the right Axum app, then serve — with TLS if a cert is configured,
        // otherwise as plain HTTP (localhost is a "secure context" in modern browsers).
        let svc = if kind == 0 {
            runtime_app.clone()
        } else {
            admin_app.clone()
        };

        match acceptor.clone() {
            Some(tls_acceptor) => {
                tokio::spawn(async move {
                    let tls_stream = match tls_acceptor.accept(stream).await {
                        Ok(s) => s,
                        Err(e) => {
                            warn!(%peer, "TLS handshake failed: {e}");
                            return;
                        }
                    };
                    let io = TokioIo::new(tls_stream);
                    let hyper_svc = hyper::service::service_fn(
                        move |mut req: axum::extract::Request<Incoming>| {
                            req.extensions_mut().insert(peer);
                            svc.clone().call(req)
                        },
                    );
                    if let Err(e) = ConnBuilder::new(TokioExecutor::new())
                        .serve_connection_with_upgrades(io, hyper_svc)
                        .await
                    {
                        // A client closing a keep-alive mid-request (the
                        // panel's own browser, during an update ~110 times)
                        // is not a fault: debug. WARN only for the others
                        // (collaudo of 2.26.0-rc.23, 21-11-2026).
                        if is_normal_close(e.as_ref()) {
                            tracing::debug!(%peer, "connection closed by the client: {e}");
                        } else {
                            warn!(%peer, "connection error: {e}");
                        }
                    }
                });
            }
            None => {
                tokio::spawn(async move {
                    let io = TokioIo::new(stream);
                    let hyper_svc = hyper::service::service_fn(
                        move |mut req: axum::extract::Request<Incoming>| {
                            req.extensions_mut().insert(peer);
                            svc.clone().call(req)
                        },
                    );
                    if let Err(e) = ConnBuilder::new(TokioExecutor::new())
                        .serve_connection_with_upgrades(io, hyper_svc)
                        .await
                    {
                        debug!(%peer, "plain HTTP connection closed: {e}");
                    }
                });
            }
        }
    }

    // Uscita ORDINATA: chiude le sorgenti (MQTT manda DISCONNECT invece di far
    // cadere il socket — così il broker non registra un «socket error» e non
    // pubblica il Last Will come se fossimo morti; Modbus/S7/OPC UA chiudono la
    // sessione). `stop_all` esisteva da tempo e nessuno la chiamava: il processo
    // usciva lasciando ai peer il compito di accorgersene.
    // Prima delle sorgenti, il cloud: un pannello che si spegne in ordine lo
    // dice, e la console lo mostra spento invece che perso (ramo 7 dei residui).
    // The exit within 8 s (plan docs/archive/2026-11-28-sigkill-allo-stop.md,
    // maintainer 28-11-2026): the panels are switched off by cutting the
    // power, the UPS gives about 15 s, and the system has to close after SWS.
    // Before, the exit stopped after the sources, past podman's 10 s, and ended
    // in SIGKILL. Every step writes its time (`ms` since the signal); a step
    // that does not finish in its limit writes a WARN with its name and is cut.
    let uscita = std::time::Instant::now();
    let ms = |t: std::time::Instant| t.elapsed().as_millis() as u64;
    async fn passo<T>(
        nome: &str,
        limite: std::time::Duration,
        uscita: std::time::Instant,
        lavoro: impl std::future::Future<Output = T>,
    ) -> Option<T> {
        match tokio::time::timeout(limite, lavoro).await {
            Ok(v) => Some(v),
            Err(_) => {
                warn!(
                    step = nome,
                    ms = uscita.elapsed().as_millis() as u64,
                    "exit: step cut, it did not finish in {} ms",
                    limite.as_millis()
                );
                None
            }
        }
    }
    let millis = std::time::Duration::from_millis;
    if passo(
        "announce",
        millis(500),
        uscita,
        hmi_web::tunnel::pannello::annuncia_spegnimento(),
    )
    .await
    .is_some()
    {
        info!(ms = ms(uscita), "exit: shutdown announced");
    }
    if passo("sources", millis(2_500), uscita, supervisor.stop_all())
        .await
        .is_some()
    {
        info!(ms = ms(uscita), "exit: sources stopped");
    }
    // The last values of the persistent tags (05-12-2026): one small JSON
    // file, after the sources stopped writing.
    if passo("energy", millis(1_000), uscita, hmi_web::energy::stop())
        .await
        .is_some()
    {
        info!(ms = ms(uscita), "exit: energy minute written");
    }
    if passo(
        "persistent",
        millis(1_000),
        uscita,
        hmi_web::persistent_values::stop(),
    )
    .await
    .is_some()
    {
        info!(ms = ms(uscita), "exit: persistent values written");
    }
    // Lo storico tiene i campioni in coda e li scrive ogni dieci secondi
    // (27-10-2026): qui la coda si svuota per forza, altrimenti l'ultimo
    // pezzo di storico muore col processo. È il patto su cui quei dieci
    // secondi stanno in piedi — le macchine hanno un UPS che avvia lo
    // spegnimento ordinato, e questo è lo spegnimento ordinato. Al più 5 s:
    // SQLite in WAL resta coerente anche se la scrittura si interrompe.
    let storico = passo("history", millis(5_000), uscita, async {
        let registro = registry_uscita.read().await;
        match registro.as_ref() {
            Some(reg) => reg.svuota().await,
            None => 0,
        }
    })
    .await;
    if let Some(quanti) = storico {
        info!(
            ms = ms(uscita),
            campioni = quanti,
            "exit: history queue written"
        );
    }
    info!(ms = ms(uscita), "sorgenti chiuse, esco");
    // Out now, not through the drop of the tokio runtime: that waits for every
    // blocking thread, and a write cut above is still waiting for the SQLite
    // connection.
    std::process::exit(0)
}

/// Resolves when the process is asked to stop: SIGINT (Ctrl-C) or SIGTERM.
///
/// SIGTERM is the one supervisors actually send — `podman stop`, `systemctl
/// stop`. Listening only for SIGINT made every managed stop hit the grace
/// period and get SIGKILLed, which can truncate an in-flight write.
///
/// On non-Unix targets only SIGINT is available; the SIGTERM arm is compiled
/// out rather than emulated.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        // If the handler cannot be installed we still want Ctrl-C to work,
        // so fall back to a future that never completes instead of panicking.
        let mut sigterm = match signal(SignalKind::terminate()) {
            Ok(s) => s,
            Err(e) => {
                warn!("cannot install SIGTERM handler: {e} — only SIGINT will stop the runtime");
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv()          => {}
        }
    }

    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Single-project fallback for auto-open: if exactly one directory under
/// `projects_root` contains a `project.yaml`, return its path. Returns `None`
/// when there are zero or more than one (the WelcomeScreen then takes over).
fn single_project_dir(projects_root: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut found: Option<std::path::PathBuf> = None;
    let entries = std::fs::read_dir(projects_root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        // Skip dot-dirs (logs, .history, markers) and anything without project.yaml.
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.'))
        {
            continue;
        }
        if !path.join("project.yaml").is_file() {
            continue;
        }
        if found.is_some() {
            // More than one project — not a single-project layout.
            return None;
        }
        found = Some(path);
    }
    found
}

// `container_engine_from_markers` e `detect_container_engine` stanno in
// `hmi_web::system` dal 2026-09-09: le legge anche `/api/system`, e due copie
// avrebbero divergito. I test sono andati con loro.
use hmi_web::system::detect_container_engine;

/// Announce this runtime as `_sws._tcp.local.` via mDNS.
/// The ServiceDaemon must stay alive for the announcement to remain visible;
/// drop it to unregister. Returns `None` if the daemon or registration fails
/// (non-fatal — mDNS is optional).
fn announce_mdns(viewer_port: u16, admin_port: u16, tls: bool) -> Option<mdns_sd::ServiceDaemon> {
    use mdns_sd::{ServiceDaemon, ServiceInfo};

    let daemon = ServiceDaemon::new()
        .map_err(|e| warn!("mDNS: daemon create failed: {e}"))
        .ok()?;

    // Lo stesso nome che `/api/system` riporta in `hostname`.
    let hostname = hmi_web::system::hostname_locale();

    let host_fqdn = format!("{}.local.", hostname);
    let admin_port_str = admin_port.to_string();
    // Lo schema va annunciato, non indovinato: il runtime parte in HTTP finché
    // non esiste un certificato, e un client che assume https costruisce URL
    // che non rispondono. Chi ascolta usa "https" come default per restare
    // compatibile con runtime più vecchi che non pubblicano questa proprietà.
    let scheme = if tls { "https" } else { "http" };
    // `container` c'è solo dentro un container, col nome del motore. Un runtime
    // nativo non annuncia la proprietà affatto: chi ascolta non deve poter
    // confondere "nativo" con "non lo so" (un runtime più vecchio di questo
    // campo non lo pubblica comunque).
    let container = detect_container_engine();
    let mut properties = vec![
        ("admin_port", admin_port_str.as_str()),
        ("scheme", scheme),
        ("version", hmi_core::project::runtime_version()),
    ];
    if let Some(engine) = container.as_deref() {
        properties.push(("container", engine));
    }

    // Quali indirizzi annunciare — due errori opposti già commessi, entrambi
    // misurati su hardware vero.
    //
    // Prima si usava `enable_addr_auto()`: pubblica un indirizzo per OGNI
    // interfaccia, comprese le veth residue di container (IPv6 link-local con
    // `%scope`), e Connetti finiva a tentare `https://fe80::...%veth58fbd0f`.
    // T-49 corresse passando al solo indirizzo della rotta predefinita
    // (`detect_lan_ip`), e questo ha rotto il caso opposto: un WP630 con due
    // schede — 10.0.1.120 verso l'impianto, 10.0.60.177 verso il campo e
    // con la metrica più bassa — annunciava solo la seconda, e l'IDE
    // sull'impianto non trovava nulla pur avendo il pannello a due metri
    // (misurato il 2026-08-24). Due reti su un pannello industriale sono la
    // norma, non l'eccezione.
    //
    // Ora si annunciano TUTTE le reti vere e nessuna impalcatura di container:
    // mDNS è fatto per più indirizzi per servizio, ed è chi ascolta a scegliere
    // quello che sa raggiungere (`discover::pick_address`). `detect_lan_ip()`
    // resta come ripiego se l'enumerazione non riesce.
    let nets = hmi_web::netif::local_nets();
    let announced: Vec<String> = if nets.is_empty() {
        detect_lan_ip()
            .map(|ip| ip.to_string())
            .into_iter()
            .collect()
    } else {
        nets.iter().map(|n| n.addr.to_string()).collect()
    };
    let ip_arg = announced.join(",");

    let service_info = match ServiceInfo::new(
        "_sws._tcp.local.",
        &hostname,
        &host_fqdn,
        ip_arg.as_str(),
        viewer_port,
        &properties[..],
    ) {
        // Nessun indirizzo trovato in nessun modo: meglio l'annuncio
        // approssimativo di `enable_addr_auto()` che nessun annuncio.
        Ok(info) => {
            if ip_arg.is_empty() {
                info.enable_addr_auto()
            } else {
                info
            }
        }
        Err(e) => {
            warn!("mDNS: ServiceInfo build failed: {e}");
            return None;
        }
    };

    match daemon.register(service_info) {
        Ok(_) => {
            info!(
                instance = %hostname,
                viewer_port,
                admin_port,
                container = container.as_deref().unwrap_or("no"),
                // Gli indirizzi annunciati vanno nel log: quando un IDE non
                // trova un runtime, la prima domanda è "su quali reti si sta
                // dichiarando", e senza questa riga si finisce a sniffare il
                // multicast per scoprirlo (fatto il 2026-08-24).
                addresses = %if ip_arg.is_empty() { "auto".to_string() } else { ip_arg.clone() },
                "mDNS service announced (_sws._tcp.local.)"
            );
            Some(daemon)
        }
        Err(e) => {
            warn!("mDNS: register failed: {e}");
            None
        }
    }
}

/// Un indirizzo con cui questa macchina sarebbe raggiungibile **da Internet**?
///
/// Serve alla guardia di `--senza-autenticazione`. La regola che avevo in mente
/// all'inizio — «solo su loopback» — non reggeva alla realta: l'IDE di sviluppo
/// si apre dal PC del maintainer attraverso la LAN (`10.0.0.201:8460`), e una
/// guardia su loopback avrebbe reso il flag inutilizzabile proprio nel caso per
/// cui esiste. Il discriminante giusto non e «non loopback», e «raggiungibile
/// dal mondo»: una LAN privata va bene, un VPS con indirizzo pubblico no.
///
/// Nel dubbio si rifiuta: un IPv6 che non sia loopback viene trattato come
/// pubblico, perche distinguere gli indirizzi locali unici richiede API non
/// ancora stabili e sbagliare in quella direzione aprirebbe un IDE.
fn raggiungibile_da_internet(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            !(v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_unspecified())
        }
        std::net::IpAddr::V6(v6) => !v6.is_loopback(),
    }
}

/// Detect the primary outbound LAN IP via a connected UDP socket (no packets sent).
fn detect_lan_ip() -> Option<std::net::IpAddr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    sock.local_addr().ok().map(|a| a.ip())
}

/// Una `tls.key` scritta prima del 2f (o copiata a mano) è 0644: la si stringe
/// a 0600 all'avvio, una volta sola — dopo, i bit sono già quelli e non si
/// tocca nulla. Un `chmod` che fallisce (chiave di proprietà di un altro
/// utente, filesystem senza permessi Unix) non deve impedire l'avvio del
/// runtime: il servizio TLS parte lo stesso, con un avviso.
fn stringi_permessi_chiave(key_path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::metadata(key_path) else {
        return;
    };
    let modo = meta.permissions().mode() & 0o777;
    if modo == 0o600 {
        return;
    }
    match std::fs::set_permissions(key_path, std::fs::Permissions::from_mode(0o600)) {
        Ok(()) => info!(path = %key_path.display(), da = format!("{modo:o}"),
                        "tls.key: permessi stretti a 0600"),
        Err(e) => warn!(path = %key_path.display(),
                        "tls.key è {modo:o} e non sono riuscito a portarla a 0600: {e}"),
    }
}

/// Try to load an existing TLS cert+key pair from disk. Returns an error if the
/// files are missing, corrupted, or cannot be parsed by rustls.
fn try_load_existing_tls(
    cert_path: &std::path::Path,
    key_path: &std::path::Path,
) -> anyhow::Result<TlsAcceptor> {
    let cert_pem = std::fs::read(cert_path).context("reading tls.crt")?;
    let key_pem = std::fs::read(key_path).context("reading tls.key")?;
    stringi_permessi_chiave(key_path);
    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_pem.as_slice())
        .collect::<Result<_, _>>()
        .context("parsing certificate PEM")?;
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut key_pem.as_slice())
        .context("parsing private key PEM")?
        .ok_or_else(|| anyhow::anyhow!("no private key found in tls.key"))?;
    let tls_cfg = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("building TLS ServerConfig")?;
    Ok(TlsAcceptor::from(Arc::new(tls_cfg)))
}

/// Load (or create) a short random id identifying this runtime instance,
/// persisted in `config_dir/instance_id` — same load-or-generate-and-save
/// pattern as the TLS cert above, so it survives restarts/updates but
/// differs between the IDE and every deployed device. Used to derive
/// collision-free MQTT client ids (see `RandomClientId` in hmi-core).
/// Not a UUID/crypto-grade id on purpose: it only needs to disambiguate a
/// handful of concurrent instances against the same broker, and pulling in
/// a `rand`/`uuid` dependency for that would be overkill for the PoC.
fn load_or_create_instance_id(config_dir: &std::path::Path) -> String {
    let path = config_dir.join("instance_id");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    // 3 byte dal kernel CSPRNG. La versione precedente usava l'orologio in
    // nanosecondi XOR il PID, ma il PID era shiftato fuori dalla maschera a
    // 24 bit (codice morto): restavano i 24 bit bassi del clock, che su boot
    // sincronizzati (es. due device accesi insieme) possono coincidere.
    let id = {
        use std::io::Read as _;
        let mut buf = [0u8; 3];
        match std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut buf)) {
            Ok(()) => format!("{:02x}{:02x}{:02x}", buf[0], buf[1], buf[2]),
            Err(e) => {
                // Fallback (piattaforme senza /dev/urandom): clock + PID,
                // stavolta col PID davvero dentro la maschera.
                warn!("instance_id: /dev/urandom unavailable ({e}) — falling back to clock+pid");
                let nanos = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let seed = (nanos as u64) ^ u64::from(std::process::id());
                format!("{:06x}", seed & 0xff_ffff)
            }
        }
    };
    if let Err(e) = std::fs::create_dir_all(config_dir).and_then(|()| std::fs::write(&path, &id)) {
        warn!("could not persist instance_id ({e}) — using it for this run only");
    }
    id
}

/// Build (or reuse) a self-signed TLS certificate with SANs:
///   - DNS: localhost
///   - IP:  127.0.0.1
///   - IP:  <LAN IP> (auto-detected)
///
/// If `config_dir/tls.crt` and `tls.key` already exist and are loadable, they
/// are reused so the browser does not need to re-accept the cert on every restart.
/// Regeneration happens only when the files are missing or unreadable.
/// The cert file is saved to `config_dir/tls.crt` for manual browser import.
fn build_tls_acceptor(config_dir: &PathBuf) -> anyhow::Result<TlsAcceptor> {
    let cert_path = config_dir.join("tls.crt");
    let key_path = config_dir.join("tls.key");

    std::fs::create_dir_all(config_dir).context("creating config directory")?;

    // Reuse existing cert if present and loadable — avoids forcing the browser
    // to re-accept the TLS exception on every runtime restart.
    if cert_path.exists() && key_path.exists() {
        match try_load_existing_tls(&cert_path, &key_path) {
            Ok(acceptor) => {
                info!(path = %cert_path.display(), "reusing existing TLS certificate");
                return Ok(acceptor);
            }
            Err(e) => warn!("existing TLS cert unloadable ({e}), regenerating"),
        }
    }

    // **Un generatore solo** (23-10-2026). Qui c'era la copia gemella di
    // `hmi_web::system::genera_certificato`: stesso rcgen, stessi SAN, stessa
    // chiave a 0600. Il nome e la scadenza che le decisioni 5-6 del piano dei
    // certificati vogliono cambiare si sarebbero dovuti cambiare in due posti,
    // e un giorno in uno solo. Questo ramo si raggiunge solo quando un
    // certificato c'è ma è illeggibile: il primo seme lo fa
    // `POST /api/system/tls/generate`.
    hmi_web::system::genera_certificato(config_dir)?;
    try_load_existing_tls(&cert_path, &key_path)
}

/// A connection the client closed while a request was open, or reset: normal
/// for browsers and proxies, and not worth a WARN line each.
fn is_normal_close(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(err) = cur {
        if let Some(h) = err.downcast_ref::<hyper::Error>() {
            if h.is_incomplete_message() || h.is_canceled() || h.is_closed() {
                return true;
            }
        }
        if let Some(io) = err.downcast_ref::<std::io::Error>() {
            use std::io::ErrorKind::*;
            if matches!(
                io.kind(),
                ConnectionReset | BrokenPipe | ConnectionAborted | UnexpectedEof
            ) {
                return true;
            }
        }
        cur = err.source();
    }
    false
}

/// The host of the panel screens from `--gateway-schermo-host`, checked
/// (phase L5 of the remote link). It must be a host name, and not the host
/// of `--cloud-url`: there it would take the IDE away, because the screens'
/// host serves nothing else.
fn gateway_schermo_host(
    valore: Option<&str>,
    cloud_url: Option<&str>,
) -> Result<Option<String>, String> {
    let Some(host) = hmi_web::schermo::host_dello_schermo(valore.unwrap_or(""))? else {
        return Ok(None);
    };
    if host_del_cloud(cloud_url)
        .as_deref()
        .is_some_and(|p| senza_porta(p) == senza_porta(&host))
    {
        return Err(format!(
            "«{host}» is the host of --cloud-url: the screens need a host of their own"
        ));
    }
    Ok(Some(host))
}

/// The host of `--cloud-url`, a whole address `https://host[:port][/path]`.
fn host_del_cloud(cloud_url: Option<&str>) -> Option<String> {
    let u = cloud_url?.trim();
    let resto = u
        .strip_prefix("https://")
        .or_else(|| u.strip_prefix("http://"))
        .unwrap_or(u);
    let host = resto.split('/').next()?;
    hmi_web::schermo::host_dello_schermo(host).ok().flatten()
}

fn senza_porta(h: &str) -> &str {
    h.split(':').next().unwrap_or(h)
}

/// Whether the screens' host and the host of `--cloud-url` seem to belong to
/// different sites (the last two labels differ). The cookie of the screen is
/// `SameSite=Strict`: after the IDE of another site sends the browser to the
/// ticket, the browser does not send that cookie back, and the screen goes
/// back to the link for ever. A rough check, for a warning only: it does not
/// know the public suffixes (`co.uk`).
fn schermo_su_un_altro_sito(schermo: &str, cloud_url: Option<&str>) -> bool {
    let sito = |h: &str| {
        let etichette: Vec<&str> = senza_porta(h).split('.').collect();
        etichette[etichette.len().saturating_sub(2)..].join(".")
    };
    host_del_cloud(cloud_url).is_some_and(|c| sito(&c) != sito(schermo))
}

#[cfg(test)]
mod normal_close_tests {
    use super::is_normal_close;

    #[test]
    fn a_reset_is_normal_and_another_error_is_not() {
        let reset = std::io::Error::new(std::io::ErrorKind::ConnectionReset, "reset by peer");
        assert!(is_normal_close(&reset));
        let other = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "no");
        assert!(!is_normal_close(&other));
    }
}

#[cfg(test)]
mod product_name_tests {
    use super::Args;
    use clap::CommandFactory;

    /// `--help` shows the name of the binary, which follows the product, and
    /// none of the names before the rename of 2026-12-20.
    #[test]
    fn help_shows_the_name_of_the_binary_and_no_old_name() {
        let help = Args::command().render_help().to_string();
        assert!(help.contains("HMI runtime"));
        assert!(help.contains(&format!("Usage: {}", env!("CARGO_BIN_NAME"))));
        for old in ["SCADA Web Studio", "Soligo Web SCADA", "sws-runtime"] {
            assert!(!help.contains(old), "{old} is still in --help");
        }
    }
}

#[cfg(test)]
mod gateway_switch_tests {
    use super::Args;
    use clap::Parser;

    /// The environment is one for the whole process, and the tests run in
    /// parallel: a test that sets a wrong value on purpose broke the parse of
    /// the other. One test at a time reads `Args` here.
    static AMBIENTE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The VPS quadlet sets `SWS_GATEWAY_TESTI_LEGALI=1`, read as `HMI_…` since 2.29.
    /// clap's default parser for a `bool` flag accepts only `true` and `false` from the
    /// environment: with `1` the gateway would refuse to start.
    #[test]
    fn the_legal_texts_switch_reads_1_and_0_from_the_environment() {
        let _uno_alla_volta = AMBIENTE.lock().unwrap_or_else(|e| e.into_inner());
        let leggi = |v: Option<&str>| {
            match v {
                Some(v) => std::env::set_var("HMI_GATEWAY_TESTI_LEGALI", v),
                None => std::env::remove_var("HMI_GATEWAY_TESTI_LEGALI"),
            }
            Args::try_parse_from(["clearhmi-runtime"]).map(|a| a.gateway_testi_legali)
        };
        for (valore, atteso) in [
            (Some("1"), true),
            (Some("true"), true),
            (Some("yes"), true),
            (Some("0"), false),
            (Some("false"), false),
            (Some("off"), false),
            (None, false),
        ] {
            assert_eq!(
                leggi(valore).unwrap(),
                atteso,
                "HMI_GATEWAY_TESTI_LEGALI={valore:?}"
            );
        }
        // A typo is an error at start, not a silent «off».
        assert!(leggi(Some("acceso")).is_err());
        std::env::remove_var("HMI_GATEWAY_TESTI_LEGALI");
        let a = Args::try_parse_from(["clearhmi-runtime", "--gateway-testi-legali"]).unwrap();
        assert!(a.gateway_testi_legali);
    }

    /// The space quota is on by default, and the VPS can turn it off with
    /// `HMI_GATEWAY_QUOTA_SPAZIO=0` or `--gateway-quota-spazio off`
    /// (18-12-2026).
    #[test]
    fn the_space_quota_is_on_unless_turned_off() {
        let _uno_alla_volta = AMBIENTE.lock().unwrap_or_else(|e| e.into_inner());
        let leggi = |v: Option<&str>, argomenti: &[&str]| {
            match v {
                Some(v) => std::env::set_var("HMI_GATEWAY_QUOTA_SPAZIO", v),
                None => std::env::remove_var("HMI_GATEWAY_QUOTA_SPAZIO"),
            }
            let mut tutti = vec!["clearhmi-runtime"];
            tutti.extend_from_slice(argomenti);
            Args::try_parse_from(tutti).map(|a| a.gateway_quota_spazio)
        };
        assert!(leggi(None, &[]).unwrap(), "on by default");
        assert!(!leggi(Some("0"), &[]).unwrap());
        assert!(!leggi(Some("off"), &[]).unwrap());
        assert!(leggi(Some("1"), &[]).unwrap());
        assert!(!leggi(None, &["--gateway-quota-spazio", "off"]).unwrap());
        assert!(!leggi(None, &["--gateway-quota-spazio=false"]).unwrap());
        assert!(leggi(None, &["--gateway-quota-spazio"]).unwrap());
        // A typo is an error at start, not a silent «off».
        assert!(leggi(Some("spenta"), &[]).is_err());
        std::env::remove_var("HMI_GATEWAY_QUOTA_SPAZIO");
    }

    /// The host of the screens (phase L5 of the remote link): off when
    /// absent or empty, as the commented line of the VPS quadlet leaves it;
    /// a host name when written; refused when it is not a name or when it is
    /// the host of `--cloud-url`.
    #[test]
    fn the_screen_host_is_off_unless_written() {
        let _uno_alla_volta = AMBIENTE.lock().unwrap_or_else(|e| e.into_inner());
        let leggi = |v: Option<&str>, argomenti: &[&str]| {
            match v {
                Some(v) => std::env::set_var("HMI_GATEWAY_SCHERMO_HOST", v),
                None => std::env::remove_var("HMI_GATEWAY_SCHERMO_HOST"),
            }
            let mut tutti = vec!["clearhmi-runtime"];
            tutti.extend_from_slice(argomenti);
            let a = Args::try_parse_from(tutti).unwrap();
            super::gateway_schermo_host(
                a.gateway_schermo_host.as_deref(),
                Some("https://sws.soligo.net"),
            )
        };
        assert_eq!(leggi(None, &[]), Ok(None));
        assert_eq!(leggi(Some(""), &[]), Ok(None));
        assert_eq!(
            leggi(Some("hmi.sws.soligo.net"), &[]),
            Ok(Some("hmi.sws.soligo.net".into()))
        );
        assert_eq!(
            leggi(
                None,
                &["--gateway-schermo-host", "https://Hmi.Sws.Soligo.Net/"]
            ),
            Ok(Some("hmi.sws.soligo.net".into()))
        );
        assert!(
            leggi(Some("sws.soligo.net"), &[]).is_err(),
            "the IDE's host"
        );
        assert!(leggi(Some("hmi.sws.soligo.net/x"), &[]).is_err());
        std::env::remove_var("HMI_GATEWAY_SCHERMO_HOST");

        use super::gateway_schermo_host as h;
        assert!(h(Some("sws.soligo.net:8443"), Some("https://sws.soligo.net/")).is_err());
        assert!(h(Some("sws.soligo.net"), Some("http://sws.soligo.net:8460/x")).is_err());
        assert_eq!(
            h(Some("hmi.localhost:8460"), None),
            Ok(Some("hmi.localhost:8460".into()))
        );
        // The port of https itself goes: a browser never writes it in `Host`.
        assert_eq!(
            h(
                Some("hmi.sws.soligo.net:443"),
                Some("https://sws.soligo.net")
            ),
            Ok(Some("hmi.sws.soligo.net".into()))
        );

        // The same site, for the `SameSite=Strict` cookie of the screen.
        use super::schermo_su_un_altro_sito as altro;
        assert!(!altro("hmi.sws.soligo.net", Some("https://sws.soligo.net")));
        assert!(!altro(
            "hmi.soligo.net:8460",
            Some("https://sws.soligo.net:8443/x")
        ));
        assert!(altro("hmi.example.com", Some("https://sws.soligo.net")));
        assert!(!altro("hmi.example.com", None));
    }
}
