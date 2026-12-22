//! Da dove arriva l'SVG di un oggetto, e come si tiene in memoria.
//!
//! Due sorgenti diverse finiscono nello stesso rasterizzatore
//! (`svg_raster`), e ognuna si risolve in modo suo:
//!
//! | sorgente | come si riconosce | dove sta l'SVG |
//! |---|---|---|
//! | simbolo *custom*   | `symbol_id` che inizia per `custom:` | dentro il progetto, spesso inline |
//! | widget `image`     | `type == "image"` con `src` | URL, relativo al runtime o assoluto |
//!
//! Fino al 13-09-2026 c'era una terza sorgente, *vendored* (una tabella
//! `symbol_id` → file statico), vuota da Q40. Dal 14-10-2026 non c'è più: ogni
//! simbolo che non è `custom:` viene dalla libreria (`simbolo_lib.rs`), anche gli
//! id builtin storici, che ne sono alias.

use std::collections::HashMap;

use crate::model::{CustomSymbol, SynopticObject};

/// Da dove prendere i byte dell'SVG di un oggetto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgSource {
    /// Da scaricare dal runtime (o da un host esterno, se `src` è assoluto).
    /// La stringa è la chiave della cache **e** l'URL da chiedere.
    Url(String),
    /// Già presente nel progetto, niente da scaricare.
    Inline(String),
}

/// Decide se un oggetto ha un SVG da rasterizzare, e quale.
///
/// `None` per tutto ciò che LVGL disegna già da sé: i builtin, e qualunque
/// oggetto che non sia un simbolo o un'immagine.
pub fn source_for(obj: &SynopticObject, custom: &[CustomSymbol]) -> Option<SvgSource> {
    match obj.obj_type.as_deref().unwrap_or("") {
        "symbol" => {
            let id = obj.symbol_id.as_deref()?;
            if let Some(rest) = id.strip_prefix("custom:") {
                let sym = custom.iter().find(|s| s.id == rest)?;
                // `svg` inline vince sull'URL: è la copia che viaggia col
                // progetto, quindi funziona anche su un pannello isolato,
                // mentre l'URL potrebbe puntare a una rete che lì non c'è.
                match sym.svg.as_deref() {
                    Some(svg) if !svg.trim().is_empty() => Some(SvgSource::Inline(svg.to_string())),
                    _ if !sym.url.trim().is_empty() => Some(SvgSource::Url(sym.url.clone())),
                    _ => None,
                }
            } else {
                // Tutto il resto è della libreria (`simbolo_lib.rs`).
                None
            }
        }
        // `lang_button`: la bandiera è lo sfondo del bottone. Il campo esisteva
        // dal T-40 ed era **dichiarato in `model.rs` e mai letto qui**: sul web
        // la bandiera si vedeva, sul pannello no — una divergenza silenziosa,
        // trovata preparando la Fase 5 del multilingua.
        //
        // Stessa regola dell'`image`: su questo motore si disegna solo un SVG
        // (Q16: nessun decoder raster compilato). Per una bandiera è anche il
        // formato giusto, perché resta nitida a qualunque misura.
        "lang_button" => {
            let src = obj.bg_image.as_deref()?.trim();
            if src.is_empty() || !src.to_ascii_lowercase().contains(".svg") {
                return None;
            }
            Some(SvgSource::Url(src.to_string()))
        }
        "image" => {
            let src = obj.src.as_deref()?.trim();
            // Un SVG, o dal 04-11-2026 anche un raster (png, jpg, gif, webp):
            // `render_svg_raster` lo avvolge in un SVG come fa lo sfondo di un
            // rettangolo. Prima un JPEG tornava `None` e restava il segnaposto:
            // le foto del template «Montagna» non si vedevano sul pannello né
            // nelle istantanee dell'assistente.
            let svg = src.to_ascii_lowercase().contains(".svg");
            if src.is_empty() || !(svg || tipo_raster(src).is_some()) {
                return None;
            }
            Some(SvgSource::Url(src.to_string()))
        }
        _ => None,
    }
}

