// SWS Service Worker — app shell cache for offline capability.
// Caches the main JS/CSS assets; API and WS calls always go to network.

const CACHE = "sws-shell-v1";

// On install: cache the app shell assets Vite emits.
self.addEventListener("install", (event) => {
  self.skipWaiting();
  event.waitUntil(
    caches.open(CACHE).then((cache) =>
      cache.addAll(["/", "/index.html"])
    )
  );
});

// On activate: clean up old caches.
self.addEventListener("activate", (event) => {
  event.waitUntil(
    caches.keys().then((keys) =>
      Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k)))
    ).then(() => self.clients.claim())
  );
});

// Fetch strategy:
//   - /api/* and /ws/* → network only (never cache)
//   - Everything else → network first, fall back to cache
self.addEventListener("fetch", (event) => {
  const url = new URL(event.request.url);
  if (url.pathname.startsWith("/api/") || url.pathname.startsWith("/ws/")) {
    // Network-only for API/WS
    return;
  }
  // Lo schermo di un pannello aperto dal cloud (29-10-2026): pagine e dati
  // sono del pannello, e un service worker registrato altrove sullo stesso
  // sito non li deve né mettere in cache né servire da lì. `/screen/` dalla
  // fase D8 (18-12-2026), `/schermo/` prima.
  if (url.pathname.startsWith("/screen/") || url.pathname.startsWith("/schermo/")) return;
  // Il manuale (12-11-2026, piano manuale pubblico M2) è un sito a parte,
  // servito da nginx sullo stesso indirizzo: niente cache dell'IDE.
  if (url.pathname === "/manuale" || url.pathname.startsWith("/manuale/") || url.pathname === "/robots.txt") return;
  event.respondWith(
    fetch(event.request)
      .then((response) => {
        // Cache successful GET responses for static assets
        if (event.request.method === "GET" && response.status === 200) {
          const clone = response.clone();
          caches.open(CACHE).then((cache) => cache.put(event.request, clone));
        }
        return response;
      })
      .catch(() => caches.match(event.request))
  );
});
