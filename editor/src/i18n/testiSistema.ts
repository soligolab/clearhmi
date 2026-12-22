// Il testo di sistema del viewer web: le parole che il MOTORE scrive dentro la
// pagina — intestazioni di colonna, «sì»/«no», «N/D», «altro» — nella lingua dei
// **contenuti**, non dell'IDE.
//
// Fino al 18-09-2026 queste otto parole stavano in `it.json`/`en.json` sotto
// `viewerChrome.*` e passavano da `t()`: due lingue sole, e la lingua
// **dell'interfaccia**. Il pannello LVGL le aveva in cinque lingue e seguiva la
// lingua dei contenuti. Un operatore tedesco, con lo stesso progetto, leggeva
// «Zeit» sul vetro e «Time» nel browser.
//
// La tabella qui sotto è scritta nel modulo e non importata da un JSON: Vite non
// serve file fuori da `src/` e il bundle si porterebbe dentro un file di test.
// Ma **non è la fonte**: la fonte è `tests/fixtures/testi-sistema.json`, che il
// test `tests/testiSistema.test.ts` confronta parola per parola con questa
// tabella e che il test Rust di `hmi-core::testi_sistema` confronta con quella.
// La guardia `scripts/check_testi_sistema.sh` lo fa senza eseguire niente.
//
// La shell del viewer (login, header, RuntimeView) NON passa da qui: è
// interfaccia, asse dell'IDE. Su LVGL non esiste una shell, quindi non c'è
// parità da tenere — lo schermo web può mostrare header in inglese e tabella in
// tedesco, ed è voluto.

export type VoceSistema =
  | "ora" | "allarme" | "confermato" | "si" | "no"
  | "messaggio" | "severita" | "tag" | "valore" | "attivato"
  | "dati" | "unita" | "altro" | "nd"
  | "allarme_attivo" | "escalation_non_riconosciuta" | "allarme_rientrato"
  // The «suppressed by design» notification (decision 4 of 18-12-2026).
  | "allarme_soppresso" | "inibito_da"
  | "stato" | "attivo" | "da_confermare" | "chiuso" | "interrotto" | "suppressed" | "shelved"
  // L'avviso di aggiornamento sullo schermo del pannello (29-09-2026): le
  // uniche voci con un segnaposto, `{a}` e `{da}` — vedi `testoSistemaCon`.
  | "agg_titolo"
  | "agg_da"
  | "agg_novita"
  | "agg_aggiorna"
  | "agg_piu_tardi"
  | "agg_serve_admin"
  | "cmd_serve_accesso"
  | "agg_ignora"
  | "agg_in_corso"
  | "agg_in_avvio"
  | "allarmi"
  | "nessun_allarme_attivo"
  | "velocita"
  | "guasto"
  | "dati_in_ritardo"
  | "esito_titolo_ok"
  | "esito_titolo_ko"
  | "esito_versioni"
  | "esito_spiega"
  | "esito_chiudi"
  // I bottoni della Finestra di avviso nel viewer (F3, 05-11-2026): nella
  // lingua dei contenuti, come il resto dello schermo dell'impianto.
  | "annulla"
  | "conferma"
  // Il trend senza dati (30-09-2026): lo scrive il motore dentro il grafico.
  // «Attuale:» nel setpoint (22-10-2026): era in `viewer.currentValue`, due
  // lingue e la lingua dell'IDE.
  | "sp_attuale"
  | "trend_nessun_tag"
  | "trend_in_attesa"
  // A trace whose live quality is Bad (test of the rc.29, 23-11-2026): before,
  // a Bad tag was drawn as a valid flat line.
  | "trend_bad_quality"
  // La configurazione del servizio da aggiornare (02-10-2026): `{da}`, `{a}`.
  | "quadlet_titolo"
  | "quadlet_spiega"
  | "conf_titolo"
  | "conf_spiega"
  | "conf_dati"
  | "conf_pulisci"
  | "conf_dopo_riavvio"
  | "conf_ritorna"
  | "conf_ritorna_sicuro"
  | "conf_annulla"
  | "conf_accedi"
  | "conf_utente"
  | "conf_password"
  | "accesso_lento"
  | "accesso_senza_risposta"
  // Il viewer aperto mentre il runtime non risponde (10-11-2026): al posto di
  // «No active project», che non era vero.
  | "pannello_in_riavvio"
  // The password change on the LVGL panel (18-11-2026, CRA D17): the web viewer
  // has its own page; here only for the parity with the shared table.
  | "password_change_title"
  | "password_new"
  | "password_repeat"
  | "password_change"
  | "password_later"
  | "password_mismatch"
  | "password_too_short"
  | "password_factory"
  | "password_session_lost"
  | "keypad_invalid"
  | "keypad_below_min"
  | "keypad_above_max"
  // The role of who is signed in, for `{{user.role}}` (22-11-2026).
  | "role_viewer" | "role_operator" | "role_supervisor" | "role_admin"
  // The time-weighted mean under the value of a `kpi_tile` (29-11-2026).
  | "kpi_mean"
  // The object «Energy» (`energy_view`, 06-12-2026).
  | "energy_day"
  | "energy_month"
  | "energy_year"
  | "energy_today"
  | "energy_consumption"
  | "energy_import"
  | "energy_export"
  | "energy_production"
  | "energy_self_consumption"
  | "energy_self_sufficiency"
  | "energy_unattributed"
  | "energy_grid"
  | "energy_storage"
  | "energy_house"
  | "energy_previous"
  | "energy_none"
  | "energy_charge"
  | "energy_discharge"
  | "nav_back";

