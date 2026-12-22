//! Registrazione del display LVGL **bypassando** `lvgl::Display::register()`/
//! `register_raw()`, entrambi affetti da un bug di lifetime confermato (vedi
//! `docs/OPEN_QUESTIONS.md` Q14): tengono il `DrawBuffer` in una variabile
//! locale alla funzione stessa, distrutta al ritorno — LVGL resta con un
//! puntatore pendente, il primo `task_handler()` segfalta.
//!
//! Il fix: usare solo `lvgl-sys` (i binding raw, generati da bindgen, che non
//! hanno questo bug — il bug è tutto nel layer sicuro `lvgl::Display`) e
//! ottenere storage `'static` con `Box::leak` invece che una variabile
//! locale. `Box::leak` è 100% safe Rust: alloca sull'heap e restituisce un
//! riferimento che vive per il resto del programma — esattamente la garanzia
//! che serve qui, e che il commento `// TODO: needs to be 'static somehow`
//! nel sorgente del crate chiedeva senza risolvere.
//!
//! Nessun file C: lo "shim" è tutto Rust, usando direttamente i tipi
//! generati da bindgen (`lv_disp_drv_t`, `lv_disp_draw_buf_t`, `lv_color_t`)
//! così la struttura corrisponde bit-per-bit a quello che LVGL C si aspetta,
//! senza dover duplicare i layout a mano in un `.c` separato.

use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

/// LVGL's draw buffer, a whole page in `lv_color_t` (`direct_mode`, 13-11-2026,
/// plan `docs/archive/2026-11-13-lvgl-32-bit.md`): LVGL draws each changed area
/// at its place and the buffer *is* the frame, row stride = page width. Until
/// then LVGL drew compact areas and the flush copied them, converted, into a
/// second RGB888 frame (`FRAME`): 1,8 MB and a conversion per pixel on the Tiny
/// TY. Written by LVGL inside `task_handler`, read by the loop after it, on the
/// same thread.
static PIXELS: AtomicPtr<lvgl_sys::lv_color_t> = AtomicPtr::new(core::ptr::null_mut());
static INIZIALIZZATO: OnceLock<()> = OnceLock::new();
/// La risoluzione **corrente** del display: segue la pagina aperta (18-10-2026,
/// vedi `ridimensiona`). Prima era fissata dalla prima pagina per tutta la
/// sessione, e una prima pagina 1280×768 su uno schermo 1280×800 lasciava due
/// fasce e faceva scorrere ogni pagina alta 800.
static FRAME_DIMS: Mutex<(u32, u32)> = Mutex::new((0, 0));
static DRV: AtomicPtr<lvgl_sys::lv_disp_drv_t> = AtomicPtr::new(core::ptr::null_mut());
static DISP: AtomicPtr<lvgl_sys::lv_disp_t> = AtomicPtr::new(core::ptr::null_mut());
static DRAW_BUF: AtomicPtr<lvgl_sys::lv_disp_draw_buf_t> = AtomicPtr::new(core::ptr::null_mut());
/// Quanti pixel tiene il buffer di disegno di LVGL: cresce, non cala.
static CAPIENZA: AtomicUsize = AtomicUsize::new(0);
/// La zona della pagina ridisegnata da LVGL e non ancora portata sullo schermo
/// (12-11-2026, piano Tiny TY passo 2): il backend DRM copia solo questa, e
/// niente quando è vuota. Prima copiava lo schermo intero a ogni giro, anche
/// fermo: sul Tiny TY il viewer stava all'83 % di un core su una pagina immobile.
static ZONA: Mutex<Option<Zona>> = Mutex::new(None);

/// Un rettangolo di pixel della pagina, estremi inclusi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zona {
    pub x1: u32,
    pub y1: u32,
    pub x2: u32,
    pub y2: u32,
}

