# Font vendorizzati per il pannello LVGL

## `NotoEmoji-Regular.ttf`

Font emoji **monocromo/outline** (non "Noto Color Emoji", che LVGL/FreeType
non renderebbe — qui si disegnano contorni, non bitmap a colori). Usato come
`fallback` di DejaVu Sans in `../src/lvgl_font.rs` per far apparire le emoji
vere (U+1F300 e oltre) sul pannello fisico — T-71, 2026-09-16.

- **Fonte**: [github.com/google/fonts](https://github.com/google/fonts),
  `ofl/notoemoji/NotoEmoji[wght].ttf` (font variabile, asse `wght`).
- **Licenza**: SIL Open Font License 1.1 — testo completo in
  `NotoEmoji-OFL.txt`, scaricato dallo stesso percorso.
- **Non è un pacchetto apt** (a differenza di `fonts-dejavu-core`, installato
  via `apt-get` nel Containerfile): va vendorizzato e imbarcato a mano nel
  container LVGL, vedi `scripts/build_container.sh` e
  `deploy/container/Containerfile.aarch64`.

## I font dell'elenco (18-10-2026)

L'elenco dei font di SWS è `tests/fixtures/font.json`, uguale nel browser e sul pannello. Sans, Mono e Serif sono i
DejaVu di `fonts-dejavu-core`, già nell'immagine; qui ci sono solo quelli che apt non porta.

| File | Famiglia | Fonte | Licenza |
|---|---|---|---|
| `DSEG7Classic-Regular.ttf`, `DSEG7Classic-Bold.ttf` | `segmenti7` | [keshikan/DSEG](https://github.com/keshikan/DSEG) v0.46, `fonts-DSEG_v046.zip` | SIL OFL 1.1, `DSEG-LICENSE.txt` |
| `DSEG14Classic-Regular.ttf`, `DSEG14Classic-Bold.ttf` | `segmenti14` | come sopra | come sopra |
| `DotGothic16-Regular.ttf` | `matrice` | [google/fonts](https://github.com/google/fonts), `ofl/dotgothic16/` | SIL OFL 1.1, `DotGothic16-OFL.txt` |

DotGothic16 è **ridotto** ai caratteri latini, alla punteggiatura e ai simboli tecnici (da 2 MB a 125 KB) con
`pyftsubset`; l'originale porta migliaia di ideogrammi che un pannello non usa. Gli stessi intervalli Unicode valgono
per il `.woff2` del browser in `editor/public/fonts/`:

    U+0020-007E,U+00A0-00FF,U+0100-017F,U+0391-03C9,U+2010-205E,U+20A0-20CF,U+2100-214F,
    U+2190-21FF,U+2200-22FF,U+2300-23FF,U+2500-25FF,U+2600-26FF,U+2700-27BF

## Licenze e nomi riservati (17-12-2026)

La SIL OFL-1.1 chiede due cose. Ogni copia porta il suo testo di licenza (condizione 2). Una versione modificata
(ridotta o convertita) non usa un «Reserved Font Name» (condizione 3). Verifica del 17-12-2026:

| Font | Nome riservato | Conseguenza |
|---|---|---|
| DSEG7, DSEG14 | «DSEG» (`DSEG-LICENSE.txt`, riga 2) | Solo i file originali. Il browser usa questi stessi `.ttf`, non un woff2 ridotto |
| DotGothic16 | nessuno | La riduzione con `pyftsubset` va bene |
| Noto Emoji | nessuno | Va bene anche ridotto; oggi è l'originale |

Ogni font, qui e in `editor/public/fonts/`, ha accanto il suo testo. `scripts/check_font.sh` controlla:

- ogni font ha accanto il suo testo di licenza, qui e nel browser;
- un font con nome riservato è uguale byte per byte nel browser e qui (`cmp`);
- i testi OFL di IBM Plex (font dell'IDE, solo browser) ci sono, e la build li mette in `dist/assets/`, con l'hash nel nome.

Elenco completo dei font e delle licenze: `third-party/fonts.md`.
