//! L'albero delle pagine di progetto (`page_layout.page_tree`): gerarchia e
//! ordine. Funzioni pure sulla forma `PageTreeNode`, gemelle di
//! `editor/src/pageTree.ts`: i casi stanno in `tests/fixtures/albero-pagine.json`
//! e li leggono entrambe, così editor e pannello non possono divergere su chi
//! c'è nell'albero e in che ordine.

use std::collections::HashSet;

use crate::project::PageTreeNode;

fn nodo(id: &str, children: Vec<PageTreeNode>) -> PageTreeNode {
    PageTreeNode {
        id: id.to_string(),
        children,
    }
}

/// L'albero coerente con le pagine che esistono: scarta gli id inesistenti e i
/// duplicati (vince la prima occorrenza; i figli di un nodo scartato salgono al
/// suo posto) e appende in coda alla radice le pagine che l'albero non nomina,
/// nell'ordine in cui arrivano. Un albero assente è quindi un elenco piatto.
pub fn riconcilia(albero: &[PageTreeNode], pagine: &[String]) -> Vec<PageTreeNode> {
    let esistenti: HashSet<&str> = pagine.iter().map(String::as_str).collect();
    let mut visti: HashSet<String> = HashSet::new();

    fn visita(
        nodi: &[PageTreeNode],
        esistenti: &HashSet<&str>,
        visti: &mut HashSet<String>,
    ) -> Vec<PageTreeNode> {
        let mut out = Vec::new();
        for n in nodi {
            if !esistenti.contains(n.id.as_str()) || visti.contains(&n.id) {
                out.extend(visita(&n.children, esistenti, visti));
                continue;
            }
            visti.insert(n.id.clone());
            let figli = visita(&n.children, esistenti, visti);
            out.push(nodo(&n.id, figli));
        }
        out
    }

    let mut out = visita(albero, &esistenti, &mut visti);
    for p in pagine {
        if visti.insert(p.clone()) {
            out.push(nodo(p, Vec::new()));
        }
    }
    out
}

/// Gli id in ordine di visita in profondità: l'ordine in cui le pagine si
/// mostrano quando serve un elenco solo.
pub fn appiattisci(albero: &[PageTreeNode]) -> Vec<String> {
    let mut out = Vec::new();
    for n in albero {
        out.push(n.id.clone());
        out.extend(appiattisci(&n.children));
    }
    out
}

fn contiene(nodi: &[PageTreeNode], id: &str) -> bool {
    nodi.iter().any(|n| n.id == id || contiene(&n.children, id))
}

fn estrai(nodi: &mut Vec<PageTreeNode>, id: &str) -> Option<PageTreeNode> {
    if let Some(i) = nodi.iter().position(|n| n.id == id) {
        return Some(nodi.remove(i));
    }
    nodi.iter_mut().find_map(|n| estrai(&mut n.children, id))
}

fn trova_mut<'a>(nodi: &'a mut [PageTreeNode], id: &str) -> Option<&'a mut PageTreeNode> {
    for n in nodi.iter_mut() {
        if n.id == id {
            return Some(n);
        }
        if let Some(t) = trova_mut(&mut n.children, id) {
            return Some(t);
        }
    }
    None
}

/// Sposta un nodo (con i suoi figli) sotto `genitore` (`None` = radice) alla
/// posizione `indice`, contata **dopo** l'estrazione e limitata alla coda.
/// `None` se l'id o il genitore non esistono, o se lo spostamento farebbe un
/// ciclo (un nodo dentro se stesso o dentro un suo discendente).
pub fn sposta(
    albero: &[PageTreeNode],
    id: &str,
    genitore: Option<&str>,
    indice: usize,
) -> Option<Vec<PageTreeNode>> {
    let mut out = albero.to_vec();
    let sottoalbero = estrai(&mut out, id)?;
    if let Some(g) = genitore {
        if g == id || contiene(&sottoalbero.children, g) {
            return None;
        }
        let padre = trova_mut(&mut out, g)?;
        let i = indice.min(padre.children.len());
        padre.children.insert(i, sottoalbero);
    } else {
        let i = indice.min(out.len());
        out.insert(i, sottoalbero);
    }
    Some(out)
}

