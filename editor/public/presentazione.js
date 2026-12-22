// The presentation page of the cloud (07-12-2026). A separate file because the
// server allows scripts only from its own origin (`script-src 'self'`).
//
// 1. An old link to the root with `#pair=…` (the QR code of a panel) goes on
//    to the IDE, which reads it.
// 2. The texts are English in the HTML. The Italian ones are in `data-it`.
//    The language is the saved one, or the one of the browser.
// 3. Whoever has a session already sees «Open your projects» instead of «Log in».
// 4. The links to /privacy and /condizioni (`.link-legali`) go away where the
//    gateway does not serve those texts (decision of 18-12-2026). The page asks
//    `/api/identita/stato`, the same state the login screen reads. Only an
//    explicit `testi_legali: false` hides them: without the answer, the links
//    stay (they are only links).
(function () {
  "use strict";

  if (location.hash.indexOf("#pair=") === 0) {
    location.replace("/login" + location.hash);
    return;
  }

  var CHIAVE = "hmi.presentazione.lingua";
  // Before 2.29 the key was sws.*: read it when the new one is missing (step B4, until 2.30).
  var CHIAVE_PRIMA = "sws.presentazione.lingua";
  var lingua = "en";
  try {
    var salvata = localStorage.getItem(CHIAVE) || localStorage.getItem(CHIAVE_PRIMA);
    lingua = salvata === "it" || salvata === "en"
      ? salvata
      : ((navigator.language || "en").toLowerCase().indexOf("it") === 0 ? "it" : "en");
  } catch (e) { /* private window: the browser language is enough */ }

  var nodi = Array.prototype.slice.call(document.querySelectorAll("[data-it]"));
  nodi.forEach(function (n) { n.setAttribute("data-en", n.textContent); });

  var haSessione = false;
  try { haSessione = !!(localStorage.getItem("hmi.auth") || localStorage.getItem("sws.auth")); } catch (e) { /* none */ }

  function applica() {
    document.documentElement.lang = lingua;
    nodi.forEach(function (n) { n.textContent = n.getAttribute(lingua === "it" ? "data-it" : "data-en"); });
    if (haSessione) {
      ["accedi", "accedi2", "accedi3"].forEach(function (id) {
        var el = document.getElementById(id);
        if (el) el.textContent = lingua === "it" ? "Apri i tuoi progetti" : "Open your projects";
      });
    }
    var l = document.getElementById("lingua");
    if (l) l.textContent = lingua === "it" ? "EN" : "IT";
  }

  document.getElementById("lingua").addEventListener("click", function () {
    lingua = lingua === "it" ? "en" : "it";
    try { localStorage.setItem(CHIAVE, lingua); } catch (e) { /* nothing to save */ }
    applica();
  });

  var ind = document.getElementById("indirizzo");
  if (ind) ind.textContent = location.origin + "/login";

  applica();

  function nascondiLinkLegali() {
    Array.prototype.forEach.call(document.querySelectorAll(".link-legali"), function (n) {
      n.hidden = true;
    });
  }

  if (typeof fetch === "function") {
    try {
      fetch("/api/identita/stato", { headers: { Accept: "application/json" }, cache: "no-store" })
        .then(function (r) { return r.ok ? r.json() : null; })
        .then(function (st) { if (st && st.testi_legali === false) nascondiLinkLegali(); })
        .catch(function () { /* no answer: the links stay */ });
    } catch (e) { /* no answer: the links stay */ }
  }
})();