impl Zona {
    /// Il rettangolo che contiene tutti e due.
    pub fn unione(self, altra: Zona) -> Zona {
        Zona {
            x1: self.x1.min(altra.x1),
            y1: self.y1.min(altra.y1),
            x2: self.x2.max(altra.x2),
            y2: self.y2.max(altra.y2),
        }
    }
}

/// Le aree passate da LVGL al flush dall'ultima lettura, solo col log di
/// `HMI_TEMPI_LOG` acceso ([`registra_aree`]): senza, nessuno le legge e
/// l'elenco crescerebbe per sempre.
static REGISTRA_AREE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Accende la raccolta delle aree ridisegnate (`HMI_TEMPI_LOG`).
pub fn registra_aree() {
    REGISTRA_AREE.store(true, Ordering::Relaxed);
}

/// Quante aree, quanti pixel in tutto, e le aree distinte con quante volte.
type AreeFlush = (u32, u64, Vec<(Zona, u32)>);
static AREE_FLUSH: Mutex<AreeFlush> = Mutex::new((0, 0, Vec::new()));

/// `(quante aree, pixel in tutto, le aree distinte con quante volte)` dall'ultima
/// chiamata, e azzera.
pub fn aree_flush_e_azzera() -> AreeFlush {
    std::mem::take(&mut *AREE_FLUSH.lock().unwrap_or_else(|e| e.into_inner()))
}

fn aggiungi_zona(z: Zona) {
    let mut zona = ZONA.lock().unwrap_or_else(|e| e.into_inner());
    *zona = Some(match *zona {
        Some(prima) => prima.unione(z),
        None => z,
    });
}

/// Tutta la pagina da ricopiare: dopo un cambio di misura, o quando il
/// chiamante ha ridipinto lo schermo attorno alla pagina.
pub fn segna_tutto() {
    let (w, h) = dims();
    if w > 0 && h > 0 {
        aggiungi_zona(Zona {
            x1: 0,
            y1: 0,
            x2: w - 1,
            y2: h - 1,
        });
    }
}

/// The page as LVGL drew it: `w × h` pixels of `pixel::PX` bytes, row by row.
/// Empty before `init_display`.
fn pagina() -> &'static [u8] {
    let p = PIXELS.load(Ordering::Acquire);
    let (w, h) = dims();
    if p.is_null() {
        return &[];
    }
    // Safety: `p` is the leaked draw buffer, at least `CAPIENZA` pixels, and
    // `dims()` never exceeds it (`ridimensiona` grows it first).
    unsafe { std::slice::from_raw_parts(p as *const u8, (w * h) as usize * crate::pixel::PX) }
}

/// Se LVGL ha ridisegnato qualcosa dall'ultima volta, passa a `f` la pagina
/// (nel formato di LVGL: a 32 bit B,G,R,A come XRGB8888) e la zona cambiata, e
/// la azzera. `false` se non c'era niente.
pub fn con_zona_cambiata(f: impl FnOnce(&[u8], Zona)) -> bool {
    let Some(zona) = ZONA.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return false;
    };
    let buf = pagina();
    if buf.is_empty() {
        return false;
    }
    f(buf, zona);
    true
}

/// La risoluzione corrente del display (`(0, 0)` prima di `init_display`).
pub fn dims() -> (u32, u32) {
    *FRAME_DIMS.lock().unwrap_or_else(|e| e.into_inner())
}

fn buffer_pixel(n_px: usize) -> &'static mut [lvgl_sys::lv_color_t] {
    // 'static via Box::leak, non una variabile locale (vedi `init_display`).
    Box::leak(vec![lvgl_sys::lv_color_t { full: 0 }; n_px].into_boxed_slice())
}