/// Toglie un nodo: i suoi figli salgono al suo posto, nello stesso ordine. Un
/// id sconosciuto lascia l'albero com'è.
pub fn rimuovi(albero: &[PageTreeNode], id: &str) -> Vec<PageTreeNode> {
    let mut out = Vec::new();
    for n in albero {
        if n.id == id {
            out.extend(n.children.iter().cloned());
        } else {
            out.push(nodo(&n.id, rimuovi(&n.children, id)));
        }
    }
    out
}

/// I figli diretti di un nodo, in ordine; `None` = i nodi di primo livello.
pub fn figli_di(albero: &[PageTreeNode], id: Option<&str>) -> Vec<String> {
    match id {
        None => albero.iter().map(|n| n.id.clone()).collect(),
        Some(id) => trova(albero, id)
            .map(|n| n.children.iter().map(|c| c.id.clone()).collect())
            .unwrap_or_default(),
    }
}

fn trova<'a>(albero: &'a [PageTreeNode], id: &str) -> Option<&'a PageTreeNode> {
    for n in albero {
        if n.id == id {
            return Some(n);
        }
        if let Some(t) = trova(&n.children, id) {
            return Some(t);
        }
    }
    None
}

/// Gli id dalla radice fino a `id` compreso, o vuoto se non c'è.
pub fn percorso_fino_a(albero: &[PageTreeNode], id: &str) -> Vec<String> {
    for n in albero {
        if n.id == id {
            return vec![n.id.clone()];
        }
        let sotto = percorso_fino_a(&n.children, id);
        if !sotto.is_empty() {
            let mut v = vec![n.id.clone()];
            v.extend(sotto);
            return v;
        }
    }
    Vec::new()
}

/// Dove sta un nodo: il genitore (`None` = radice) e la posizione fra i fratelli.
pub fn posizione_di(
    albero: &[PageTreeNode],
    id: &str,
    genitore: Option<&str>,
) -> Option<(Option<String>, usize)> {
    if let Some(i) = albero.iter().position(|n| n.id == id) {
        return Some((genitore.map(str::to_string), i));
    }
    albero
        .iter()
        .find_map(|n| posizione_di(&n.children, id, Some(&n.id)))
}

/// Una pagina, per il navigatore: id e nome (che può contenere `{{token}}`).
#[derive(Debug, Clone)]
pub struct NavPagina {
    pub id: String,
    pub name: String,
}

/// Un'eccezione per pagina: etichetta, posizione, esclusione.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavVoceOverride {
    pub page_id: String,
    pub label: Option<String>,
    pub order: Option<f64>,
    pub hidden: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavSource {
    All,
    Roots,
    ChildrenOf,
    ChildrenOfCurrent,
    /// Line 1 the top pages, line k the children of the lit page of line k−1
    /// (03-12-2026).
    Levels,
    /// One line that goes down the tree (13-12-2026): the children of the
    /// current page, or its sisters with it lit; «back» opens the page above.
    Drill,
}

impl NavSource {
    /// The value written in `nav_source`. An unknown or absent value is
    /// `Drill` (13-12-2026; before it was `All`, now written as `all`).
    pub fn da_testo(t: Option<&str>) -> Self {
        match t {
            Some("all") => NavSource::All,
            Some("roots") => NavSource::Roots,
            Some("children_of") => NavSource::ChildrenOf,
            Some("children_of_current") => NavSource::ChildrenOfCurrent,
            Some("levels") => NavSource::Levels,
            _ => NavSource::Drill,
        }
    }
}

