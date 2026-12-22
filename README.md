# ClearHMI

> Formerly **SWS — SCADA Web Studio**. The new name arrives in steps: images, services and paths on the devices
> still use `sws` until the rename is complete.

[![CI](https://github.com/soligolab/clearhmi/actions/workflows/ci.yml/badge.svg)](https://github.com/soligolab/clearhmi/actions/workflows/ci.yml)
[![License: AGPL-3.0 or commercial](https://img.shields.io/badge/License-AGPL--3.0%20or%20commercial-blue.svg)](LICENSING.md)
[![Container: GHCR](https://img.shields.io/badge/Container-GHCR-green.svg)](https://github.com/soligolab/clearhmi/pkgs/container/sws-runtime)

**ClearHMI is an open-source, web-based SCADA platform for industrial embedded hardware.** A single
Rust binary talks to real PLCs and field devices over a vendor-neutral protocol layer, holds a
live in-memory tag database, and serves both a browser-based WYSIWYG synoptic editor and an
operator viewer — no separate engineering software to install, free to use under the AGPL-3.0 (a commercial
license is available for those who cannot meet its obligations, see [License](#license)). The reference target is
the **Pixsys** line of industrial Rockchip HMI/edge panels (PX30, RK3399, RK3588), alongside
generic Linux and x86_64 hosts for development and evaluation.

> **Status: proof of concept.** This repository is an exploratory PoC, not yet a product. The
> long-term destination is described in [`docs/SWS_Project_Specification.md`](docs/SWS_Project_Specification.md);
> the short-term reality and working mode are in [`docs/CONTEXT.md`](docs/CONTEXT.md). Where they
> conflict, `CONTEXT.md` wins until the PoC graduates.

---

## Key features

**Editor**
- Browser-based WYSIWYG synoptic canvas, 32 widget types (gauges, trends, alarm banners, bar/pie
  charts, tables, symbols, pipes, faceplates, and more)
- Parametric faceplates (motor, valve, tank level) for reusable equipment components
- Built-in SCADA symbol gallery, drag-and-drop tag binding, live preview while editing
- Projects are plain YAML files in a folder — git-friendly, human-readable, diffable

**Protocols**
- Modbus TCP + RTU, OPC-UA client and server, MQTT with Sparkplug B, Siemens S7, EtherNet/IP
  (ControlLogix symbolic tags), Home Assistant

**Runtime**
- Live tag database with soft real-time streaming
- ISA-18.2 alarm engine (4-state, acknowledge, shelving, delay, inhibit, journal)
- SQLite-backed historian with deadband/on-change/periodic sampling and interactive trend charts
- Recipe manager (ISA-88-style setpoint sets), Python scripting in a RestrictedPython sandbox
  (cron/interval/startup/tag-change triggers; tag expressions are plain Python), SMTP notifications, GitOps (per-project git pull/rollback)

**Operations**
- Multi-device management and remote deploy from the IDE, mDNS discovery on the LAN
- Authentication (RBAC + ABAC zone permissions): a panel without users is closed until it is
  paired with a one-time code; the IDE asks for a login and prints a first-access code. TLS starts
  by itself on panels whose installer finds `certutil` (the Pixsys panels), one click away elsewhere
- Append-only audit log, installable PWA

**Two rendering engines**
- **HTML/Web** (production): SVG + Canvas 2D in a browser, the full widget catalog
- **LVGL** (proof-of-concept companion): native embedded rendering with no browser engine at all,
  for panels that can't or shouldn't run a browser

  See [HTML vs LVGL rendering engines](#html-vs-lvgl-rendering-engines) below for the trade-offs.

---

## Installation

### Prerequisites

| Tool | Minimum version | Install |
|------|-----------------|---------|
| Rust | 1.88 (MSRV); le macchine di sviluppo e la CI usano 1.94 | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |
| Node.js | 20 | [nodejs.org/download](https://nodejs.org/en/download) |
| pnpm | 9 | `npm install -g pnpm` |
| Python | 3.10+ | usually already present on Linux |
| clang + libclang | any | `sudo apt install clang libclang-dev` |
| SDL2 (dev) | 2.x | `sudo apt install libsdl2-dev` |
| FreeType (dev) | any | `sudo apt install libfreetype-dev` — il viewer LVGL disegna il testo con FreeType (Q24); senza, la build fallisce su `ft2build.h` |

The last two are **not optional**: `sws-lvgl-viewer` is part of the workspace,
builds LVGL from C source through bindgen and links SDL2, so `cargo check
--workspace` needs both. It was excluded until 2026-08-25 — which meant the
crate where most defects turned up was the one crate neither CI nor `cargo
check` ever looked at.

```bash
git clone https://github.com/soligolab/clearhmi.git
cd clearhmi
cd editor && pnpm install && cd ..   # frontend deps, first time only
```

### 1. Running the editor on a Linux server

The editor is the IDE only — no operator viewer, meant for a developer or engineering machine
that then deploys to remote runtimes:

```bash
./scripts/start_editor.sh        # IDE on http://localhost:8460 + HTTP companion on :8090
```

Run several instances side by side on the same machine with `--instance N` (e.g. `--instance 2`
→ ports 8462/8091, its own `.run-editor-2/` data directory). See
[scripts/README.md](scripts/README.md) for the full reference.

**Working from Windows.** ClearHMI has no native Windows app, and that is deliberate — a native
Windows desktop app is an explicit non-goal ("web-only by design", see
`docs/SWS_Project_Specification.md` §2). You don't need one:

- **Nothing installed on Windows** — run the editor on a Linux machine and open
  `http://<that-machine>:8460` from the Windows browser. This is how the maintainer actually
  works (see [docs/TEST_SETUPS.md](docs/TEST_SETUPS.md)): the editor runs on a headless server,
  the browsing happens from the desktop over the LAN.
- **The editor on the Windows machine itself** — run the portable editor package
  (`clearhmi-editor-<version>-linux-x86_64.tar.gz` from `./scripts/build_deploy.sh`) inside **WSL2**
  and open `http://localhost:8460`. WSL2 forwards localhost, and the package needs only a
  `python3` present. **Not verified** — no one has run it this way.

### 2. Installing the runtime on remote devices

Three ways to get `clearhmi-runtime` onto a device, in order of how the maintainer actually uses them:

**a) tar.gz / generic Linux installer** — for any x86_64 or generic ARM64 Linux host with
systemd:

```bash
./scripts/package.sh                       # → dist/clearhmi-<version>-linux-<arch>.tar.gz
scp dist/clearhmi-<version>-linux-<arch>.tar.gz user@<device-ip>:/tmp/

# on the device
cd /tmp && tar xzf clearhmi-<version>-linux-<arch>.tar.gz
cd clearhmi-<version>-linux-<arch>
sudo ./install.sh
sudo systemctl enable --now clearhmi-runtime
```

Installs a read-only binary+assets tree at `/opt/hmi/`, persistent data at `/var/lib/hmi/`, and
credentials in `/etc/hmi/runtime.env`. Update by repeating the same steps with a new tarball;
uninstall with `sudo ./install.sh --uninstall` (data is kept unless you also `rm -rf
/var/lib/hmi /etc/hmi`). Full walkthrough: [docs/manual/10_deployment.md](docs/manual/10_deployment.md).

**b) Container (podman, rootless)** — the runtime ships as a self-contained, publicly readable
image (binary + templates + SPA, no credentials needed to pull):

```bash
# on the device
./deploy/container/install-container.sh --pull   # ghcr.io/soligolab/clearhmi-runtime:latest-<arch>
```

Detects the device architecture (`arm64` for Pixsys/Rockchip panels, `x86_64` for generic
hosts) and installs a systemd-managed podman quadlet with no `sudo` required. Data lives at
`/data/user/hmi/{projects,config,logs}`. The full procedure — cross-compile, publish, install,
update — is in [docs/DEPLOY_CONTAINER_AARCH64.md](docs/DEPLOY_CONTAINER_AARCH64.md) and
[docs/DEPLOY_CONTAINER_X86_64.md](docs/DEPLOY_CONTAINER_X86_64.md). For a device that can't
reach the registry, the same install can be pushed from the IDE over SSH (*Configuration → Instance → Device
→ Install*), which copies the archive instead of pulling.

**c) Yocto cross-compile** — the historical native path for Pixsys hardware (PX30, RK3399,
RK3588): a native `aarch64` binary as a systemd service, no container involved. Since
2026-09-10 the container image for aarch64 is built without the Pixsys SDK (cross-compiled in
an Ubuntu container), so the SDK is only needed for this native path.

```bash
./scripts/yocto/build.sh                 # cross-compile with the Pixsys Yocto SDK
./scripts/yocto/deploy.sh <device-ip>    # scp binary + assets, restart the systemd service
```

Full flow, SDK setup, and device layout: [docs/YOCTO_CROSSCOMPILE.md](docs/YOCTO_CROSSCOMPILE.md).

A second, older container path used to live here — a `compose.yaml` starting two containers
(`sws-runtime` + an `sws-editor` nginx). It was **removed on 2026-09-02**: it could not work.
Its runtime image never passed `--viewer-port`, so nothing listened on the port compose
published; and the service named `editor` served `index.html`, which is the *operator viewer*
bundle, proxied to the viewer port — the IDE is `index-admin.html` and needs the admin routes.
Recover it from git history if you ever want to look; the container path that works is (b) above.

### 3. Connecting the editor to a remote runtime

From the standalone editor (or from any runtime's own admin IDE): **Configuration → Instance → Device → Connection →
Connect**, enter the remote runtime's URL, username and password (e.g.
`https://10.0.1.50:7444`). This does two things at once:

- enables **Deploy** — pushing the open project to that runtime;
- opens a **live relay** of that runtime's tags and alarms over WebSocket, so you can watch real
  values while you edit. The remote credential/token stays in the local editor process — it is
  never sent to the browser.

Devices on the same LAN are also auto-discoverable via mDNS from the multi-device dashboard
(*Configuration → Instance → Device → Devices*), no manual IP entry needed.

### 4. Certificate management

TLS is **opt-in**; ClearHMI starts in plain HTTP by default (fine for `localhost`, which browsers
already treat as a secure context). Activate it from **Configuration → Instance → Device → Status →
TLS certificate**:

- **Genera self-signed** — creates `tls.crt`/`tls.key` (SAN: `localhost`, `127.0.0.1`, the LAN
  IP) and restarts in HTTPS.
- **Carica cert+key** — upload a CA-signed PEM certificate instead.
- **Disabilita TLS** — removes the certificate and returns to plain HTTP.

Once TLS is active, accept the self-signed certificate on first access. Where the runtime is
started with `--http-port` (`start_runtime.sh`, `start_editor.sh`) the plain-HTTP companion port
(`:8080` for the runtime, `:8090` for the standalone editor) serves a guided acceptance page; a
panel in a container does not open it. To trust the certificate elsewhere on the LAN:

```bash
curl -k https://<device-ip>:7443/cert -o sws.crt
```

### 5. Deploying a project

- **From the IDE**, connected to a remote runtime as above: the multi-device dashboard
  (*Configuration → Instance → Device → Devices*) deploys to one or many devices at once.
- **Package builder** (*Configuration → Instance → Developer → Runtime package*, or `./scripts/package.sh` from the CLI) builds a
  distributable tarball — see [docs/manual/11_packaging_deploy.md](docs/manual/11_packaging_deploy.md).
- **GitOps** — a project folder can be a git repository; pull and roll back per project from the
  IDE — see [docs/manual/12_gitops.md](docs/manual/12_gitops.md).

### 6. Viewing remote logs and variables

Once the editor is connected to a remote runtime (§3), the device's logs stream live over WebSocket into the log drawer (**☰ Menu → Log**, target
`remote:`), and **Configuration → Project → Tags** (or the operator viewer itself)
shows live tag values via the same snapshot-plus-delta WebSocket protocol the runtime uses
internally.

### 7. Viewing the web page

- **Operator viewer**: `http://<device-ip>:7443` (or `https://` once TLS is enabled) — read-only,
  optimized for touchscreens, always shows the alarm banner.
- **Kiosk mode**, fullscreen auto-start on a panel: `./scripts/kiosk.sh --url
  https://localhost:7443 --fullscreen` (`clearhmi-kiosk`, a GTK4+WebKitGTK wrapper — requires those
  libraries on the host; Pixsys devices instead run an external Chromium-on-Weston process).
- **PWA**: install the viewer straight from the browser's install prompt for an app-like,
  offline-tolerant shell.

---

## HTML vs LVGL rendering engines

ClearHMI can render the same YAML synoptic project two different ways. Both consume the exact same
tag database over the exact same REST/WebSocket API — only the rendering path and the widget
catalog differ.

| | HTML / Web | LVGL |
|---|---|---|
| Maturity | Production-grade, the default since day one | Proof-of-concept companion engine, opt-in |
| Rendering | SVG + Canvas 2D inside a browser engine | Native LVGL widgets, no browser at all |
| Runs via | Any modern browser, or `clearhmi-kiosk` (GTK4+WebKitGTK fullscreen wrapper) | `clearhmi-lvgl-viewer` — SDL2 desktop simulator, Linux framebuffer, DRM/KMS, or a native Wayland client |
| Widget coverage | Full catalog — all 32 object types | 31 of 32 types today: rect, text, button, led, slider, progress_bar, checkbox, radio, ellipse, line, gauge, state_lamp, table, navbutton, trend, alarm_viewer, text_list, bar_chart, sparkline, alarm_banner, faceplate, symbol (16 built-in icons only, hand-drawn on an `lv_canvas` — see below), grid, pipe, alarm_bell, recipe_panel, setpoint, xy_plot, pie_chart (donut mode only), lang_button, lang_selector (project-content translation, `{{token}}` placeholders resolved per-language — a language switch reloads the current page) |
| Known gaps | none | no `image` rendering (no image-decode pipeline configured); `symbol` covers only the 16 hand-drawn built-ins, not the 12 vendored SVG files or custom symbols; `pie_chart` only draws a donut ring, not a filled pie; `pipe` only supports straight routing and a static (non-live) fill color; `radio` is approximated with a square checkbox (LVGL has no native radio widget); Rust↔LVGL binding is pinned to LVGL 8.x pending validation of v9/DRM parity on real hardware |
| Footprint | Needs a full browser engine — heavier RAM/CPU; excluded from the Yocto/Pixsys cross-compile sysroot (GTK4/WebKitGTK aren't available there) | Lightweight, no browser engine; scripting stays server-side so the viewer binary needs no embedded Python |
| Deployment | Always-on, the primary path | Companion service in the same container image — built in by default since 2026-08-24 on the aarch64 images (`--no-lvgl` to leave it out); never a fork of the runtime |

**When to use which**: default to HTML/Web — it's the complete, battle-tested path. Reach for
LVGL only when the target device genuinely can't host a browser engine and the synoptic only
needs the 31 widget types LVGL currently supports.

---

## Development

### Runtime (Rust)

```bash
cd runtime
cargo check --workspace
cargo test  --workspace
```

### Editor (Node + pnpm)

```bash
cd editor
pnpm install
pnpm build      # production SPA into dist/ (served by the runtime)
pnpm dev        # Vite dev server with hot reload (optional)
pnpm test:e2e   # Playwright end-to-end tests (needs a running runtime)
```

---

## Documentation

**[📖 Manuale Utente ClearHMI](docs/manual/MAIN.md)** — full guide (Italian) with screenshots.

| Section | Link |
|---------|------|
| Quick Start | [docs/manual/02_quickstart.md](docs/manual/02_quickstart.md) |
| Editor guide | [docs/manual/04_editor_guide.md](docs/manual/04_editor_guide.md) |
| Widget reference | [docs/manual/05_widget_reference.md](docs/manual/05_widget_reference.md) |
| Protocols | [docs/manual/06_protocols.md](docs/manual/06_protocols.md) |
| Deployment | [docs/manual/10_deployment.md](docs/manual/10_deployment.md) |
| API reference | [docs/manual/13_api_reference.md](docs/manual/13_api_reference.md) |

Architectural Decision Records are in [`docs/adr/`](docs/adr/). Session state and the open task
list live in [`STATUS.md`](STATUS.md); change history in [`CHANGELOG.md`](CHANGELOG.md).

---

## Architecture

```
┌──────────────────────────────────────────────────────────────┐
│  Browser                                                      │
│  ┌──────────────────────┐   ┌──────────────────────────────┐ │
│  │ Admin IDE / editor   │   │  Operator viewer             │ │
│  │ WYSIWYG synoptics    │   │  live tag streaming (WS)     │ │
│  └──────────┬───────────┘   └───────────────┬──────────────┘ │
│       REST / WS :7444 (or :8460)      REST / WS :7443         │
└─────────────┼─────────────────────────────┼──────────────────┘
              │                             │
┌─────────────┴─────────────────────────────┴──────────────────┐
│  clearhmi-runtime (single Rust binary)                            │
│  ┌──────────┐  ┌──────────┐  ┌────────────────────────────┐  │
│  │ hmi-core │  │ hmi-auth │  │ hmi-historian (ring+SQLite)│  │
│  │ tag DB   │  │ RBAC+ABAC│  └────────────────────────────┘  │
│  └────┬─────┘  └──────────┘  ┌────────────────────────────┐  │
│       │   plugin C ABI       │ hmi-audit (hash-chain log) │  │
│  ┌────┴────────────────────┐ └────────────────────────────┘  │
│  │ Modbus · OPC-UA · MQTT  │                                 │
│  │ S7 · EtherNet/IP · HA   │                                 │
│  └─────────────────────────┘                                 │
└──────────────────────────────────────────────────────────────┘
```

The runtime is **single-binary, mono-project**: one `clearhmi-runtime` process serves the operator
viewer, the admin IDE, and all comm plugins, and auto-opens the last active project on boot.

**Ports:**

| Port | Role | Notes |
|------|------|-------|
| `7443` | Operator viewer (RuntimeViewer SPA) | started by `start_runtime.sh` |
| `7444` | Admin IDE + full admin API | started by `start_runtime.sh` |
| `8460` | Standalone editor IDE (no viewer) | started by `start_editor.sh` on a dev PC |
| `8080` / `8090` | HTTP companion (TLS-cert acceptance helper) | only when TLS is enabled |

**Authentication is on by default.** A device without users is **waiting for pairing**: it shows a
one-time code, and whoever enters it creates the device's Admin. An IDE instance asks for a login and
prints a first-access code on the terminal while no user exists. The only open mode is the
development flag `--senza-autenticazione`, refused on a machine with a public address. Since
18-11-2026 the native installers (Yocto, generic Linux) seed no `admin`/`admin` either: they wait for
the pairing code like the container, and print it. The runtime
serves **HTTPS** when `tls.crt` exists: a panel in a container generates it at first start where the
installer finds `certutil` (the Pixsys panels); elsewhere HTTPS is enabled from
*Configuration → Instance → Device → Status → TLS certificate*.

**Monorepo layout:**

| Directory | Language | Purpose |
|---|---|---|
| [`runtime/`](runtime/) | Rust | Cargo workspace: runtime binary + all crates (see below) |
| [`editor/`](editor/) | TypeScript + React | WYSIWYG synoptic editor + operator viewer SPA |
| [`scripts/`](scripts/) | Bash | Dev launchers, packaging, kiosk, container builds |
| [`deploy/`](deploy/) | — | Generic-Linux installer + systemd unit, container quadlets, Yocto assets |
| [`examples/`](examples/) | — | Project templates and sample synoptics |
| [`docs/`](docs/) | Markdown | Context, ADRs, and the [user manual](docs/manual/MAIN.md) |

**Rust crates** (under [`runtime/crates/`](runtime/crates/)):
`hmi-core` (tag engine) · `hmi-web` (Axum server) · `hmi-auth` (RBAC/ABAC) ·
`hmi-historian` (trends) · `hmi-audit` (hash-chain log) · `hmi-pyscript` (Python scripting) ·
`sws-kiosk` (WebKitGTK viewer) · `sws-lvgl-viewer` (embedded LVGL viewer) ·
`sws-plugin-api` + plugins `modbus`, `opcua`, `mqtt`, `s7`, `enip`, `homeassistant`.

**Protocol layer**: `hmi-web` is the only crate that exposes anything externally — a dual-port
Axum router (7443/7444). The core crates (`hmi-core`, `hmi-historian`, `hmi-pyscript`,
`hmi-auth`, `hmi-audit`, and every `sws-plugin-*`) have no dependency on it; they publish to and
read from a shared `TagDb` over `tokio::sync::broadcast` channels. The REST surface
(`/api/project*`, `/api/synoptics/:name`, `/api/tags*`, `/api/alarms*`, `/api/history/:tag`,
`/api/recipes/*`, `/api/deploy/*`, `/api/discover`, …) and the WebSocket
endpoints (`/ws/tags`, `/ws/alarms`, `/ws/logs`) are consumed identically by the browser SPA,
`sws-kiosk`, and `sws-lvgl-viewer` — the LVGL engine is a separate Rust binary that talks to
`hmi-web` purely as a REST/WS client, with zero changes required in the runtime itself (see
[docs/adr/0002-lvgl-rendering-engine.md](docs/adr/0002-lvgl-rendering-engine.md)). Protocol
availability (Modbus, OPC-UA, MQTT, S7, EtherNet/IP, Home Assistant) is therefore identical
regardless of which renderer is attached — only the widget catalog differs.

---

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). All contributors must sign off commits with
`git commit -s` (DCO) and sign the [Contributor License Agreement](CLA.md) once. Please read our [Code of Conduct](CODE_OF_CONDUCT.md).

---

## Security

Report vulnerabilities via GitHub Security Advisories or `security@clearhmi.com`.
See [SECURITY.md](SECURITY.md) for the full disclosure policy.

> ⚠️ In plain HTTP, logins and project data travel unencrypted. Enable TLS before exposing a
> runtime on an untrusted network, and keep ports 7443 and 7444 inside the plant network.

---

## License

© Mauro Soligo (Soligonet). **ClearHMI is dual licensed**: you choose between

- the [GNU Affero General Public License v3.0](LICENSE) (`AGPL-3.0-only`) — free of charge, open source (OSI): if you
  distribute ClearHMI, or offer a modified ClearHMI over a network, you must provide the source code, including your changes;
- a **commercial license**, a contract on request, for those who cannot or do not want to meet the AGPL obligations.

[LICENSING.md](LICENSING.md) explains both, in Italian and English, and how to ask for the commercial license.
Third-party components keep their own licenses ([`third-party/`](third-party/README.md)). External contributions need
the DCO sign-off **and** the [CLA](CLA.md).
