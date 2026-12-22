# Ruolo di questo template

**La demo del PLX800** (dal 09-12-2026, prima era il banco di prova della sola sorgente `plx800_io`): il modulo I/O di
un Pixsys PLX800, il PLC LogicLab dello stesso dispositivo, le pagine di sistema del pannello e le alimentazioni della
scheda in V, su un monitor **1920×1080**. Viene dal progetto del cloud `PLX800_Orizzontale` (decisioni del maintainer
del 30-11-2026 e del 09-12-2026, «tutta la demo»).

| | |
|---|---|
| **Risorsa** | un PLX800: il modulo I/O (`/dev/shm/qmb800_registers`), LLExec con il plugin `LLXPlugin_SwsBridge`, il sistema |
| **Caso d'uso** | chi monta un PLX800 in macchina, con un monitor Full HD |

## Le pagine

- **Modulo I/O** (`io_page1`, la pagina iniziale): ingressi, DIP, uscite, LED A1, temperatura e tensioni della scheda.
- **Alimentazioni e temperatura** (`io_power`): i trend delle alimentazioni (0-30 V), della SuperCap (0-6 V) e della
  temperatura della scheda, e sei riquadri KPI. Le tensioni in V sono tag calcolati dai mV del modulo.
- **Sistema** (`si_main`): CPU, RAM, temperatura e disco, due trend, i KPI, il banner degli allarmi e cinque pulsanti
  verso le finestre (CPU per core, temperature, memoria e disco, rete, dispositivo e lingua, 1080×810). Le metriche
  vengono dalla sorgente `host` con i nomi del PLX800.
- **LogicLab** (`plc_page`): le variabili di sistema del PLC.

Due eccezioni alle regole dei template, dichiarate in `check_templates.sh`: R1 (`R1_NATIVA`, 1920×1080) e R3
(`R3_PERMESSI`, 9 pagine).

## Il metro con cui giudicarlo

Il punto è **la sorgente dati**: come un punto del modulo diventa un tag, e come lo si comanda. La sorgente ha
`writes: true`, quindi ClearHMI prova a diventare l'**unico scrittore** del modulo: se un altro programma tiene il lock
(OpenPLC, le librerie di riferimento) resta in sola lettura; se qualcuno scrive senza lock (CODESYS, forse LogicLab),
ClearHMI se ne accorge e non ne cancella i comandi. Quando la sorgente si ferma, le uscite e il PWM tornano spenti e il LED
RUN torna al sistema; il PoE non si tocca.

Fuori da un PLX800 il modulo non c'è e i punti restano Bad. Sul PC si prova col simulatore del progetto di riferimento
(`qmb800_sim.py --loopback`, che rimanda OUT0..7 su IN0..7).

## La pagina «LogicLab» (01-12-2026, a 1920×1080 dal 09-12-2026)

La sorgente `logiclab` (id `plc`) legge dal PLC LogicLab dello stesso PLX800 le **variabili di sistema** che ogni
programma ha: l'orologio del PLC (`sysHours`, `sysMinutes`…, `sysYear`) e `sysTimer`. Serve il plugin
`LLXPlugin_SwsBridge` installato in LLExec (manuale, capitolo 06, «LogicLab»). Senza il plugin i punti restano Bad.
Per le variabili del proprio programma: nella sorgente, «Sfoglia le variabili del PLC».
Nel progetto del cloud la pagina mostra invece le variabili del programma di prova `TestVar`: nel template restano le
variabili di sistema, che ci sono con qualunque programma.