/// An extra button that does not come from the tree (`nav_links`): it opens the
/// chosen page, to enter a sub-menu or to leave it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavLink {
    pub page_id: String,
    pub label: Option<String>,
    /// Position among the visible entries (1 = first); `None` = at the end.
    pub order: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct NavConfig {
    pub source: NavSource,
    pub node: Option<String>,
    pub breadcrumb: bool,
    pub items: Vec<NavVoceOverride>,
    pub links: Vec<NavLink>,
    /// Lines of buttons, 1–4 (`nav_lines`): the levels shown with `Levels`.
    pub linee: usize,
    /// The home page of the project (`Drill`: «back» of a top group).
    pub home: Option<String>,
    /// The text of «back» (`Drill`), already in the language: `nav_back_label`
    /// or the system text `nav_back`.
    pub back_label: String,
}

/// `nav_lines` as a number of lines, 1–4 (`lineeNavigatore` on the web).
pub fn linee_navigatore(v: Option<f64>) -> usize {
    v.filter(|x| x.is_finite())
        .map(|x| x.floor().clamp(1.0, 4.0) as usize)
        .unwrap_or(1)
}

/// Una voce da disegnare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavVoce {
    pub id: String,
    pub label: String,
    /// È la pagina in cui ci si trova adesso.
    pub attiva: bool,
    /// Viene dal percorso (briciole), non dalle voci vere e proprie.
    pub percorso: bool,
    /// An extra button (`nav_links`), not a page of the tree.
    pub extra: bool,
    /// The line of the button with `NavSource::Levels` (0 = top pages); 0 with
    /// the other sources, where the geometry fills the lines in order.
    pub linea: usize,
    /// The «back» button of `NavSource::Drill`: `id` is the page it opens.
    pub indietro: bool,
}

