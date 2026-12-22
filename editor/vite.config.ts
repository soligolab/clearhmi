import { execSync } from "node:child_process";
import { readFileSync } from "node:fs";
import react from "@vitejs/plugin-react";
import { defineConfig, type Plugin } from "vite";

// ── The product name (ClearHMI, plan docs/plans/2026-12-20-rinomina-clearhmi.md, B1) ──
// It lives in one file, `product.env` at the repo root: the texts of the
// interface (`{{product}}` in the language files) and the page titles
// (`%PRODUCT_NAME%` in the HTML) read it from there, never written by hand.
const productValue = (key: string) => {
  const testo = readFileSync(new URL("../product.env", import.meta.url), "utf8");
  const riga = testo.split("\n").find((r) => r.startsWith(`${key}=`));
  if (!riga) throw new Error(`product.env: ${key} is missing`);
  return riga.slice(key.length + 1).trim();
};
const PRODUCT_NAME = productValue("PRODUCT_NAME");
// The folder name on the devices (step B3): `/data/user/<dir>`, `/usr/share/<dir>`…
const PRODUCT_DIR = productValue("PRODUCT_DIR");

/** `%PRODUCT_NAME%` in the HTML entry pages becomes the product name. */
function productName(): Plugin {
  return {
    name: "product-name",
    transformIndexHtml: (html) => html.replaceAll("%PRODUCT_NAME%", PRODUCT_NAME),
  };
}

// ── L'identità di QUESTO bundle ──────────────────────────────────────────────
//
// Fino al 09-10-2026 ogni «versione» visibile all'utente veniva dal binario
// Rust (`runtime_version`, da `GET /api/system`): nessuna descriveva il
// JavaScript in esecuzione. Con la pagina d'ingresso servita senza
// `Cache-Control`, il browser può tenersi un `index-admin.html` vecchio — e
// quello nomina i bundle con l'hash, quindi trattiene indietro tutto — mentre
// il server è aggiornato. Il maintainer lo ha vissuto, e ha chiesto «una
// data/ora di build e una revisione».
//
// Qui il timestamp si può incidere davvero: `vite.config.ts` viene valutato a
// ogni build, a differenza di un `build.rs` di cargo che cargo riesegue solo
// quando cambiano i suoi `rerun-if-changed` (per questo, lato Rust, la data è
// la mtime del binario e non un valore inciso).
const VERSIONE = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8")).version;
const GIT = (() => {
  try {
    return execSync("git rev-parse --short HEAD", { stdio: ["ignore", "pipe", "ignore"] })
      .toString()
      .trim();
  } catch {
    // Senza git — una build da sorgenti copiati — si dichiara di non saperlo
    // invece di inventare: un «sconosciuta» leggibile, non un trattino muto.
    return "sconosciuta";
  }
})();

// Default proxy target for `pnpm dev`. The editor is an admin tool and connects
// to the admin port (8444). Override at the shell with
// `VITE_RUNTIME_URL=https://px30.local:8444 pnpm dev` to point the editor
// at a runtime running on another machine — useful for editing a project
// hosted on a device while developing on a laptop.
const RUNTIME_TARGET = process.env.VITE_RUNTIME_URL ?? "https://localhost:8444";
const WS_TARGET = RUNTIME_TARGET.replace(/^http/, "ws");

// The IBM Plex woff2 files of the IDE and of the home page (src/ui/fontIde.ts,
// src/presentazione/fonts.css) leave the build in dist/assets with a hash in the
// name. SIL OFL-1.1, condition 2: every copy carries its licence. So the OFL
// texts go into dist/assets too, next to the fonts. They get a hash in the
// name like every other file there (IBMPlexSans-OFL-<hash>.txt): the runtime
// tells browsers to keep anything under /assets/ for a year (hmi-web cache.rs),
// so a fixed name would keep an old text after an update. The fixed-name copy
// for people is /fonts/IBMPlexSans-OFL.txt. The source is the copy in
// public/fonts; scripts/check_font.sh checks that this plugin is here and,
// after a build, that the texts sit next to every Plex file, with a hash.
const PLEX_LICENCES = ["IBMPlexSans-OFL.txt", "IBMPlexMono-OFL.txt"];

function plexLicences(): Plugin {
  return {
    name: "sws-plex-licences",
    apply: "build",
    generateBundle() {
      for (const name of PLEX_LICENCES) {
        this.emitFile({
          type: "asset",
          // `name`, not `fileName`: Vite adds the hash (assets/[name]-[hash][extname]).
          name,
          source: readFileSync(new URL(`./public/fonts/${name}`, import.meta.url)),
        });
      }
    },
  };
}