/// Rende assoluto un URL relativo rispetto al runtime.
///
/// I percorsi dei simboli e delle immagini del catalogo sono relativi
/// (`/symbols/x.svg`): il viewer LVGL non ha una "pagina corrente" da cui
/// risolverli come farebbe un browser, quindi li si aggancia esplicitamente al
/// runtime da cui si è presa la pagina.
pub fn absolutize(base_url: &str, url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("data:") {
        return url.to_string();
    }
    format!(
        "{}/{}",
        base_url.trim_end_matches('/'),
        url.trim_start_matches('/')
    )
}

/// Gli SVG già scaricati, per URL assoluto.
///
/// È globale e non passata come parametro perché il rendering la consulta da
/// quattro punti di chiamata diversi (pagina, faceplate, griglia, figli), e
/// infilare due argomenti in più in tutti sarebbe stato molto rumore per uno
/// stato che è, di fatto, uno solo per processo. Sopravvive alla navigazione
/// fra pagine: tornare su una pagina già vista non riscarica niente.
static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Option<Vec<u8>>>>> =
    std::sync::OnceLock::new();

fn cache() -> &'static std::sync::Mutex<HashMap<String, Option<Vec<u8>>>> {
    CACHE.get_or_init(Default::default)
}

/// Svuota la cache. Da chiamare quando il progetto viene sostituito (D1): un
/// simbolo custom o un'immagine possono essere cambiati sotto lo stesso URL, e
/// una cache che non se ne accorge mostrerebbe il disegno vecchio su una
/// pagina nuova — il tipo di stranezza che si dà per colpa al pannello.
pub fn invalidate() {
    cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
    SFONDI.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *simboli().lock().unwrap_or_else(|e| e.into_inner()) = None;
    crate::simbolo_lib::invalida();
}

/// Page backgrounds already decoded, in LVGL's format (13-11-2026): on the
/// TY570 a 1024×600 JPEG took 1,6 s to download, decode, scale and convert at
/// every visit of its page. Key: url and requested size; value: bitmap size and
/// the buffer, shared with the canvas showing it. The last [`SFONDI_MAX`] only
/// (2,4 MB each at 1024×600): the RAM is counted. A deploy empties it.
type Sfondo = (String, (u32, u32), (u32, u32), std::sync::Arc<Vec<u8>>);
static SFONDI: std::sync::Mutex<Vec<Sfondo>> = std::sync::Mutex::new(Vec::new());
const SFONDI_MAX: usize = 2;

/// The decoded background of `url` at `w × h`, if seen: its size and buffer.
pub fn sfondo_in_cache(url: &str, w: u32, h: u32) -> Option<(u32, u32, std::sync::Arc<Vec<u8>>)> {
    let mut v = SFONDI.lock().unwrap_or_else(|e| e.into_inner());
    let i = v.iter().position(|(u, s, _, _)| u == url && *s == (w, h))?;
    let e = v.remove(i);
    let out = (e.2 .0, e.2 .1, e.3.clone());
    v.push(e); // most recent last
    Some(out)
}

/// Remembers a decoded background, dropping the oldest beyond [`SFONDI_MAX`].
pub fn metti_sfondo(url: &str, w: u32, h: u32, size: (u32, u32), buf: std::sync::Arc<Vec<u8>>) {
    let mut v = SFONDI.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|(u, s, _, _)| !(u == url && *s == (w, h)));
    v.push((url.to_string(), (w, h), size, buf));
    while v.len() > SFONDI_MAX {
        v.remove(0);
    }
}

/// I simboli custom del progetto, scaricati una volta sola.
///
/// Separati dalla cache degli SVG perché hanno un ciclo di vita diverso: gli
/// SVG si prendono per URL uno a uno, questi arrivano tutti insieme dal
/// progetto. `invalidate()` li butta entrambi.
static SIMBOLI: std::sync::OnceLock<std::sync::Mutex<Option<Vec<CustomSymbol>>>> =
    std::sync::OnceLock::new();

fn simboli() -> &'static std::sync::Mutex<Option<Vec<CustomSymbol>>> {
    SIMBOLI.get_or_init(Default::default)
}