/// Le voci di un navigatore di pagine: quali pagine, in che ordine, con che
/// etichetta. Gemella di `vociNavigatore` (`editor/src/pageNavigator.ts`);
/// `risolvi` traduce un'etichetta o un nome (i `{{token}}`) nella lingua corrente.
pub fn voci_navigatore(
    albero: &[PageTreeNode],
    pagine: &[NavPagina],
    corrente: &str,
    cfg: &NavConfig,
    risolvi: &dyn Fn(&str) -> String,
) -> Vec<NavVoce> {
    // Levels (03-12-2026): line 1 the top pages, line k the children of the lit
    // page of line k−1, each line built like a `children_of` navigator. The extra
    // buttons stay on line 1; no breadcrumbs. Without a lit page the lines below
    // stay empty, and so does a line under a page without children.
    if cfg.source == NavSource::Levels {
        let mut out = Vec::new();
        let mut genitore: Option<String> = None;
        for l in 0..cfg.linee.clamp(1, 4) {
            let riga_cfg = NavConfig {
                source: if genitore.is_none() {
                    NavSource::Roots
                } else {
                    NavSource::ChildrenOf
                },
                node: genitore.clone(),
                breadcrumb: false,
                items: cfg.items.clone(),
                links: if l == 0 {
                    cfg.links.clone()
                } else {
                    Vec::new()
                },
                linee: 1,
                home: None,
                back_label: String::new(),
            };
            let riga = voci_navigatore(albero, pagine, corrente, &riga_cfg, risolvi);
            let accesa = riga
                .iter()
                .find(|v| v.attiva && !v.extra)
                .map(|v| v.id.clone());
            out.extend(riga.into_iter().map(|v| NavVoce { linea: l, ..v }));
            match accesa {
                Some(id) => genitore = Some(id),
                None => break,
            }
        }
        return out;
    }

    let ids: Vec<String> = pagine.iter().map(|p| p.id.clone()).collect();
    let alb = riconcilia(albero, &ids);
    let nome = |id: &str| pagine.iter().find(|p| p.id == id).map(|p| p.name.as_str());

    let mut elenco: Vec<String> = Vec::new();
    let mut contenitore: Option<String> = None;
    match cfg.source {
        NavSource::Roots => elenco = figli_di(&alb, None),
        NavSource::ChildrenOf => {
            if let Some(n) = cfg.node.as_deref() {
                if posizione_di(&alb, n, None).is_some() {
                    elenco = figli_di(&alb, Some(n));
                    contenitore = Some(n.to_string());
                }
            }
        }
        NavSource::ChildrenOfCurrent => {
            let figli = figli_di(&alb, Some(corrente));
            if !figli.is_empty() {
                elenco = figli;
                contenitore = Some(corrente.to_string());
            } else if let Some((genitore, _)) = posizione_di(&alb, corrente, None) {
                elenco = figli_di(&alb, genitore.as_deref());
                contenitore = genitore;
            }
        }
        NavSource::All => elenco = appiattisci(&alb),
        NavSource::Levels => {} // handled above
        // Drill (13-12-2026): the children of the current page; for a page
        // without children, its sisters (it is lit). No breadcrumbs.
        NavSource::Drill => {
            let figli = figli_di(&alb, Some(corrente));
            if !figli.is_empty() {
                elenco = figli;
            } else if let Some((genitore, _)) = posizione_di(&alb, corrente, None) {
                elenco = figli_di(&alb, genitore.as_deref());
            } else {
                elenco = figli_di(&alb, None);
            }
        }
    }

    let eccezione = |id: &str| {
        cfg.items
            .iter()
            .find(|i| i.page_id == id && nome(id).is_some())
    };
    let visibile = |id: &str| !eccezione(id).is_some_and(|e| e.hidden);

    let mut base: Vec<String> = elenco
        .iter()
        .filter(|id| visibile(id) && eccezione(id).and_then(|e| e.order).is_none())
        .cloned()
        .collect();
    let mut con_posto: Vec<(usize, f64, String)> = elenco
        .iter()
        .enumerate()
        .filter(|(_, id)| visibile(id))
        .filter_map(|(i, id)| {
            let o = eccezione(id).and_then(|e| e.order)?;
            o.is_finite().then(|| (i, o, id.clone()))
        })
        .collect();
    con_posto.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap().then(a.0.cmp(&b.0)));
    for (_, ordine, id) in con_posto {
        let pos = ((ordine.floor() as i64) - 1).clamp(0, base.len() as i64) as usize;
        base.insert(pos, id);
    }

    // The extra buttons go among the entries after them: the ones with a position
    // at their place (same rule as the exceptions), the others at the end, in the
    // order they were written. One towards a page that isn't here is dropped.
    let mut voci: Vec<Slot> = base.into_iter().map(Slot::Page).collect();
    let links: Vec<(usize, &NavLink)> = cfg
        .links
        .iter()
        .enumerate()
        .filter(|(_, l)| nome(&l.page_id).is_some())
        .collect();
    let mut placed: Vec<(usize, f64)> = links
        .iter()
        .filter_map(|(i, l)| l.order.filter(|o| o.is_finite()).map(|o| (*i, o)))
        .collect();
    placed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap().then(a.0.cmp(&b.0)));
    // Two buttons asking for the same place keep the order they were written in.
    let mut last: Option<i64> = None;
    for (i, ordine) in placed {
        let wanted = (ordine.floor() as i64) - 1;
        let wanted = last.map_or(wanted, |l| wanted.max(l + 1));
        let pos = wanted.clamp(0, voci.len() as i64);
        voci.insert(pos as usize, Slot::Link(i));
        last = Some(pos);
    }
    for (i, l) in &links {
        if !l.order.is_some_and(f64::is_finite) {
            voci.push(Slot::Link(*i));
        }
    }

    let percorso: Vec<String> = match (
        cfg.breadcrumb && cfg.source != NavSource::Drill,
        contenitore.as_deref(),
    ) {
        (true, Some(c)) => percorso_fino_a(&alb, c)
            .into_iter()
            .filter(|id| visibile(id))
            .collect(),
        _ => Vec::new(),
    };

    // The group stays lit on its sub-pages (02-12-2026): when the current page
    // is not an entry here, the nearest entry that contains it lights up — on a
    // `roots` menu, «Pipes» on every page of the group. Breadcrumbs don't count.
    // An extra button lit by its own rule (below) already marks the place.
    let genitore = |id: &str| posizione_di(&alb, id, None).and_then(|(g, _)| g);
    let segnato = voci.iter().any(|s| match s {
        Slot::Page(p) => p == corrente,
        Slot::Link(i) => {
            let l = &cfg.links[*i];
            l.page_id == corrente
                || genitore(&l.page_id)
                    .is_some_and(|g| genitore(corrente).as_deref() == Some(g.as_str()))
        }
    });
    let antenato_acceso: Option<String> = if segnato {
        None
    } else {
        let mut sopra = percorso_fino_a(&alb, corrente);
        sopra.pop();
        sopra
            .into_iter()
            .rev()
            .find(|id| voci.iter().any(|s| matches!(s, Slot::Page(p) if p == id)))
    };
    let voce = |id: &str, dal_percorso: bool| {
        let propria = eccezione(id)
            .and_then(|e| e.label.as_deref())
            .map(str::trim)
            .filter(|l| !l.is_empty());
        NavVoce {
            id: id.to_string(),
            label: risolvi(propria.unwrap_or_else(|| nome(id).unwrap_or(id))),
            attiva: id == corrente || (!dal_percorso && antenato_acceso.as_deref() == Some(id)),
            percorso: dal_percorso,
            extra: false,
            linea: 0,
            indietro: false,
        }
    };
    // An extra button is lit on its page and on the pages next to it (same
    // parent): «Idro» towards the first page of a sub-menu stays lit on every
    // page of that sub-menu. Towards a top-level page, only on that page.
    let link = |l: &NavLink| {
        let propria = l.label.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let attiva = l.page_id == corrente
            || genitore(&l.page_id)
                .is_some_and(|g| genitore(corrente).as_deref() == Some(g.as_str()));
        NavVoce {
            id: l.page_id.clone(),
            label: risolvi(propria.unwrap_or_else(|| nome(&l.page_id).unwrap_or(&l.page_id))),
            attiva,
            percorso: false,
            extra: true,
            linea: 0,
            indietro: false,
        }
    };
    let indietro = if cfg.source == NavSource::Drill {
        drill_back(&alb, corrente, cfg.home.as_deref()).map(|id| NavVoce {
            id,
            label: cfg.back_label.clone(),
            attiva: false,
            percorso: false,
            extra: false,
            linea: 0,
            indietro: true,
        })
    } else {
        None
    };
    indietro
        .into_iter()
        .chain(percorso.iter().map(|id| voce(id, true)))
        .chain(voci.iter().map(|s| match s {
            Slot::Page(id) => voce(id, false),
            Slot::Link(i) => link(&cfg.links[*i]),
        }))
        .collect()
}