/// Porta il display a `hor_res`×`ver_res`, se non lo è già. Va chiamata
/// **prima** di creare lo schermo della pagina nuova: `lv_obj_create(NULL)`
/// prende la misura del display di quel momento.
///
/// Il buffer di disegno cresce quando serve e non si libera: il vecchio può
/// essere ancora in uso da LVGL fino al prossimo ridisegno, e i pannelli hanno
/// poche misure di pagina (in pratica una o due). `false` se non è cambiato
/// niente, o se il display non c'è ancora.
pub fn ridimensiona(hor_res: u32, ver_res: u32) -> anyhow::Result<bool> {
    let (drv, disp, draw_buf) = (
        DRV.load(Ordering::Acquire),
        DISP.load(Ordering::Acquire),
        DRAW_BUF.load(Ordering::Acquire),
    );
    if drv.is_null() || disp.is_null() || draw_buf.is_null() || hor_res == 0 || ver_res == 0 {
        return Ok(false);
    }
    if dims() == (hor_res, ver_res) {
        return Ok(false);
    }
    let n_px = (hor_res * ver_res) as usize;
    if n_px > CAPIENZA.load(Ordering::Acquire) {
        let pixel_buf = buffer_pixel(n_px);
        unsafe {
            lvgl_sys::lv_disp_draw_buf_init(
                draw_buf,
                pixel_buf.as_mut_ptr() as *mut std::ffi::c_void,
                core::ptr::null_mut(),
                n_px as u32,
            );
        }
        CAPIENZA.store(n_px, Ordering::Release);
        PIXELS.store(pixel_buf.as_mut_ptr(), Ordering::Release);
    }
    *FRAME_DIMS.lock().unwrap_or_else(|e| e.into_inner()) = (hor_res, ver_res);
    segna_tutto();
    // Safety: `drv` e `disp` sono quelli registrati da `init_display`, 'static.
    unsafe {
        (*drv).hor_res = hor_res as lvgl_sys::lv_coord_t;
        (*drv).ver_res = ver_res as lvgl_sys::lv_coord_t;
        lvgl_sys::lv_disp_drv_update(disp, drv);
    }
    Ok(true)
}

/// Copia la pagina in un buffer RGB888 fornito dal chiamante (dimensione
/// `hor_res*ver_res*3`, riga per riga): per `--istantanea` e il backend SDL.
/// Restituisce `false` se il display non è ancora stato inizializzato.
pub fn copy_frame_rgb888(out: &mut [u8]) -> bool {
    let buf = pagina();
    if buf.is_empty() {
        return false;
    }
    let px_b = crate::pixel::PX;
    for (o, p) in out.chunks_exact_mut(3).zip(buf.chunks_exact(px_b)) {
        let mut c = lvgl_sys::lv_color_t { full: 0 };
        // Safety: `p` holds exactly one `lv_color_t` (PX bytes).
        unsafe {
            std::ptr::copy_nonoverlapping(p.as_ptr(), &mut c as *mut _ as *mut u8, px_b);
        }
        let (r, g, b) = crate::pixel::rgb_of(c);
        o.copy_from_slice(&[r, g, b]);
    }
    true
}

pub use crate::pixel::as_rendered;

unsafe extern "C" fn sws_flush_cb(
    disp_drv: *mut lvgl_sys::_lv_disp_drv_t,
    area: *const lvgl_sys::lv_area_t,
    color_p: *mut lvgl_sys::lv_color_t,
) {
    // Safety: `area`/`color_p` sono validi per la durata della chiamata —
    // stessa garanzia che LVGL dà a qualunque flush_cb C.
    let area = unsafe { &*area };
    let (hor_res, ver_res) = dims();
    let x1 = area.x1.max(0) as usize;
    let y1 = area.y1.max(0) as usize;
    let w = (area.x2 - area.x1 + 1).max(0) as usize;
    let h = (area.y2 - area.y1 + 1).max(0) as usize;

    // `direct_mode`: LVGL has already drawn the area in place, in the page
    // buffer. Nothing to copy: the backend reads the page after `task_handler`.
    let _ = color_p;

    if w > 0 && h > 0 && (x1 as u32) < hor_res && (y1 as u32) < ver_res {
        if REGISTRA_AREE.load(Ordering::Relaxed) {
            let mut a = AREE_FLUSH.lock().unwrap_or_else(|e| e.into_inner());
            a.0 += 1;
            a.1 += (w * h) as u64;
            let z = Zona {
                x1: x1 as u32,
                y1: y1 as u32,
                x2: (x1 + w - 1) as u32,
                y2: (y1 + h - 1) as u32,
            };
            match a.2.iter_mut().find(|(q, _)| *q == z) {
                Some((_, n)) => *n += 1,
                None => a.2.push((z, 1)),
            }
        }
        aggiungi_zona(Zona {
            x1: x1 as u32,
            y1: y1 as u32,
            x2: ((x1 + w - 1) as u32).min(hor_res - 1),
            y2: ((y1 + h - 1) as u32).min(ver_res - 1),
        });
    }

    // Obbligatorio: senza questo LVGL pensa che il flush sia ancora in corso
    // e non procede mai col frame successivo. La safe API lo chiama per
    // conto nostro dentro il suo trampolino; qui tocca a noi.
    unsafe { lvgl_sys::lv_disp_flush_ready(disp_drv) };
}