export const LINGUE_SISTEMA = ["it", "de", "fr", "es", "en"] as const;
export type LinguaSistema = (typeof LINGUE_SISTEMA)[number];

/** Le lingue non elencate ripiegano sull'inglese, non sull'italiano. */
export const RIPIEGO: LinguaSistema = "en";

export const TESTI_SISTEMA: Record<VoceSistema, Record<LinguaSistema, string>> = {
  ora:        { it: "Ora",       de: "Zeit",        fr: "Heure",     es: "Hora",      en: "Time" },
  allarme:    { it: "Allarme",   de: "Alarm",       fr: "Alarme",    es: "Alarma",    en: "Alarm" },
  confermato: { it: "Conf.",     de: "Best.",       fr: "Acq.",      es: "Conf.",     en: "Ack" },
  si:         { it: "sì",        de: "ja",          fr: "oui",       es: "sí",        en: "yes" },
  no:         { it: "no",        de: "nein",        fr: "non",       es: "no",        en: "no" },
  messaggio:  { it: "Messaggio", de: "Meldung",     fr: "Message",   es: "Mensaje",   en: "Message" },
  severita:   { it: "Severità",  de: "Schweregrad", fr: "Gravité",   es: "Severidad", en: "Severity" },
  tag:        { it: "Tag",       de: "Tag",         fr: "Tag",       es: "Tag",       en: "Tag" },
  valore:     { it: "Valore",    de: "Wert",        fr: "Valeur",    es: "Valor",     en: "Value" },
  attivato:   { it: "Attivato",  de: "Ausgelöst",   fr: "Déclenché", es: "Activado",  en: "Triggered" },
  dati:       { it: "Dati",      de: "Daten",       fr: "Données",   es: "Datos",     en: "Data" },
  unita:      { it: "U.M.",      de: "Einh.",       fr: "Unité",     es: "Unidad",    en: "Unit" },
  altro:      { it: "altro",     de: "andere",      fr: "autres",    es: "otros",     en: "other" },
  nd:         { it: "N/D",       de: "k. A.",       fr: "N/D",       es: "N/D",       en: "N/A" },
  stato: { it: "Stato", de: "Status", fr: "État", es: "Estado", en: "State" },
  attivo: { it: "Attivo", de: "Aktiv", fr: "Actif", es: "Activo", en: "Active" },
  da_confermare: { it: "Da conf.", de: "Offen", fr: "À acq.", es: "Por conf.", en: "To ack" },
  chiuso: { it: "Chiuso", de: "Beendet", fr: "Clos", es: "Cerrado", en: "Closed" },
  interrotto: { it: "Interr.", de: "Abgebr.", fr: "Interr.", es: "Interr.", en: "Interr." },
  suppressed: { it: "Soppr.", de: "Unterdr.", fr: "Suppr.", es: "Supr.", en: "Suppr." },
  // The row closed by a shelve of the operator (ISA-18.2, 18-12-2026).
  shelved: { it: "Silenz.", de: "Zurückg.", fr: "Masqué", es: "Silenc.", en: "Shelved" },
  agg_titolo: {
    it: "Versione {a} disponibile",
    de: "Version {a} verfügbar",
    fr: "Version {a} disponible",
    es: "Versión {a} disponible",
    en: "Version {a} available",
  },
  agg_da: {
    it: "Questo pannello gira la {da}.",
    de: "Dieses Panel läuft mit {da}.",
    fr: "Ce panneau exécute la {da}.",
    es: "Este panel ejecuta la {da}.",
    en: "This panel runs {da}.",
  },
  agg_novita: { it: "Novità", de: "Neuerungen", fr: "Nouveautés", es: "Novedades", en: "What's new" },
  agg_aggiorna: { it: "Aggiorna ora", de: "Jetzt aktualisieren", fr: "Mettre à jour", es: "Actualizar ahora", en: "Update now" },
  agg_piu_tardi: { it: "Più tardi", de: "Später", fr: "Plus tard", es: "Más tarde", en: "Later" },
  agg_serve_admin: { it: "Per aggiornare serve un amministratore del pannello.", de: "Zum Aktualisieren wird ein Administrator des Panels benötigt.", fr: "La mise à jour nécessite un administrateur du panneau.", es: "Para actualizar se necesita un administrador del panel.", en: "Updating needs a panel administrator." },
  cmd_serve_accesso: { it: "Per questo comando serve accedere con un utente autorizzato.", de: "Für diesen Befehl ist eine Anmeldung mit einem berechtigten Benutzer erforderlich.", fr: "Cette commande nécessite une connexion avec un utilisateur autorisé.", es: "Para este comando hay que acceder con un usuario autorizado.", en: "This command needs a login with an authorized user." },
  agg_ignora: {
    it: "Ignora questa versione",
    de: "Diese Version überspringen",
    fr: "Ignorer cette version",
    es: "Omitir esta versión",
    en: "Skip this version",
  },
  agg_in_corso: {
    it: "Aggiornamento avviato…",
    de: "Aktualisierung gestartet…",
    fr: "Mise à jour lancée…",
    es: "Actualización iniciada…",
    en: "Update started…",
  },
  agg_in_avvio: {
    it: "Aggiornamento in avvio…",
    de: "Aktualisierung wird gestartet…",
    fr: "Démarrage de la mise à jour…",
    es: "Iniciando la actualización…",
    en: "Starting the update…",
  },
  allarmi: {
    it: "Allarmi",
    de: "Alarme",
    fr: "Alarmes",
    es: "Alarmas",
    en: "Alarms",
  },
  nessun_allarme_attivo: {
    it: "Nessun allarme attivo",
    de: "Keine aktiven Alarme",
    fr: "Aucune alarme active",
    es: "Ninguna alarma activa",
    en: "No active alarms",
  },
  velocita: {
    it: "Velocità",
    de: "Drehzahl",
    fr: "Vitesse",
    es: "Velocidad",
    en: "Speed",
  },
  guasto: {
    it: "Guasto",
    de: "Störung",
    fr: "Défaut",
    es: "Avería",
    en: "Fault",
  },
  dati_in_ritardo: {
    it: "Dati in ritardo di {n} s",
    de: "Daten um {n} s verzögert",
    fr: "Données en retard de {n} s",
    es: "Datos con {n} s de retraso",
    en: "Data delayed by {n} s",
  },
  esito_titolo_ok: {
    it: "Aggiornamento completato",
    de: "Aktualisierung abgeschlossen",
    fr: "Mise à jour terminée",
    es: "Actualización completada",
    en: "Update completed",
  },
  esito_titolo_ko: {
    it: "Aggiornamento non riuscito",
    de: "Aktualisierung fehlgeschlagen",
    fr: "Échec de la mise à jour",
    es: "Error en la actualización",
    en: "Update failed",
  },
  esito_versioni: {
    it: "Il pannello è passato dalla {da} alla {a}.",
    de: "Das Panel ist von {da} auf {a} gewechselt.",
    fr: "Le panneau est passé de la {da} à la {a}.",
    es: "El panel ha pasado de la {da} a la {a}.",
    en: "The panel went from {da} to {a}.",
  },
  esito_spiega: {
    it: "Il pannello ha provato a passare alla {a}: la versione nuova non è partita bene, ed è tornato da solo alla {da}. Non c'è niente da fare qui: se ne occupa chi gestisce il pannello.",
    de: "Das Panel hat versucht, auf {a} zu wechseln: die neue Version ist nicht richtig gestartet, und es ist von selbst auf {da} zurückgekehrt. Hier ist nichts zu tun: darum kümmert sich, wer das Panel verwaltet.",
    fr: "Le panneau a tenté de passer à la {a} : la nouvelle version n'a pas démarré correctement, et il est revenu tout seul à la {da}. Rien à faire ici : la personne qui gère le panneau s'en occupe.",
    es: "El panel intentó pasar a la {a}: la versión nueva no arrancó bien, y volvió solo a la {da}. Aquí no hay nada que hacer: se encarga quien gestiona el panel.",
    en: "The panel tried to move to {a}: the new version did not start properly, and it went back to {da} by itself. Nothing to do here: whoever manages the panel will take care of it.",
  },
  esito_chiudi: { it: "Chiudi", de: "Schließen", fr: "Fermer", es: "Cerrar", en: "Close" },
  annulla: { it: "Annulla", de: "Abbrechen", fr: "Annuler", es: "Cancelar", en: "Cancel" },
  conferma: { it: "Conferma", de: "Bestätigen", fr: "Confirmer", es: "Confirmar", en: "Confirm" },
  sp_attuale: { it: "Attuale:", de: "Aktuell:", fr: "Actuel :", es: "Actual:", en: "Current:" },
  trend_nessun_tag: { it: "Tag non configurato", de: "Kein Tag konfiguriert", fr: "Aucun tag configuré", es: "Tag no configurado", en: "No tag configured" },
  trend_in_attesa: { it: "In attesa di campioni…", de: "Warte auf Messwerte…", fr: "En attente d'échantillons…", es: "Esperando muestras…", en: "Waiting for samples…" },
  trend_bad_quality: { it: "Dato non valido", de: "Ungültige Daten", fr: "Donnée non valide", es: "Dato no válido", en: "Invalid data" },
  quadlet_titolo: { it: "Configurazione del servizio da aggiornare", de: "Dienstkonfiguration aktualisieren", fr: "Configuration du service à mettre à jour", es: "Configuración del servicio por actualizar", en: "Service configuration needs updating" },
  quadlet_spiega: { it: "Il pannello ha la configurazione {da}, questa versione vuole la {a}. Aggiornandola il pannello si riavvia.", de: "Das Panel hat die Konfiguration {da}, diese Version erwartet {a}. Beim Aktualisieren startet das Panel neu.", fr: "Le panneau a la configuration {da}, cette version attend la {a}. La mise à jour redémarre le panneau.", es: "El panel tiene la configuración {da}, esta versión espera la {a}. Al actualizarla, el panel se reinicia.", en: "The panel has configuration {da}, this version expects {a}. Updating it restarts the panel." },
  conf_titolo: { it: "Confermare l'aggiornamento?", de: "Aktualisierung bestätigen?", fr: "Confirmer la mise à jour ?", es: "¿Confirmar la actualización?", en: "Confirm the update?" },
  conf_spiega: { it: "Il pannello ora gira con la {a}. Finché non confermi, la {da} resta sul pannello e ci si può tornare.", de: "Das Panel läuft jetzt mit {a}. Bis zur Bestätigung bleibt {da} auf dem Panel und man kann zurückkehren.", fr: "Le panneau tourne maintenant avec la {a}. Tant que vous ne confirmez pas, la {da} reste sur le panneau et on peut y revenir.", es: "El panel funciona ahora con la {a}. Hasta que confirmes, la {da} sigue en el panel y se puede volver a ella.", en: "The panel now runs {a}. Until you confirm, {da} stays on the panel and you can go back to it." },
  conf_dati: { it: "Tornando indietro si riprendono anche i dati di prima dell'aggiornamento: quelli scritti dopo si perdono.", de: "Beim Zurückkehren werden auch die Daten von vor der Aktualisierung wiederhergestellt: später geschriebene gehen verloren.", fr: "En revenant, les données d'avant la mise à jour sont aussi restaurées : celles écrites après sont perdues.", es: "Al volver también se recuperan los datos de antes de la actualización: los escritos después se pierden.", en: "Going back also restores the data from before the update: anything written since is lost." },
  conf_pulisci: { it: "Conferma e pulisci", de: "Bestätigen und aufräumen", fr: "Confirmer et nettoyer", es: "Confirmar y limpiar", en: "Confirm and clean up" },
  conf_dopo_riavvio: { it: "Conferma dopo il riavvio", de: "Nach dem Neustart bestätigen", fr: "Confirmer après le redémarrage", es: "Confirmar tras el reinicio", en: "Confirm after restart" },
  conf_ritorna: { it: "Torna alla {da}", de: "Zurück zu {da}", fr: "Revenir à la {da}", es: "Volver a la {da}", en: "Go back to {da}" },
  conf_ritorna_sicuro: { it: "Tornare davvero alla {da}? Il pannello si riavvia.", de: "Wirklich zu {da} zurückkehren? Das Panel startet neu.", fr: "Revenir vraiment à la {da} ? Le panneau redémarre.", es: "¿Volver realmente a la {da}? El panel se reinicia.", en: "Really go back to {da}? The panel restarts." },
  conf_annulla: { it: "Annulla", de: "Abbrechen", fr: "Annuler", es: "Cancelar", en: "Cancel" },
  conf_accedi: { it: "Accedi", de: "Anmelden", fr: "Se connecter", es: "Acceder", en: "Log in" },
  conf_utente: { it: "Utente", de: "Benutzer", fr: "Utilisateur", es: "Usuario", en: "User" },
  conf_password: { it: "Password", de: "Passwort", fr: "Mot de passe", es: "Contraseña", en: "Password" },
  // Le attese del login sul pannello LVGL (09-11-2026). Il login del viewer web
  // ha le sue (`login.rispondeLentamente` in it/en.json), come il resto della
  // sua schermata d'accesso.
  accesso_lento: {
    it: "Il pannello risponde lentamente…",
    de: "Das Panel antwortet langsam…",
    fr: "Le panneau répond lentement…",
    es: "El panel responde lentamente…",
    en: "The panel is responding slowly…",
  },
  accesso_senza_risposta: {
    it: "Nessuna risposta, riprova",
    de: "Keine Antwort, bitte erneut versuchen",
    fr: "Pas de réponse, réessayez",
    es: "Sin respuesta, inténtalo de nuevo",
    en: "No response, try again",
  },
  pannello_in_riavvio: {
    it: "Il pannello si sta riavviando, riprovo…",
    de: "Das Panel startet neu, neuer Versuch…",
    fr: "Le panneau redémarre, nouvelle tentative…",
    es: "El panel se está reiniciando, reintentando…",
    en: "The panel is restarting, retrying…",
  },
  password_change_title: {
    it: "Cambia la password per continuare",
    de: "Ändern Sie das Passwort, um fortzufahren",
    fr: "Changez le mot de passe pour continuer",
    es: "Cambia la contraseña para continuar",
    en: "Change your password to continue",
  },
  password_new: {
    it: "Nuova password",
    de: "Neues Passwort",
    fr: "Nouveau mot de passe",
    es: "Nueva contraseña",
    en: "New password",
  },
  password_repeat: {
    it: "Ripeti la password",
    de: "Passwort wiederholen",
    fr: "Répétez le mot de passe",
    es: "Repite la contraseña",
    en: "Repeat the password",
  },
  password_change: {
    it: "Cambia",
    de: "Ändern",
    fr: "Changer",
    es: "Cambiar",
    en: "Change",
  },
  password_later: {
    it: "Più tardi",
    de: "Später",
    fr: "Plus tard",
    es: "Más tarde",
    en: "Later",
  },
  password_mismatch: {
    it: "Le due password non coincidono",
    de: "Die beiden Passwörter stimmen nicht überein",
    fr: "Les deux mots de passe ne correspondent pas",
    es: "Las dos contraseñas no coinciden",
    en: "The two passwords do not match",
  },
  password_too_short: {
    it: "La password deve avere almeno 4 caratteri",
    de: "Das Passwort muss mindestens 4 Zeichen haben",
    fr: "Le mot de passe doit avoir au moins 4 caractères",
    es: "La contraseña debe tener al menos 4 caracteres",
    en: "The password must have at least 4 characters",
  },
  password_factory: {
    it: "La password di fabbrica va cambiata adesso",
    de: "Das Werkspasswort muss jetzt geändert werden",
    fr: "Le mot de passe d'usine doit être changé maintenant",
    es: "La contraseña de fábrica debe cambiarse ahora",
    en: "The factory password must be changed now",
  },
  password_session_lost: {
    it: "La sessione è finita: accedi di nuovo",
    de: "Die Sitzung ist abgelaufen: bitte erneut anmelden",
    fr: "La session est terminée : reconnectez-vous",
    es: "La sesión ha terminado: accede de nuevo",
    en: "The session ended: log in again",
  },
  keypad_invalid: {
    it: "Valore non valido",
    de: "Ungültiger Wert",
    fr: "Valeur non valide",
    es: "Valor no válido",
    en: "Invalid value",
  },
  keypad_below_min: {
    it: "Sotto il minimo ({min})",
    de: "Unter dem Minimum ({min})",
    fr: "Sous le minimum ({min})",
    es: "Por debajo del mínimo ({min})",
    en: "Below the minimum ({min})",
  },
  keypad_above_max: {
    it: "Sopra il massimo ({max})",
    de: "Über dem Maximum ({max})",
    fr: "Au-dessus du maximum ({max})",
    es: "Por encima del máximo ({max})",
    en: "Above the maximum ({max})",
  },
  role_viewer: { it: "Visualizzatore", de: "Betrachter", fr: "Observateur", es: "Observador", en: "Viewer" },
  role_operator: { it: "Operatore", de: "Bediener", fr: "Opérateur", es: "Operador", en: "Operator" },
  role_supervisor: { it: "Supervisore", de: "Supervisor", fr: "Superviseur", es: "Supervisor", en: "Supervisor" },
  role_admin: { it: "Amministratore", de: "Administrator", fr: "Administrateur", es: "Administrador", en: "Administrator" },
  kpi_mean: { it: "media", de: "Mittel", fr: "moy.", es: "media", en: "avg" },
  energy_day: { it: "Giorno", de: "Tag", fr: "Jour", es: "Día", en: "Day" },
  energy_month: { it: "Mese", de: "Monat", fr: "Mois", es: "Mes", en: "Month" },
  energy_year: { it: "Anno", de: "Jahr", fr: "Année", es: "Año", en: "Year" },
  energy_today: { it: "Oggi", de: "Heute", fr: "Aujourd'hui", es: "Hoy", en: "Today" },
  energy_consumption: { it: "Consumo", de: "Verbrauch", fr: "Consommation", es: "Consumo", en: "Consumption" },
  energy_import: { it: "Prelievo", de: "Bezug", fr: "Soutirage", es: "Importación", en: "Import" },
  energy_export: { it: "Immissione", de: "Einspeisung", fr: "Injection", es: "Exportación", en: "Export" },
  energy_production: { it: "Produzione", de: "Erzeugung", fr: "Production", es: "Producción", en: "Production" },
  energy_self_consumption: { it: "Autoconsumo", de: "Eigenverbrauch", fr: "Autoconsommation", es: "Autoconsumo", en: "Self-consumption" },
  energy_self_sufficiency: { it: "Autosufficienza", de: "Autarkie", fr: "Autonomie", es: "Autosuficiencia", en: "Self-sufficiency" },
  energy_unattributed: { it: "Non attribuito", de: "Nicht zugeordnet", fr: "Non attribué", es: "No asignado", en: "Not attributed" },
  energy_grid: { it: "Rete", de: "Netz", fr: "Réseau", es: "Red", en: "Grid" },
  energy_storage: { it: "Batteria", de: "Speicher", fr: "Batterie", es: "Batería", en: "Battery" },
  energy_house: { it: "Casa", de: "Haus", fr: "Maison", es: "Casa", en: "House" },
  energy_previous: { it: "Periodo prima", de: "Vorperiode", fr: "Période précédente", es: "Periodo anterior", en: "Previous period" },
  energy_none: { it: "Nessun dato di energia", de: "Keine Energiedaten", fr: "Aucune donnée d'énergie", es: "Sin datos de energía", en: "No energy data" },
  energy_charge: { it: "Carica", de: "Laden", fr: "Charge", es: "Carga", en: "Charge" },
  energy_discharge: { it: "Scarica", de: "Entladen", fr: "Décharge", es: "Descarga", en: "Discharge" },
  nav_back: { it: "‹ Indietro", de: "‹ Zurück", fr: "‹ Retour", es: "‹ Atrás", en: "‹ Back" },
  allarme_attivo: {
    it: "🔴 ALLARME ATTIVO", de: "🔴 ALARM AKTIV", fr: "🔴 ALARME ACTIVE", es: "🔴 ALARMA ACTIVA", en: "🔴 ALARM ACTIVE",
  },
  escalation_non_riconosciuta: {
    it: "⏫ ESCALATION: allarme non riconosciuto",
    de: "⏫ ESKALATION: Alarm nicht quittiert",
    fr: "⏫ ESCALADE : alarme non acquittée",
    es: "⏫ ESCALADO: alarma no reconocida",
    en: "⏫ ESCALATION: alarm not acknowledged",
  },
  allarme_rientrato: {
    it: "🟢 RIENTRATO: allarme tornato normale", de: "🟢 ZURÜCKGEKEHRT: Alarm wieder normal", fr: "🟢 RETOUR : alarme revenue à la normale", es: "🟢 NORMALIZADA: alarma de vuelta a la normalidad", en: "🟢 CLEARED: alarm back to normal",
  },
  allarme_soppresso: {
    it: "⚪ SOPPRESSO PER PROGETTO: allarme inibito",
    de: "⚪ UNTERDRÜCKT: Alarm gesperrt",
    fr: "⚪ SUPPRIMÉE : alarme inhibée",
    es: "⚪ SUPRIMIDA: alarma inhibida",
    en: "⚪ SUPPRESSED BY DESIGN: alarm inhibited",
  },
  inibito_da: { it: "Inibito da", de: "Gesperrt durch", fr: "Inhibée par", es: "Inhibida por", en: "Inhibited by" },
};