/// Where «back» of a drill navigator goes from `corrente`: its parent page.
/// A top page has no parent: a top group goes back to the top level through a
/// top page without children (the home page if it is one, else the first);
/// a top page without children shows the top level already, so no «back».
fn drill_back(alb: &[PageTreeNode], corrente: &str, home: Option<&str>) -> Option<String> {
    if let Some((Some(genitore), _)) = posizione_di(alb, corrente, None) {
        return Some(genitore);
    }
    if figli_di(alb, Some(corrente)).is_empty() {
        return None;
    }
    let foglia_in_cima = |id: &str| {
        matches!(posizione_di(alb, id, None), Some((None, _))) && figli_di(alb, Some(id)).is_empty()
    };
    if let Some(h) = home.filter(|h| foglia_in_cima(h)) {
        return Some(h.to_string());
    }
    figli_di(alb, None)
        .into_iter()
        .find(|id| foglia_in_cima(id))
}

/// One place in the navigator: a page of the tree or an extra button
/// (index into `NavConfig::links`).
enum Slot {
    Page(String),
    Link(usize),
}

/// Come si dispongono i bottoni di un navigatore.
#[derive(Debug, Clone, Copy)]
pub struct NavGeometria {
    pub verticale: bool,
    pub riempie: bool,
    pub misura: f64,
    pub gap: f64,
    /// 0 = inizio, 1 = centro, 2 = fine.
    pub allineamento: u8,
    /// Lines of buttons, 1–4 (`nav_lines`).
    pub linee: usize,
    /// `nav_lines_reversed`: the first line is the last one drawn — at the
    /// bottom, or on the right when vertical (04-12-2026).
    pub invertite: bool,
}