export default defineConfig({
  define: {
    __SWS_VERSIONE__: JSON.stringify(VERSIONE),
    __SWS_GIT__: JSON.stringify(GIT),
    __SWS_BUILD_MS__: JSON.stringify(Date.now()),
    __PRODUCT_NAME__: JSON.stringify(PRODUCT_NAME),
    __PRODUCT_DIR__: JSON.stringify(PRODUCT_DIR),
  },
  plugins: [react(), plexLicences(), productName()],
  // **La pagina operatore funziona sotto un prefisso** (29-10-2026, piano
  // `docs/archive/2026-10-29-schermo-remoto.md`): dal cloud si apre a
  // `/screen/<pannello>/` (`/schermo/<pannello>/` prima della fase D8), e tutto — pagina, script, font — deve arrivare dal
  // pannello, non dalla radice del sito. Quindi:
  //
  // - dentro script e fogli di stile gli indirizzi sono **relativi al file che
  //   li nomina** (`import.meta.url`): valgono ovunque il file sia servito;
  // - in `index.html` (la pagina operatore) sono relativi alla pagina;
  // - nelle altre pagine d'ingresso restano **assoluti**. L'IDE nel cloud sta
  //   sotto `/p/<azienda>/<progetto>/`, dove il gateway chiede la sessione a
  //   ogni richiesta: un `<script src>` relativo non la porterebbe. Alla
  //   radice il gateway serve gli stessi file senza chiederla.
  experimental: {
    renderBuiltUrl(filename, { hostId, hostType }) {
      if (hostType === "js" || hostType === "css") return { relative: true };
      if (hostType === "html" && /(^|\/)index\.html$/.test(hostId)) return `./${filename}`;
      return `/${filename}`;
    },
  },
  resolve: {
    alias: { "@": "/src" },
  },
  server: {
    proxy: {
      "/api": {
        target: RUNTIME_TARGET,
        secure: false,
        changeOrigin: true,
        configure: (proxy) => {
          proxy.on("error", (err: NodeJS.ErrnoException) => {
            if (err.code === "EPIPE" || err.code === "ECONNRESET") return;
            console.error("[api proxy]", err.message);
          });
        },
      },
      "/ws": {
        target: WS_TARGET,
        secure: false,
        ws: true,
        changeOrigin: true,
        configure: (proxy) => {
          proxy.on("error", (err: NodeJS.ErrnoException) => {
            if (err.code === "EPIPE" || err.code === "ECONNRESET") return;
            console.error("[ws proxy]", err.message);
          });
        },
      },
    },
  },
  build: {
    rollupOptions: {
      input: {
        main:  "index.html",
        admin: "index-admin.html",
        // Finestra staccata dei log. È un file reale in `dist`, quindi il
        // runtime lo serve da `ServeDir` per match diretto: l'URL deve essere
        // esattamente `/index-log.html`, perché `/log` cadrebbe nel fallback
        // SPA e restituirebbe l'IDE (router.rs, not_found_service).
        log:   "index-log.html",
        // Finestra staccata della chat dell'assistente. Stesso vincolo del log:
        // l'URL deve essere esattamente `/index-chat.html`, perché `/chat`
        // cadrebbe nel fallback SPA e restituirebbe l'IDE.
        chat:  "index-chat.html",
        // L'editor dei simboli in una finestra sua (22-11-2026): stesso vincolo
        // sull'URL, `/index-symbols.html` esatto.
        symbols: "index-symbols.html",
        // La console di amministrazione (06-10-2026). **Applicazione a sé**,
        // non una schermata dell'IDE: da lì si decide su quale versione gira
        // ogni azienda, e lo strumento che governa le versioni non può essere
        // fissato a una di esse (decisione 44). Oggi la serve il runtime
        // dell'IDE, domani il gateway.
        // Stesso vincolo di log e chat sull'URL: `/index-console.html`
        // esatto, perché `/amministrazione` cadrebbe nel fallback SPA.
        console: "index-console.html",
        // The presentation page of the cloud (07-12-2026), at `/` of the
        // gateway. A Vite entry since 10-12-2026, only for its typeface: the
        // IBM Plex files come from the bundle. The gateway looks for
        // `dist/presentazione.html`, the same path as when it was in public/.
        presentazione: "presentazione.html",
      },
      output: {
        manualChunks(id) {
          // Stable vendor chunks — cached by the browser between app deploys.
          if (id.includes("/node_modules/react-dom/") ||
              id.includes("/node_modules/react/")) {
            return "react-vendor";
          }
          if (id.includes("/node_modules/@codemirror/") ||
              id.includes("/node_modules/codemirror/")) {
            return "codemirror";
          }
          if (id.includes("/node_modules/@tanstack/")) {
            return "router";
          }
          if (id.includes("/node_modules/i18next") ||
              id.includes("/node_modules/react-i18next")) {
            return "i18n";
          }
        },
      },
    },
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./tests/configurazione.ts"],
    // Solo i test unitari. `e2e/` sono spec Playwright: vitest le raccoglieva e
    // le contava come 5 file falliti a ogni esecuzione (fallisce l'import di
    // `@playwright/test` fuori dal suo runner), rendendo `pnpm test` rosso
    // sempre e quindi inutile come verifica. Le e2e girano con `pnpm test:e2e`.
    // Anche i test colocati in src/ (es. expr/engine.test.ts,
    // canvas/trendModel.test.ts): con il solo tests/** giravano MAI —
    // scoperto il 2026-08-23, i "7 test del motore espressioni" non erano
    // mai stati eseguiti davvero.
    include: ["tests/**/*.{test,spec}.{ts,tsx}", "src/**/*.{test,spec}.{ts,tsx}"],
  },
});