function eLinguaSistema(l: string): l is LinguaSistema {
  return (LINGUE_SISTEMA as readonly string[]).includes(l);
}

/** La parola `voce` nella `lingua` dei contenuti; per una lingua non elencata,
 *  l'inglese. Mai una stringa vuota: un'intestazione vuota non si distingue da
 *  una colonna rotta. */
export function testoSistema(voce: VoceSistema, lingua: string): string {
  const l = eLinguaSistema(lingua) ? lingua : RIPIEGO;
  return TESTI_SISTEMA[voce][l];
}

/** La stessa frase con i segnaposto sostituiti: `{a}`, `{da}`.
 *
 *  Le frasi dell'avviso di aggiornamento sono le prime voci non atomiche della
 *  tabella. La sostituzione è letterale, come `testo_con` in Rust: due
 *  segnaposto in undici frasi non giustificano un motore di template, e tenere
 *  le due copie identiche è la condizione perché la guardia le sappia
 *  confrontare. Nota la forma `{nome}` e non `{{nome}}`: queste frasi non
 *  passano più da i18next.
 */
export function testoSistemaCon(
  voce: VoceSistema,
  lingua: string,
  valori: Record<string, string>,
): string {
  let s: string = testoSistema(voce, lingua);
  for (const [nome, v] of Object.entries(valori)) s = s.split(`{${nome}}`).join(v);
  return s;
}

/** La parola di sistema per **nome**, se esiste: è il `{{sys:nome}}` dei
 *  faceplate di sistema (12-11-2026), che `resolveMsg` risolve qui e non nella
 *  tabella del progetto. `null` per un nome che la tabella non ha. */
export function testoSistemaPerNome(nome: string, lingua: string): string | null {
  return nome in TESTI_SISTEMA ? testoSistema(nome as VoceSistema, lingua) : null;
}