impl NavGeometria {
    /// Dai campi `nav_*` dell'oggetto; i valori assenti prendono il predefinito.
    pub fn da_campi(
        orientamento: Option<&str>,
        riempie: Option<bool>,
        misura: Option<f64>,
        gap: Option<f64>,
        allineamento: Option<&str>,
    ) -> Self {
        NavGeometria {
            linee: 1,
            invertite: false,
            verticale: orientamento == Some("vertical"),
            riempie: riempie.unwrap_or(true),
            misura: misura.unwrap_or(120.0),
            gap: gap.unwrap_or(4.0),
            allineamento: match allineamento {
                Some("center") => 1,
                Some("end") => 2,
                _ => 0,
            },
        }
    }
}

/// Un bottone: posizione e misure in pixel interi, relative all'origine dell'oggetto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RettangoloBottone {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Dove cade ogni bottone. Gemella di `geometriaNavigatore` (`pageNavigator.ts`),
/// stessa fixture: i bottoni cadono negli stessi pixel sul web e su LVGL. Sull'asse
/// trasversale i bottoni riempiono la loro linea.
///
/// With `linee` > 1 (03-12-2026) the buttons fill the first line, then the next;
/// every line has `ceil(n / linee)` places of the same size, so the buttons stay
/// in columns, and a shorter last line follows the alignment. With one line the
/// pixels are the same as before.
pub fn geometria_navigatore(w: f64, h: f64, n: usize, g: &NavGeometria) -> Vec<RettangoloBottone> {
    if n == 0 {
        return Vec::new();
    }
    let linee = g.linee.clamp(1, 4);
    let posti = n.div_ceil(linee);
    let conteggi: Vec<usize> = (0..linee)
        .map(|i| n.saturating_sub(i * posti).min(posti))
        .collect();
    disponi_linee(w, h, &conteggi, Some(posti), g)
}

/// The buttons of a navigator by levels: `conteggi[k]` buttons on line k, each
/// line dividing the space among its own buttons (`geometriaPerLinee` on the web).
pub fn geometria_navigatore_linee(
    w: f64,
    h: f64,
    conteggi: &[usize],
    g: &NavGeometria,
) -> Vec<RettangoloBottone> {
    disponi_linee(w, h, conteggi, None, g)
}