/// Registra un display LVGL `hor_res`×`ver_res` con storage `'static`
/// (niente uso di `lvgl::Display`/`DrawBuffer`). Va chiamata una sola volta;
/// richiede che LVGL sia già inizializzato (il ctor `#[ctor]` del crate
/// `lvgl` lo fa automaticamente al primo utilizzo, prima di `main()`).
pub fn init_display(hor_res: u32, ver_res: u32) -> anyhow::Result<()> {
    INIZIALIZZATO
        .set(())
        .map_err(|_| anyhow::anyhow!("init_display chiamata più di una volta"))?;
    *FRAME_DIMS.lock().unwrap_or_else(|e| e.into_inner()) = (hor_res, ver_res);

    let n_px = (hor_res * ver_res) as usize;
    // Buffer pixel LVGL (formato nativo lv_color_t, non RGB888): storage
    // 'static via Box::leak, non una variabile locale — questo è il fix.
    let pixel_buf = buffer_pixel(n_px);
    CAPIENZA.store(n_px, Ordering::Release);
    PIXELS.store(pixel_buf.as_mut_ptr(), Ordering::Release);

    // Default per _lv_disp_draw_buf_t/_lv_disp_drv_t è generato da bindgen
    // come zero-init sicuro (vedi bindings.rs) — stesso pattern usato da
    // lv_disp_drv_init lato C, che si aspetta una struct azzerata da
    // riempire lui stesso.
    let draw_buf: &'static mut lvgl_sys::lv_disp_draw_buf_t = Box::leak(Box::default());
    unsafe {
        lvgl_sys::lv_disp_draw_buf_init(
            draw_buf as *mut _,
            pixel_buf.as_mut_ptr() as *mut std::ffi::c_void,
            core::ptr::null_mut(),
            n_px as u32,
        );
    }

    let disp_drv: &'static mut lvgl_sys::lv_disp_drv_t = Box::leak(Box::default());
    unsafe {
        lvgl_sys::lv_disp_drv_init(disp_drv as *mut _);
    }
    disp_drv.draw_buf = draw_buf as *mut _;
    disp_drv.hor_res = hor_res as lvgl_sys::lv_coord_t;
    disp_drv.ver_res = ver_res as lvgl_sys::lv_coord_t;
    disp_drv.flush_cb = Some(sws_flush_cb);
    // The buffer is the whole page, drawn in place (see `PIXELS`).
    disp_drv.set_direct_mode(1);

    let disp_ptr = unsafe { lvgl_sys::lv_disp_drv_register(disp_drv as *mut _) };
    if disp_ptr.is_null() {
        anyhow::bail!("lv_disp_drv_register ha restituito null");
    }
    DRAW_BUF.store(draw_buf as *mut _, Ordering::Release);
    DRV.store(disp_drv as *mut _, Ordering::Release);
    DISP.store(disp_ptr, Ordering::Release);
    Ok(())
}