/// Come `source_for`, ma i simboli custom se li procura da sé.
///
/// Il progetto si scarica solo se un oggetto è davvero un `custom:` — una
/// pagina di soli builtin non tocca la rete.
pub fn source_for_project(
    obj: &SynopticObject,
    base_url: &str,
    rt: &tokio::runtime::Handle,
) -> Option<SvgSource> {
    let serve_progetto = obj.obj_type.as_deref() == Some("symbol")
        && obj
            .symbol_id
            .as_deref()
            .is_some_and(|i| i.starts_with("custom:"));
    if !serve_progetto {
        return source_for(obj, &[]);
    }
    let mut guard = simboli().lock().unwrap_or_else(|e| e.into_inner());
    let elenco = guard.get_or_insert_with(|| fetch_custom_symbols(base_url, rt));
    source_for(obj, elenco)
}

/// The custom symbols of the project, from the same list `source_for_project`
/// keeps: downloaded once, the first time somebody asks. For the ports of
/// the ones drawn as free SVG (`simbolo_lib::manifest_for_pipe`).
pub fn custom_symbols(base_url: &str, rt: &tokio::runtime::Handle) -> Vec<CustomSymbol> {
    let mut guard = simboli().lock().unwrap_or_else(|e| e.into_inner());
    guard
        .get_or_insert_with(|| fetch_custom_symbols(base_url, rt))
        .clone()
}

/// Legge `custom_symbols` da `/api/project`.
///
/// Un fallimento non è fatale: si torna un elenco vuoto, i simboli custom
/// mostrano il segnaposto e il resto della pagina si disegna. Una pagina che
/// non compare perché un simbolo non si è scaricato sarebbe una reazione
/// sproporzionata.
fn fetch_custom_symbols(base_url: &str, rt: &tokio::runtime::Handle) -> Vec<CustomSymbol> {
    #[derive(serde::Deserialize)]
    struct Progetto {
        #[serde(default)]
        custom_symbols: Vec<CustomSymbol>,
    }
    let url = format!("{}/api/project", base_url.trim_end_matches('/'));
    let esito: Option<Vec<CustomSymbol>> = rt.block_on(async {
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .ok()?;
        let resp = client.get(&url).send().await.ok()?;
        resp.json::<Progetto>().await.ok().map(|p| p.custom_symbols)
    });
    match esito {
        Some(v) => v,
        None => {
            eprintln!("[svg] {url}: simboli custom non leggibili, mostreranno il segnaposto");
            Vec::new()
        }
    }
}

/// I byte dell'SVG di questa sorgente, scaricandoli se serve.
///
/// Bloccante: il rendering LVGL è sincrono, e questa è la stessa scelta che
/// `render_trend`/`render_sparkline` fanno già per lo storico. Il blocco dura
/// una richiesta HTTP verso il runtime da cui si è appena presa la pagina —
/// nella pratica localhost o la LAN.
///
/// Un fallimento viene messo in cache **come fallimento**: un URL che non
/// risponde non va richiesto di nuovo a ogni cambio pagina, e il messaggio
/// nel log si stampa una volta sola invece che a raffica.
pub fn bytes_for(base_url: &str, rt: &tokio::runtime::Handle, src: &SvgSource) -> Option<Vec<u8>> {
    let url = match src {
        SvgSource::Inline(svg) => return Some(svg.clone().into_bytes()),
        SvgSource::Url(u) => absolutize(base_url, u),
    };
    if let Some(hit) = cache().lock().unwrap_or_else(|e| e.into_inner()).get(&url) {
        return hit.clone();
    }
    let scaricato = rt.block_on(async {
        let client = reqwest::Client::builder()
            .danger_accept_invalid_certs(true) // stesso runtime, stesso cert self-signed (vedi tls.rs)
            .build()
            .ok()?;
        let resp = client.get(&url).send().await.ok()?;
        if !resp.status().is_success() {
            eprintln!("[svg] {url}: HTTP {}", resp.status());
            return None;
        }
        resp.bytes().await.ok().map(|b| b.to_vec())
    });
    if scaricato.is_none() {
        eprintln!("[svg] {url}: non scaricato, l'oggetto mostrerà il segnaposto");
    }
    cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(url, scaricato.clone());
    scaricato
}