fn disponi_linee(
    w: f64,
    h: f64,
    conteggi: &[usize],
    posti: Option<usize>,
    g: &NavGeometria,
) -> Vec<RettangoloBottone> {
    let (principale, trasversale) = if g.verticale { (h, w) } else { (w, h) };
    let gap = g.gap.max(0.0);
    let linee = conteggi.len().max(1) as f64;
    let fascia = (trasversale - gap * (linee - 1.0)).max(0.0) / linee;
    let mut out = Vec::new();
    for (l, &n) in conteggi.iter().enumerate() {
        if n == 0 {
            continue;
        }
        let slot = posti.unwrap_or(n) as f64;
        let disponibile = (principale - gap * (slot - 1.0)).max(0.0);
        let uno = disponibile / slot;
        let esatto = if g.riempie {
            uno
        } else {
            g.misura.max(1.0).min(uno)
        };
        let totale = esatto * n as f64 + gap * (n as f64 - 1.0);
        let inizio = if g.riempie && n as f64 == slot {
            0.0
        } else {
            match g.allineamento {
                1 => (principale - totale) / 2.0,
                2 => principale - totale,
                _ => 0.0,
            }
        };
        let riga = if g.invertite {
            conteggi.len().max(1) - 1 - l
        } else {
            l
        };
        let t_pos = (riga as f64 * (fascia + gap)).round() as i32;
        let t_len = fascia.round() as i32;
        for i in 0..n {
            let pos = (inizio + i as f64 * (esatto + gap)).round() as i32;
            let len = esatto.round() as i32;
            out.push(if g.verticale {
                RettangoloBottone {
                    x: t_pos,
                    y: pos,
                    w: t_len,
                    h: len,
                }
            } else {
                RettangoloBottone {
                    x: pos,
                    y: t_pos,
                    w: len,
                    h: t_len,
                }
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn albero(v: &Value) -> Vec<PageTreeNode> {
        if v.is_null() {
            return Vec::new();
        }
        serde_json::from_value(v.clone()).expect("albero non valido")
    }

    fn stringhe(v: &Value) -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn i_casi_condivisi_con_l_editor() {
        let percorso = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/fixtures/albero-pagine.json"
        );
        let testo = std::fs::read_to_string(percorso)
            .unwrap_or_else(|e| panic!("la tabella di casi condivisa manca ({percorso}): {e}"));
        let f: Value = serde_json::from_str(&testo).expect("tabella di casi non valida");

        for c in f["riconcilia"].as_array().unwrap() {
            let got = riconcilia(&albero(&c["albero"]), &stringhe(&c["pagine"]));
            assert_eq!(got, albero(&c["atteso"]), "riconcilia: {}", c["nome"]);
        }
        for c in f["appiattisci"].as_array().unwrap() {
            assert_eq!(appiattisci(&albero(&c["albero"])), stringhe(&c["atteso"]));
        }
        for c in f["sposta"].as_array().unwrap() {
            let genitore = c["genitore"].as_str();
            let got = sposta(
                &albero(&c["albero"]),
                c["id"].as_str().unwrap(),
                genitore,
                c["indice"].as_u64().unwrap() as usize,
            );
            let atteso = if c["atteso"].is_null() {
                None
            } else {
                Some(albero(&c["atteso"]))
            };
            assert_eq!(got, atteso, "sposta: {}", c["nome"]);
        }
        for c in f["rimuovi"].as_array().unwrap() {
            let got = rimuovi(&albero(&c["albero"]), c["id"].as_str().unwrap());
            assert_eq!(got, albero(&c["atteso"]), "rimuovi: {}", c["nome"]);
        }
    }

    #[test]
    fn i_casi_del_navigatore_condivisi_con_l_editor() {
        use crate::project::{resolve_msg, LanguageTable};
        let percorso = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/fixtures/navigatore-pagine.json"
        );
        let testo = std::fs::read_to_string(percorso)
            .unwrap_or_else(|e| panic!("la tabella di casi condivisa manca ({percorso}): {e}"));
        let f: Value = serde_json::from_str(&testo).expect("tabella di casi non valida");
        let albero: Vec<PageTreeNode> = serde_json::from_value(f["albero"].clone()).unwrap();
        let tabella: LanguageTable = serde_json::from_value(f["tabella"].clone()).unwrap();
        let pagine: Vec<NavPagina> = f["pagine"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| NavPagina {
                id: p["id"].as_str().unwrap().to_string(),
                name: p["name"].as_str().unwrap().to_string(),
            })
            .collect();

        for c in f["casi"].as_array().unwrap() {
            let cfg_j = &c["cfg"];
            let cfg = NavConfig {
                source: NavSource::da_testo(cfg_j["source"].as_str()),
                node: cfg_j["node"].as_str().map(str::to_string),
                breadcrumb: cfg_j["breadcrumb"].as_bool().unwrap_or(false),
                items: cfg_j["items"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|i| NavVoceOverride {
                                page_id: i["page_id"].as_str().unwrap().to_string(),
                                label: i["label"].as_str().map(str::to_string),
                                order: i["order"].as_f64(),
                                hidden: i["hidden"].as_bool().unwrap_or(false),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                links: cfg_j["links"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .map(|l| NavLink {
                                page_id: l["page_id"].as_str().unwrap().to_string(),
                                label: l["label"].as_str().map(str::to_string),
                                order: l["order"].as_f64(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                linee: linee_navigatore(cfg_j["lines"].as_f64()),
                home: cfg_j["home"].as_str().map(str::to_string),
                back_label: String::new(),
            };
            let lang = c["lang"].as_str().unwrap();
            // «Back»: `back_label` (a text of the project) or the system text.
            let cfg = NavConfig {
                back_label: match cfg_j["back_label"].as_str() {
                    Some(l) => resolve_msg(l, lang, &tabella),
                    None => crate::testi_sistema::testo(crate::testi_sistema::Testo::NavBack, lang)
                        .to_string(),
                },
                ..cfg
            };
            let got = voci_navigatore(
                &albero,
                &pagine,
                c["corrente"].as_str().unwrap(),
                &cfg,
                &|t| resolve_msg(t, lang, &tabella),
            );
            let atteso: Vec<NavVoce> = c["atteso"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| NavVoce {
                    id: v["id"].as_str().unwrap().to_string(),
                    label: v["label"].as_str().unwrap().to_string(),
                    attiva: v["attiva"].as_bool().unwrap(),
                    percorso: v["percorso"].as_bool().unwrap(),
                    extra: v["extra"].as_bool().unwrap_or(false),
                    linea: v["linea"].as_u64().unwrap_or(0) as usize,
                    indietro: v["indietro"].as_bool().unwrap_or(false),
                })
                .collect();
            assert_eq!(got, atteso, "navigatore: {}", c["nome"]);
        }
    }

    #[test]
    fn la_geometria_condivisa_con_l_editor() {
        let percorso = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/fixtures/geometria-navigatore.json"
        );
        let testo = std::fs::read_to_string(percorso)
            .unwrap_or_else(|e| panic!("la tabella di casi condivisa manca ({percorso}): {e}"));
        let f: Value = serde_json::from_str(&testo).expect("tabella di casi non valida");
        for c in f["casi"].as_array().unwrap() {
            let cfg = &c["cfg"];
            let g = NavGeometria {
                linee: linee_navigatore(cfg["lines"].as_f64()),
                invertite: cfg["reversed"].as_bool().unwrap_or(false),
                ..NavGeometria::da_campi(
                    cfg["orientation"].as_str(),
                    cfg["fill"].as_bool(),
                    cfg["size"].as_f64(),
                    cfg["gap"].as_f64(),
                    cfg["align"].as_str(),
                )
            };
            // A case by levels names the buttons of every line (`per_line`).
            let got = match c["per_line"].as_array() {
                Some(a) => {
                    let conteggi: Vec<usize> =
                        a.iter().map(|x| x.as_u64().unwrap() as usize).collect();
                    geometria_navigatore_linee(
                        c["w"].as_f64().unwrap(),
                        c["h"].as_f64().unwrap(),
                        &conteggi,
                        &g,
                    )
                }
                None => geometria_navigatore(
                    c["w"].as_f64().unwrap(),
                    c["h"].as_f64().unwrap(),
                    c["n"].as_u64().unwrap() as usize,
                    &g,
                ),
            };
            let atteso: Vec<RettangoloBottone> = c["atteso"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| RettangoloBottone {
                    x: r["x"].as_i64().unwrap() as i32,
                    y: r["y"].as_i64().unwrap() as i32,
                    w: r["w"].as_i64().unwrap() as i32,
                    h: r["h"].as_i64().unwrap() as i32,
                })
                .collect();
            assert_eq!(got, atteso, "geometria: {}", c["nome"]);
        }
    }
}
