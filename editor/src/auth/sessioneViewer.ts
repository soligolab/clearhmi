// Quale token tiene il viewer all'apertura della pagina (15-10-2026).
//
// Fino a questa data `RuntimeViewer` chiamava `whoami()` e metteva **sempre**
// il sentinella `"no-auth"`, anche con una sessione vera salvata. Il commento
// diceva che la chiamata era «innocua»: non lo era. Un operatore che aveva
// fatto login e ricaricava la pagina perdeva la sessione, e su un pannello
// abbinato ogni sua scrittura tornava «forbidden: Operator+ required». Trovato
// collaudando il simbolo che comanda sul TC620. È la stessa correzione fatta in
// `App.tsx` il 06-10-2026 per l'IDE: un token vero che funziona si tiene.

/** `tokenSalvato` è quello dello store (o `null`); `utente` è il nome che
 *  `whoami` ha risposto con quel token — vuoto per un anonimo. `dalCloud`:
 *  `whoami` ha risposto con l'utente cloud dello schermo remoto (fase L2 del
 *  link remoto, 18-12-2026). */
export function tokenDelViewer(tokenSalvato: string | null, utente: string, dalCloud = false): string {
  const vero = !!tokenSalvato && tokenSalvato !== "no-auth";
  // Con un token vero, un nome nella risposta vuol dire che il server l'ha
  // riconosciuto. Un anonimo invece vuol dire scaduto: si torna al sentinella.
  // Nello schermo remoto il nome può essere quello dell'utente cloud
  // (`cloud:<nome>`): allora il token salvato non è valso, e non si manda più.
  return vero && utente && !dalCloud ? tokenSalvato : "no-auth";
}

/** Who carries the session of the remote screen (phase D7 of 18-12-2026).
 *
 *  On `/screen/<panel>/` the viewer may hold only the `"no-auth"` sentinel
 *  while `whoami` answers a name: the gateway puts the session of a panel
 *  user who signed in on the page of the link into every request, or says
 *  who the cloud user is. That user **is** in, with that role: the operator
 *  sections must say so, not «not signed in». `token` is the one the viewer
 *  keeps (`tokenDelViewer`), `prefisso` the remote screen's (`prefissoSchermo`,
 *  empty elsewhere). */
export function sessioneDalGateway(
  token: string,
  utente: string,
  dalCloud: boolean,
  prefisso: string,
): "pannello" | "cloud" | null {
  if (!prefisso || !utente || token !== "no-auth") return null;
  return dalCloud ? "cloud" : "pannello";
}