#[cfg(test)]
mod tests_sfondi {
    #[test]
    fn the_background_cache_keeps_the_last_two() {
        let b = |n: u8| std::sync::Arc::new(vec![n; 4]);
        super::metti_sfondo("a", 1, 1, (1, 1), b(1));
        super::metti_sfondo("b", 1, 1, (1, 1), b(2));
        assert_eq!(super::sfondo_in_cache("a", 1, 1).unwrap().2[0], 1);
        super::metti_sfondo("c", 1, 1, (1, 1), b(3));
        // "a" was used last: "b" goes.
        assert!(super::sfondo_in_cache("b", 1, 1).is_none());
        assert!(super::sfondo_in_cache("a", 2, 2).is_none(), "another size");
        super::invalidate();
        assert!(super::sfondo_in_cache("a", 1, 1).is_none());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_project_jpeg_or_png_is_asked_at_its_size() {
        let u = super::url_alla_misura;
        assert_eq!(
            u("/api/project/images/a.jpg", 1024, 506).as_deref(),
            Some("/api/project/images/a.jpg?w=1024&h=506")
        );
        assert!(u("/api/project/images/a.png", 10, 10).is_some());
        assert!(u("/api/project/images/a.svg", 10, 10).is_none());
        assert!(u("/api/project/images/a.jpg?v=2", 10, 10).is_none());
        assert!(u("https://example.com/a.jpg", 10, 10).is_none());
    }

    #[test]
    fn a_jpeg_of_the_right_size_goes_straight_into_the_buffer() {
        // 160×160, from the device catalogue.
        let jpg = include_bytes!("../../../../catalogo/dispositivi/pixsys/atr121.jpg");
        let buf = super::jpeg_alla_misura(jpg, 160, 160).expect("decoded");
        assert_eq!(buf.len(), crate::pixel::alpha_buffer_len(160, 160));
        // Another size, or not a JPEG: the long way.
        assert!(super::jpeg_alla_misura(jpg, 100, 160).is_none());
        assert!(super::jpeg_alla_misura(b"\x89PNG\r\n\x1a\n", 1, 1).is_none());
    }

    use super::*;

    fn obj(t: &str) -> SynopticObject {
        SynopticObject {
            obj_type: Some(t.to_string()),
            ..Default::default()
        }
    }

    fn custom_inline(id: &str, svg: &str) -> CustomSymbol {
        CustomSymbol {
            id: id.to_string(),
            svg: Some(svg.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn un_simbolo_builtin_non_passa_di_qui() {
        let mut o = obj("symbol");
        o.symbol_id = Some("pump".into());
        assert_eq!(
            source_for(&o, &[]),
            None,
            "i builtin (alias) e i lib: li disegna la libreria, non questo modulo"
        );
    }

    #[test]
    fn un_simbolo_custom_preferisce_lsvg_inline_allurl() {
        let mut o = obj("symbol");
        o.symbol_id = Some("custom:mio".into());
        let mut c = custom_inline("mio", "<svg/>");
        c.url = "https://esterno.example/x.svg".into();
        assert_eq!(source_for(&o, &[c]), Some(SvgSource::Inline("<svg/>".into())),
                   "l'inline viaggia col progetto, l'URL richiede una rete che sul pannello può non esserci");
    }

    #[test]
    fn un_simbolo_custom_senza_inline_ripiega_sullurl() {
        let mut o = obj("symbol");
        o.symbol_id = Some("custom:mio".into());
        let c = CustomSymbol {
            id: "mio".into(),
            url: "https://e.example/x.svg".into(),
            ..Default::default()
        };
        assert_eq!(
            source_for(&o, &[c]),
            Some(SvgSource::Url("https://e.example/x.svg".into()))
        );
    }

    #[test]
    fn un_custom_che_non_esiste_nel_progetto_non_esplode() {
        let mut o = obj("symbol");
        o.symbol_id = Some("custom:sparito".into());
        assert_eq!(source_for(&o, &[]), None);
    }

    #[test]
    fn limmagine_passa_se_e_un_svg_o_un_raster() {
        let mut o = obj("image");
        o.src = Some("/images/equinor/cat.svg".into());
        assert_eq!(
            source_for(&o, &[]),
            Some(SvgSource::Url("/images/equinor/cat.svg".into()))
        );
        // Dal 04-11-2026 anche un raster: lo avvolge `render_svg_raster`.
        o.src = Some("/images/foto.png".into());
        assert_eq!(
            source_for(&o, &[]),
            Some(SvgSource::Url("/images/foto.png".into()))
        );
        o.src = Some("/images/documento.pdf".into());
        assert_eq!(
            source_for(&o, &[]),
            None,
            "un formato che non sappiamo decodificare no"
        );
        o.src = Some("   ".into());
        assert_eq!(source_for(&o, &[]), None);
    }

    #[test]
    fn gli_url_relativi_si_agganciano_al_runtime() {
        assert_eq!(
            absolutize("https://pannello:8443", "/symbols/x.svg"),
            "https://pannello:8443/symbols/x.svg"
        );
        assert_eq!(
            absolutize("https://pannello:8443/", "symbols/x.svg"),
            "https://pannello:8443/symbols/x.svg"
        );
    }

    /// L'inline non passa dalla rete: deve funzionare anche su un pannello
    /// senza connettività, che è il motivo per cui lo si preferisce all'URL.
    #[test]
    fn linline_non_richiede_la_rete() {
        let rt = tokio::runtime::Runtime::new().expect("runtime");
        let b = bytes_for(
            "https://irraggiungibile.invalid",
            rt.handle(),
            &SvgSource::Inline("<svg/>".into()),
        );
        assert_eq!(b.as_deref(), Some(&b"<svg/>"[..]));
    }

    #[test]
    fn gli_url_assoluti_restano_intatti() {
        for u in [
            "https://e.example/x.svg",
            "http://e.example/x.svg",
            "data:image/svg+xml,<svg/>",
        ] {
            assert_eq!(
                absolutize("https://pannello:8443", u),
                u,
                "{u} non va riscritto"
            );
        }
    }
}

// ── Immagini raster (27-10-2026, meta' raster della Q16) ─────────────────────
//
// Su questo motore si disegna rasterizzando un SVG. Un PNG o un JPEG non sono
// un SVG, ma **possono starci dentro**: `<image href="data:…">`, e resvg con la
// feature `raster-images` li decodifica. Cosi' il formato nuovo passa per la
// catena che esiste gia' — cache, rasterizzatore, canvas — invece di aprirne
// una seconda.

/// Il tipo MIME di un'immagine dal suo nome, o `None` se non e' un formato che
/// sappiamo decodificare. L'SVG non e' qui: quello ha la sua strada.
pub fn tipo_raster(src: &str) -> Option<&'static str> {
    // Un URL puo' portarsi dietro una query (`?v=3`): si guarda il percorso.
    let percorso = src
        .split(['?', '#'])
        .next()
        .unwrap_or(src)
        .to_ascii_lowercase();
    match percorso.rsplit('.').next()? {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// Il tipo di un'immagine dai suoi primi byte, o `None` se non è un formato che
/// sappiamo decodificare.
pub fn tipo_dai_byte(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// L'SVG che avvolge un'immagine raster, grande `w`×`h`.
///
/// `xMidYMid slice` e' «copri»: la stessa parola che il web scrive sul suo
/// `<image>` per lo sfondo di un oggetto (`SvgCanvas.tsx`), quindi i due motori
/// ritagliano allo stesso modo invece di deformare in due modi diversi.
pub fn svg_attorno_al_raster(byte: &[u8], mime: &str, w: u32, h: u32) -> Vec<u8> {
    svg_attorno_al_raster_adattato(byte, mime, w, h, "xMidYMid slice")
}

/// Come [`svg_attorno_al_raster`], con l'adattamento scelto: è `image_fit`
/// dell'oggetto `image` tradotto come lo traduce il web (`SvgCanvas.tsx`):
/// `cover` → `xMidYMid slice`, `contain` → `xMidYMid meet`, `stretch` (o niente)
/// → `none`.
pub fn svg_attorno_al_raster_adattato(
    byte: &[u8],
    mime: &str,
    w: u32,
    h: u32,
    adatta: &str,
) -> Vec<u8> {
    use base64::Engine as _;
    let dati = base64::engine::general_purpose::STANDARD.encode(byte);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}"><image x="0" y="0" width="{w}" height="{h}" preserveAspectRatio="{adatta}" xlink:href="data:{mime};base64,{dati}"/></svg>"#
    )
    .into_bytes()
}

/// A page background at the size the panel draws it: `src` with `?w=&h=`, for
/// an image of the project the runtime can resize (`hmi_web::sized_image`).
/// `None` for anything else (an SVG, an outside URL, a URL with a query).
pub fn url_alla_misura(src: &str, w: u32, h: u32) -> Option<String> {
    let raster = matches!(tipo_raster(src), Some("image/jpeg" | "image/png"));
    (raster && src.starts_with("/api/project/images/") && !src.contains('?'))
        .then(|| format!("{src}?w={w}&h={h}"))
}

/// A JPEG of exactly `w × h`, straight into LVGL's `TRUE_COLOR_ALPHA` buffer:
/// no SVG around it, no scaling, no cropping (TY570, 14-11-2026: 1,8 s for the
/// first visit of a page with a 1536×1024 background). `None` if it is not a
/// JPEG of that size, and the caller takes the long way.
pub fn jpeg_alla_misura(byte: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    use zune_jpeg::zune_core::{colorspace::ColorSpace, options::DecoderOptions};
    if tipo_dai_byte(byte) != Some("image/jpeg") {
        return None;
    }
    let opts = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB);
    let mut d = zune_jpeg::JpegDecoder::new_with_options(byte, opts);
    d.decode_headers().ok()?;
    if d.dimensions()? != (w as usize, h as usize) {
        return None;
    }
    let rgb = d.decode().ok()?;
    let px = crate::pixel::PX_ALPHA;
    let mut out = vec![0u8; crate::pixel::alpha_buffer_len(w as usize, h as usize)];
    if rgb.len() < w as usize * h as usize * 3 {
        return None;
    }
    for (p, o) in rgb.chunks_exact(3).zip(out.chunks_exact_mut(px)) {
        crate::pixel::put_rgba(o, p[0], p[1], p[2], 255);
    }
    Some(out)
}

/// `image_fit` → `preserveAspectRatio`, come sul web.
pub fn adattamento(image_fit: Option<&str>) -> &'static str {
    match image_fit {
        Some("cover") => "xMidYMid slice",
        Some("contain") => "xMidYMid meet",
        _ => "none",
    }
}

#[cfg(test)]
mod prove_raster {
    use super::*;

    #[test]
    fn il_tipo_viene_dall_estensione_non_dal_resto() {
        assert_eq!(
            tipo_raster("/api/project/images/default.jpg"),
            Some("image/jpeg")
        );
        assert_eq!(
            tipo_raster("/api/project/images/CARINA.JPEG"),
            Some("image/jpeg")
        );
        assert_eq!(tipo_raster("/images/mdi/casa.png?v=3"), Some("image/png"));
        assert_eq!(tipo_raster("/a/b.webp#x"), Some("image/webp"));
        // L'SVG ha la sua strada, non questa.
        assert_eq!(tipo_raster("/api/project/images/logo.svg"), None);
        assert_eq!(tipo_raster("/senza/estensione"), None);
    }

    #[test]
    fn l_involucro_e_un_svg_che_copre_il_riquadro() {
        let svg =
            String::from_utf8(svg_attorno_al_raster(b"\x89PNG", "image/png", 1280, 800)).unwrap();
        assert!(svg.contains(r#"width="1280""#) && svg.contains(r#"height="800""#));
        assert!(svg.contains("xMidYMid slice"), "«copri», come sul web");
        assert!(svg.contains("data:image/png;base64,"));
    }

    #[test]
    fn un_image_con_una_foto_ha_una_sorgente() {
        let o = |src: &str| SynopticObject {
            obj_type: Some("image".into()),
            src: Some(src.into()),
            ..Default::default()
        };
        assert!(source_for(&o("/api/project/images/sera.jpg"), &[]).is_some());
        assert!(source_for(&o("/api/project/images/logo.svg"), &[]).is_some());
        assert!(source_for(&o("/api/project/images/documento.pdf"), &[]).is_none());
    }

    #[test]
    fn il_tipo_di_una_foto_si_legge_dai_byte() {
        assert_eq!(tipo_dai_byte(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(tipo_dai_byte(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(tipo_dai_byte(b"GIF89a.."), Some("image/gif"));
        assert_eq!(tipo_dai_byte(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(tipo_dai_byte(b"<!doctype html>"), None);
    }

    #[test]
    fn image_fit_si_traduce_come_sul_web() {
        assert_eq!(adattamento(Some("cover")), "xMidYMid slice");
        assert_eq!(adattamento(Some("contain")), "xMidYMid meet");
        assert_eq!(adattamento(Some("stretch")), "none");
        assert_eq!(adattamento(None), "none");
    }
}
