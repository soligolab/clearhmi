//! Percorsi dentro una variabile composita, e la **forma** di una variabile
//! (Fase 1b del piano tag, 22-09-2026).
//!
//! `motore1.velocita`, `valvole[3].stato`, `matrice[1][2]` (D8: più
//! dimensioni). Un id piatto con i punti dentro (`pv1.potenza`, ce ne sono
//! centinaia nei progetti) **non** è un percorso: la risoluzione prova prima
//! l'id esatto, poi il prefisso più lungo che sia una radice composita — e chi
//! risolve decide, qui c'è solo la grammatica.
//!
//! La forma si deriva dal tipo dichiarato (`type_ref`/`array`/`data_type`) e
//! serve a tre cose: il valore iniziale composito, l'elenco delle foglie con il
//! loro tipo e i metadati del membro (scala, ruolo, storico), e la navigazione.

use std::collections::{BTreeMap, HashMap};

use crate::project::{Membro, TagDef, TypeDef};
use crate::tag::TagValue;
use crate::tipo::TipoScalare;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segmento {
    Campo(String),
    Indice(usize),
}

/// Il testo di un percorso relativo (`.velocita`, `[3].stato`).
pub fn testo_segmenti(segmenti: &[Segmento]) -> String {
    let mut s = String::new();
    for seg in segmenti {
        match seg {
            Segmento::Campo(c) => {
                s.push('.');
                s.push_str(c);
            }
            Segmento::Indice(i) => s.push_str(&format!("[{i}]")),
        }
    }
    s
}

/// I punti in cui `id` può spezzarsi in (radice, resto): prima di ogni `.` o
/// `[` non annidato, dal più lungo al più corto. La radice più lunga vince
/// perché `pv1.potenza` piatto e `pv1` radice non possono convivere (lo vieta
/// la validazione), quindi il primo prefisso che è una radice è quello giusto.
pub fn candidati(id: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let b = id.as_bytes();
    let mut i = b.len();
    while i > 0 {
        i -= 1;
        if b[i] == b'.' || b[i] == b'[' {
            out.push((&id[..i], &id[i..]));
        }
    }
    out
}

/// Il resto dopo la radice (`.a[2].b`) in segmenti. `None` se malformato.
pub fn parse_segmenti(resto: &str) -> Option<Vec<Segmento>> {
    let mut out = Vec::new();
    let mut rest = resto;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('.') {
            let fine = r.find(['.', '[']).unwrap_or(r.len());
            let nome = &r[..fine];
            if nome.is_empty()
                || !nome
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
            {
                return None;
            }
            out.push(Segmento::Campo(nome.to_string()));
            rest = &r[fine..];
        } else if let Some(r) = rest.strip_prefix('[') {
            let fine = r.find(']')?;
            let n: usize = r[..fine].trim().parse().ok()?;
            out.push(Segmento::Indice(n));
            rest = &r[fine + 1..];
        } else {
            return None;
        }
    }
    Some(out)
}

/// Legge la foglia (o il sotto-albero) puntato dai segmenti.
pub fn leggi<'a>(v: &'a TagValue, segmenti: &[Segmento]) -> Option<&'a TagValue> {
    let mut cur = v;
    for seg in segmenti {
        cur = match (seg, cur) {
            (Segmento::Campo(c), TagValue::Struct(m)) => m.get(c)?,
            (Segmento::Indice(i), TagValue::Array(a)) => a.get(*i)?,
            _ => return None,
        };
    }
    Some(cur)
}

/// Sostituisce la foglia (o il sotto-albero) puntato. `Err` se il percorso non
/// esiste nella forma del valore: non si creano campi a runtime.
pub fn scrivi(v: &mut TagValue, segmenti: &[Segmento], nuovo: TagValue) -> Result<(), String> {
    let Some((primo, resto)) = segmenti.split_first() else {
        *v = nuovo;
        return Ok(());
    };
    match (primo, v) {
        (Segmento::Campo(c), TagValue::Struct(m)) => match m.get_mut(c) {
            Some(figlio) => scrivi(figlio, resto, nuovo),
            None => Err(format!("campo `{c}` inesistente")),
        },
        (Segmento::Indice(i), TagValue::Array(a)) => match a.get_mut(*i) {
            Some(figlio) => scrivi(figlio, resto, nuovo),
            None => Err(format!("indice [{i}] oltre la lunghezza {}", a.len())),
        },
        (Segmento::Campo(c), _) => Err(format!("`.{c}` su un valore che non è una struttura")),
        (Segmento::Indice(i), _) => Err(format!("`[{i}]` su un valore che non è un array")),
    }
}

/// La forma di una variabile: che cosa c'è a ogni percorso.
#[derive(Debug, Clone, PartialEq)]
pub enum Forma {
    Scalare(TipoScalare),
    Struttura(Vec<(String, Forma)>),
    /// Elements, first index (0, or the `array_start` of a PLC array), and
    /// the form of each element. Inside the value the elements are always
    /// from 0: `interni` turns the indices of a path into those.
    Array(usize, usize, Box<Forma>),
}

/// Una foglia della forma con il membro che la descrive (scala, ruolo,
/// storico). `membro` è `None` per gli elementi di un array dichiarato
/// direttamente sul tag con `data_type`.
#[derive(Debug, Clone)]
pub struct Foglia {
    pub percorso: String,
    pub tipo: TipoScalare,
    pub membro: Option<Membro>,
}

impl Forma {
    /// La forma di un tag. `Ok(None)` = tag scalare piatto, nessuna radice.
    /// `Err` = tipo o riferimento non validi (lo dice anche il validatore; qui
    /// si rifiuta e basta, senza inventare).
    pub fn da_tag(tag: &TagDef, types: &[TypeDef]) -> Result<Option<Forma>, String> {
        let elemento = match (&tag.type_ref, &tag.array) {
            (None, None) => return Ok(None),
            (Some(t), _) => Forma::da_type_ref(t, types, &mut Vec::new())?,
            (None, Some(_)) => Forma::Scalare(
                TipoScalare::parse(&tag.data_type)
                    .ok_or_else(|| format!("tipo `{}` non valido", tag.data_type))?,
            ),
        };
        Ok(Some(Forma::con_array(
            elemento,
            tag.array.as_deref(),
            tag.array_start.as_deref(),
        )?))
    }

    fn con_array(
        elemento: Forma,
        dims: Option<&[u32]>,
        starts: Option<&[u32]>,
    ) -> Result<Forma, String> {
        let Some(dims) = dims else {
            if starts.is_some() {
                return Err("array_start without array".into());
            }
            return Ok(elemento);
        };
        if dims.is_empty() {
            return Err("array senza dimensioni".into());
        }
        if let Some(s) = starts {
            if s.len() != dims.len() {
                return Err(format!(
                    "array_start has {} values, array has {} dimensions",
                    s.len(),
                    dims.len()
                ));
            }
        }
        let mut f = elemento;
        for (k, d) in dims.iter().enumerate().rev() {
            if *d == 0 {
                return Err("array con una dimensione zero".into());
            }
            let start = starts.map_or(0, |s| s[k]) as usize;
            f = Forma::Array(*d as usize, start, Box::new(f));
        }
        Ok(f)
    }

    fn da_type_ref(id: &str, types: &[TypeDef], pila: &mut Vec<String>) -> Result<Forma, String> {
        if pila.iter().any(|x| x == id) {
            return Err(format!(
                "il tipo `{id}` si contiene (ciclo: {})",
                pila.join(" → ")
            ));
        }
        let td = types
            .iter()
            .find(|t| t.id == id)
            .ok_or_else(|| format!("tipo `{id}` non dichiarato"))?;
        pila.push(id.to_string());
        let mut membri = Vec::new();
        for m in &td.members {
            let base = match (&m.type_ref, &m.data_type) {
                (Some(t), _) => Forma::da_type_ref(t, types, pila)?,
                (None, Some(dt)) => Forma::Scalare(
                    TipoScalare::parse(dt)
                        .ok_or_else(|| format!("membro `{}`: tipo `{dt}` non valido", m.name))?,
                ),
                (None, None) => {
                    return Err(format!("membro `{}` senza data_type né type_ref", m.name))
                }
            };
            membri.push((
                m.name.clone(),
                Forma::con_array(base, m.array.as_deref(), m.array_start.as_deref())?,
            ));
        }
        pila.pop();
        Ok(Forma::Struttura(membri))
    }

    pub fn valore_iniziale(&self) -> TagValue {
        match self {
            Forma::Scalare(t) => t.valore_iniziale(),
            Forma::Struttura(m) => TagValue::Struct(
                m.iter()
                    .map(|(n, f)| (n.clone(), f.valore_iniziale()))
                    .collect::<BTreeMap<_, _>>(),
            ),
            Forma::Array(n, _, f) => {
                TagValue::Array((0..*n).map(|_| f.valore_iniziale()).collect())
            }
        }
    }

    /// Il valore che questa forma deve avere, **partendo da quello che c'è**.
    ///
    /// Serve quando un tipo cambia mentre il runtime gira: aggiungere un
    /// membro a `Motore` deve far comparire `motore1.corrente` su tutte le
    /// istanze, ma senza azzerare `motore1.velocita`, che intanto un PLC sta
    /// scrivendo. Riseminare il valore iniziale le butterebbe via tutte;
    /// lasciare il valore vecchio lascerebbe la foglia nuova invisibile
    /// finché non si riavvia — è il difetto misurato il 22-09-2026 con un
    /// import CSV che aggiungeva un membro.
    ///
    /// Quindi: i membri e gli indici che ci sono ancora tengono il loro
    /// valore, quelli nuovi nascono col valore iniziale, quelli spariti se ne
    /// vanno. Un valore della forma sbagliata (uno scalare dove ora c'è una
    /// struttura) riparte dall'iniziale: non c'è niente da conservare.
    pub fn riconcilia(&self, attuale: &TagValue) -> TagValue {
        match self {
            Forma::Scalare(t) => match attuale {
                TagValue::Struct(_) | TagValue::Array(_) => t.valore_iniziale(),
                v => v.clone(),
            },
            Forma::Struttura(m) => {
                let vecchi = match attuale {
                    TagValue::Struct(c) => Some(c),
                    _ => None,
                };
                TagValue::Struct(
                    m.iter()
                        .map(|(n, f)| {
                            let v = match vecchi.and_then(|c| c.get(n)) {
                                Some(x) => f.riconcilia(x),
                                None => f.valore_iniziale(),
                            };
                            (n.clone(), v)
                        })
                        .collect::<BTreeMap<_, _>>(),
                )
            }
            Forma::Array(n, _, f) => {
                let vecchi = match attuale {
                    TagValue::Array(v) => Some(v),
                    _ => None,
                };
                TagValue::Array(
                    (0..*n)
                        .map(|i| match vecchi.and_then(|v| v.get(i)) {
                            Some(x) => f.riconcilia(x),
                            None => f.valore_iniziale(),
                        })
                        .collect(),
                )
            }
        }
    }

    /// Le foglie, in ordine di dichiarazione (row-major per gli array), con
    /// il percorso **assoluto** a partire da `radice`. Il membro è quello del
    /// livello struttura più vicino alla foglia.
    pub fn foglie(&self, radice: &str, types: &[TypeDef]) -> Vec<Foglia> {
        let mut out = Vec::new();
        self.raccogli(radice, None, types, &mut out);
        out
    }

    fn raccogli(
        &self,
        percorso: &str,
        membro: Option<&Membro>,
        types: &[TypeDef],
        out: &mut Vec<Foglia>,
    ) {
        match self {
            Forma::Scalare(t) => out.push(Foglia {
                percorso: percorso.to_string(),
                tipo: t.clone(),
                membro: membro.cloned(),
            }),
            Forma::Array(n, start, f) => {
                for i in 0..*n {
                    let i = start + i;
                    f.raccogli(&format!("{percorso}[{i}]"), membro, types, out);
                }
            }
            Forma::Struttura(m) => {
                for (nome, f) in m {
                    // Il membro di questo livello: cercato per nome nel tipo che
                    // ha generato la struttura. Con i tipi annidati il membro
                    // giusto è quello della struttura più interna che porta
                    // metadati (unità, scala): per una foglia scalare è
                    // sempre il membro che la dichiara.
                    let mb = types
                        .iter()
                        .flat_map(|t| t.members.iter())
                        .find(|x| &x.name == nome && forma_del_membro_coincide(x, f, types));
                    f.raccogli(&format!("{percorso}.{nome}"), mb.or(membro), types, out);
                }
            }
        }
    }

    /// Il tipo scalare al percorso, se è una foglia.
    pub fn tipo_a(&self, segmenti: &[Segmento]) -> Option<&TipoScalare> {
        let mut cur = self;
        for seg in segmenti {
            cur = match (seg, cur) {
                (Segmento::Campo(c), Forma::Struttura(m)) => &m.iter().find(|(n, _)| n == c)?.1,
                (Segmento::Indice(i), Forma::Array(n, s, f)) if *i >= *s && *i - *s < *n => f,
                _ => return None,
            };
        }
        match cur {
            Forma::Scalare(t) => Some(t),
            _ => None,
        }
    }

    /// The indices of a path as written (`tstOff[5]` with `array_start: [5]`)
    /// → the positions inside the value (`[0]`). A segment that does not
    /// follow the form stays as it is, and an index out of the bounds becomes
    /// `usize::MAX`: `leggi` and `scrivi` then refuse the path, as for a
    /// member that does not exist.
    pub fn interni(&self, segmenti: &[Segmento]) -> Vec<Segmento> {
        let mut cur = Some(self);
        segmenti
            .iter()
            .map(|seg| match (seg, cur) {
                (Segmento::Campo(c), Some(Forma::Struttura(m))) => {
                    cur = m.iter().find(|(n, _)| n == c).map(|(_, f)| f);
                    seg.clone()
                }
                (Segmento::Indice(i), Some(Forma::Array(n, s, f))) => {
                    cur = Some(f);
                    if *i >= *s && *i - *s < *n {
                        Segmento::Indice(*i - *s)
                    } else {
                        Segmento::Indice(usize::MAX)
                    }
                }
                _ => {
                    cur = None;
                    seg.clone()
                }
            })
            .collect()
    }
}

/// Leaf or tag id → labels of its values (`value_labels`), for the roots, the
/// leaves of the types, and the elements of an array declared on the tag (they
/// take the labels of their tag). The twin of `descrizioniDeiTag` in
/// `editor/src/tag/forma.ts`.
pub fn etichette_dei_valori(
    tags: &[TagDef],
    types: &[TypeDef],
) -> HashMap<String, BTreeMap<i64, String>> {
    let mut out = HashMap::new();
    for t in tags {
        if let Some(l) = &t.value_labels {
            out.insert(t.id.clone(), l.clone());
        }
        let Ok(Some(forma)) = Forma::da_tag(t, types) else {
            continue;
        };
        for f in forma.foglie(&t.id, types) {
            let l = match &f.membro {
                Some(m) => m.value_labels.as_ref(),
                None => t.value_labels.as_ref(),
            };
            if let Some(l) = l {
                out.insert(f.percorso, l.clone());
            }
        }
    }
    out
}

/// The label of an integer value of the tag `id` (2 → «BLUE»), if it has one.
pub fn etichetta_del_valore<'a>(
    etichette: &'a HashMap<String, BTreeMap<i64, String>>,
    id: &str,
    v: &TagValue,
) -> Option<&'a str> {
    let n = match v {
        TagValue::Int(i) => *i,
        TagValue::Float(f) if f.fract() == 0.0 && f.is_finite() => *f as i64,
        _ => return None,
    };
    etichette.get(id)?.get(&n).map(String::as_str)
}

/// Un membro genera questa forma? Serve a ritrovare i metadati del membro
/// (scala, ruolo, storico) percorrendo la forma già costruita.
fn forma_del_membro_coincide(m: &Membro, f: &Forma, types: &[TypeDef]) -> bool {
    let base = match (&m.type_ref, &m.data_type) {
        (Some(t), _) => match Forma::da_type_ref(t, types, &mut Vec::new()) {
            Ok(x) => x,
            Err(_) => return false,
        },
        (None, Some(dt)) => match TipoScalare::parse(dt) {
            Some(t) => Forma::Scalare(t),
            None => return false,
        },
        (None, None) => return false,
    };
    matches!(
        Forma::con_array(base, m.array.as_deref(), m.array_start.as_deref()),
        Ok(x) if &x == f
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_labels_reach_the_leaves() {
        let tags: Vec<TagDef> = serde_yaml::from_str(
            r#"
- { id: col, data_type: i32, value_labels: { 0: RED, 2: BLUE } }
- { id: cols, data_type: i32, array: [2], array_start: [1], value_labels: { 1: GREEN } }
- { id: st, type_ref: S }
"#,
        )
        .unwrap();
        let types: Vec<TypeDef> = serde_yaml::from_str(
            "- { id: S, members: [ { name: color, data_type: i32, value_labels: { 2: BLUE } } ] }",
        )
        .unwrap();
        let e = etichette_dei_valori(&tags, &types);
        assert_eq!(
            etichetta_del_valore(&e, "col", &TagValue::Int(2)),
            Some("BLUE")
        );
        assert_eq!(etichetta_del_valore(&e, "col", &TagValue::Int(1)), None);
        assert_eq!(
            etichetta_del_valore(&e, "cols[2]", &TagValue::Int(1)),
            Some("GREEN")
        );
        assert_eq!(
            etichetta_del_valore(&e, "st.color", &TagValue::Int(2)),
            Some("BLUE")
        );
        assert_eq!(
            etichetta_del_valore(&e, "st.color", &TagValue::Str("2".into())),
            None
        );
    }

    fn tipi() -> Vec<TypeDef> {
        serde_yaml::from_str(
            r#"
- id: Pid
  members:
    - { name: kp, data_type: f32 }
    - { name: ki, data_type: f32 }
- id: Motore
  members:
    - { name: velocita, data_type: f32, unit: rpm, raw_min: 0, raw_max: 16384, eng_min: 0, eng_max: 3000, history_deadband: 0.5 }
    - { name: marcia, data_type: bool }
    - { name: allarmi, data_type: bool, array: [8] }
    - { name: pid, type_ref: Pid }
    - { name: nome, data_type: string(16), history: false }
"#,
        )
        .unwrap()
    }
    fn tag(yaml: &str) -> TagDef {
        serde_yaml::from_str(yaml).unwrap()
    }

    #[test]
    fn grammatica_dei_percorsi() {
        assert_eq!(
            parse_segmenti(".velocita"),
            Some(vec![Segmento::Campo("velocita".into())])
        );
        assert_eq!(
            parse_segmenti("[3].stato"),
            Some(vec![Segmento::Indice(3), Segmento::Campo("stato".into())])
        );
        assert_eq!(
            parse_segmenti("[1][2]"),
            Some(vec![Segmento::Indice(1), Segmento::Indice(2)])
        );
        assert_eq!(parse_segmenti(""), Some(vec![]));
        assert_eq!(parse_segmenti("velocita"), None);
        assert_eq!(parse_segmenti("[x]"), None);
        assert_eq!(parse_segmenti("..a"), None);
        assert_eq!(
            testo_segmenti(&parse_segmenti("[3].stato").unwrap()),
            "[3].stato"
        );
    }

    #[test]
    fn i_candidati_vanno_dal_prefisso_piu_lungo() {
        assert_eq!(
            candidati("a.b[2].c"),
            vec![("a.b[2]", ".c"), ("a.b", "[2].c"), ("a", ".b[2].c")]
        );
        assert_eq!(candidati("piatto"), Vec::<(&str, &str)>::new());
    }

    #[test]
    fn la_forma_di_una_istanza_e_le_sue_foglie() {
        let f = Forma::da_tag(&tag("{ id: motore1, type_ref: Motore }"), &tipi())
            .unwrap()
            .unwrap();
        let foglie = f.foglie("motore1", &tipi());
        let percorsi: Vec<&str> = foglie.iter().map(|x| x.percorso.as_str()).collect();
        assert_eq!(
            percorsi,
            [
                "motore1.velocita",
                "motore1.marcia",
                "motore1.allarmi[0]",
                "motore1.allarmi[1]",
                "motore1.allarmi[2]",
                "motore1.allarmi[3]",
                "motore1.allarmi[4]",
                "motore1.allarmi[5]",
                "motore1.allarmi[6]",
                "motore1.allarmi[7]",
                "motore1.pid.kp",
                "motore1.pid.ki",
                "motore1.nome",
            ]
        );
        assert_eq!(foglie[0].tipo, TipoScalare::F32);
        assert_eq!(
            foglie[0].membro.as_ref().unwrap().unit.as_deref(),
            Some("rpm")
        );
        assert_eq!(foglie[0].membro.as_ref().unwrap().raw_max, Some(16384.0));
        assert!(
            !foglie[12].membro.as_ref().unwrap().history,
            "nome è escluso dallo storico"
        );
        assert_eq!(foglie[10].tipo, TipoScalare::F32);
        // il valore iniziale ha la stessa forma
        let v = f.valore_iniziale();
        assert_eq!(
            leggi(&v, &parse_segmenti(".pid.kp").unwrap()),
            Some(&TagValue::Float(0.0))
        );
        assert_eq!(
            leggi(&v, &parse_segmenti(".allarmi[7]").unwrap()),
            Some(&TagValue::Bool(false))
        );
        assert_eq!(leggi(&v, &parse_segmenti(".allarmi[8]").unwrap()), None);
        assert_eq!(
            f.tipo_a(&parse_segmenti(".nome").unwrap()),
            Some(&TipoScalare::Stringa { max_len: Some(16) })
        );
        assert_eq!(f.tipo_a(&parse_segmenti(".pid").unwrap()), None);
    }

    #[test]
    fn array_di_strutture_e_matrici() {
        let v = Forma::da_tag(&tag("{ id: valvole, type_ref: Pid, array: [4] }"), &tipi())
            .unwrap()
            .unwrap();
        assert_eq!(v.foglie("valvole", &tipi()).len(), 8);
        assert_eq!(v.foglie("valvole", &tipi())[3].percorso, "valvole[1].ki");
        let m = Forma::da_tag(&tag("{ id: m, data_type: u16, array: [2, 3] }"), &tipi())
            .unwrap()
            .unwrap();
        let f = m.foglie("m", &tipi());
        assert_eq!(f.len(), 6);
        assert_eq!(f[4].percorso, "m[1][1]");
        assert!(f[0].membro.is_none());
        let mut val = m.valore_iniziale();
        scrivi(
            &mut val,
            &parse_segmenti("[1][2]").unwrap(),
            TagValue::Int(7),
        )
        .unwrap();
        assert_eq!(
            leggi(&val, &parse_segmenti("[1][2]").unwrap()),
            Some(&TagValue::Int(7))
        );
        assert!(scrivi(
            &mut val,
            &parse_segmenti("[2][0]").unwrap(),
            TagValue::Int(1)
        )
        .is_err());
        assert!(scrivi(&mut val, &parse_segmenti(".x").unwrap(), TagValue::Int(1)).is_err());
    }

    #[derive(serde::Deserialize)]
    struct Foglia_ {
        percorso: String,
        tipo: String,
    }
    #[derive(serde::Deserialize)]
    struct Caso {
        nome: String,
        types: Vec<TypeDef>,
        tag: TagDef,
        foglie: Vec<Foglia_>,
    }
    #[derive(serde::Deserialize)]
    struct CasoErrore {
        nome: String,
        types: Vec<TypeDef>,
        tag: TagDef,
        cita: String,
    }
    #[derive(serde::Deserialize)]
    struct FixtureForme {
        casi: Vec<Caso>,
        errori: Vec<CasoErrore>,
    }

    /// La stessa tabella di casi la legge l'editor
    /// (`editor/tests/formaTag.test.ts`): non una copia, **lo stesso
    /// file**. Due calcoli separati della forma divergono in silenzio, e la
    /// divergenza si vedrebbe come un tag che l'IDE offre e il runtime non ha.
    #[test]
    fn la_tabella_di_forme_condivisa_col_web() {
        let percorso = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../tests/fixtures/forme-tag.json"
        );
        let f: FixtureForme =
            serde_json::from_str(&std::fs::read_to_string(percorso).expect("fixture"))
                .expect("fixture valida");
        let mut rotti = Vec::new();
        for c in &f.casi {
            match Forma::da_tag(&c.tag, &c.types) {
                Err(e) => rotti.push(format!("  {}: errore inatteso ({e})", c.nome)),
                Ok(None) => {
                    if !c.foglie.is_empty() {
                        rotti.push(format!(
                            "  {}: nessuna forma, attese {} foglie",
                            c.nome,
                            c.foglie.len()
                        ));
                    }
                }
                Ok(Some(forma)) => {
                    let avute = forma.foglie(&c.tag.id, &c.types);
                    let attesi: Vec<(&str, &str)> = c
                        .foglie
                        .iter()
                        .map(|x| (x.percorso.as_str(), x.tipo.as_str()))
                        .collect();
                    let avuti: Vec<(String, String)> = avute
                        .iter()
                        .map(|x| (x.percorso.clone(), x.tipo.nome()))
                        .collect();
                    let avuti_ref: Vec<(&str, &str)> = avuti
                        .iter()
                        .map(|(p, t)| (p.as_str(), t.as_str()))
                        .collect();
                    if avuti_ref != attesi {
                        rotti.push(format!(
                            "  {}:\n    attese {attesi:?}\n    avute  {avuti_ref:?}",
                            c.nome
                        ));
                    }
                }
            }
        }
        for c in &f.errori {
            match Forma::da_tag(&c.tag, &c.types) {
                Err(e) if e.contains(&c.cita) => {}
                Err(e) => rotti.push(format!(
                    "  {}: l'errore non nomina «{}»: {e}",
                    c.nome, c.cita
                )),
                Ok(_) => rotti.push(format!("  {}: accettata, doveva essere un errore", c.nome)),
            }
        }
        assert!(
            rotti.is_empty(),
            "{} divergenze dalla fixture:\n{}",
            rotti.len(),
            rotti.join("\n")
        );
    }

    #[test]
    fn errori_di_forma() {
        assert!(Forma::da_tag(&tag("{ id: x, type_ref: Inesistente }"), &tipi()).is_err());
        assert!(Forma::da_tag(&tag("{ id: x, data_type: u16, array: [0] }"), &tipi()).is_err());
        assert_eq!(
            Forma::da_tag(&tag("{ id: piatto, data_type: f64 }"), &tipi()).unwrap(),
            None
        );
        let ciclo: Vec<TypeDef> = serde_yaml::from_str("- { id: A, members: [{ name: b, type_ref: B }] }\n- { id: B, members: [{ name: a, type_ref: A }] }").unwrap();
        let e = Forma::da_tag(&tag("{ id: x, type_ref: A }"), &ciclo).unwrap_err();
        assert!(e.contains("ciclo"), "{e}");
    }
    /// Un tipo che cambia mentre il runtime gira: la foglia nuova compare, le
    /// altre non perdono il valore che un PLC ci sta scrivendo. Senza questo
    /// la foglia restava invisibile fino al riavvio (misurato il 22-09-2026
    /// con un import CSV che aggiungeva un membro).
    #[test]
    fn riconcilia_tiene_i_valori_vivi_e_fa_nascere_i_membri_nuovi() {
        let prima: Vec<TypeDef> =
            serde_yaml::from_str("- id: M\n  members:\n    - { name: velocita, data_type: f32 }\n")
                .unwrap();
        let dopo: Vec<TypeDef> = serde_yaml::from_str(
            "- id: M\n  members:\n    - { name: velocita, data_type: f32 }\n    - { name: corrente, data_type: f32 }\n",
        )
        .unwrap();
        let tag = TagDef::nuovo("m1", "f32");
        let mut tag = tag;
        tag.type_ref = Some("M".into());

        let f1 = Forma::da_tag(&tag, &prima).unwrap().unwrap();
        let mut vivo = f1.valore_iniziale();
        // Il PLC scrive: la velocità vale 1500.
        if let TagValue::Struct(c) = &mut vivo {
            c.insert("velocita".into(), TagValue::Float(1500.0));
        }

        let f2 = Forma::da_tag(&tag, &dopo).unwrap().unwrap();
        let out = f2.riconcilia(&vivo);
        let TagValue::Struct(c) = &out else {
            panic!("{out:?}")
        };
        assert_eq!(c.get("velocita"), Some(&TagValue::Float(1500.0)));
        assert!(c.contains_key("corrente"), "il membro nuovo deve comparire");
    }

    /// Un membro che sparisce dal tipo sparisce dalle istanze, e un valore
    /// della forma sbagliata riparte dall'iniziale invece di restare storto.
    #[test]
    fn riconcilia_toglie_i_membri_spariti_e_raddrizza_le_forme_sbagliate() {
        let tipi: Vec<TypeDef> =
            serde_yaml::from_str("- id: M\n  members:\n    - { name: a, data_type: f32 }\n")
                .unwrap();
        let mut tag = TagDef::nuovo("m1", "f32");
        tag.type_ref = Some("M".into());
        let f = Forma::da_tag(&tag, &tipi).unwrap().unwrap();

        let vecchio = TagValue::Struct(
            [
                ("a".to_string(), TagValue::Float(3.0)),
                ("b".to_string(), TagValue::Float(9.0)),
            ]
            .into_iter()
            .collect(),
        );
        let TagValue::Struct(c) = f.riconcilia(&vecchio) else {
            panic!()
        };
        assert_eq!(c.get("a"), Some(&TagValue::Float(3.0)));
        assert!(!c.contains_key("b"), "un membro tolto dal tipo se ne va");

        // Uno scalare dove ora c'è una struttura: non c'è niente da tenere.
        assert!(matches!(
            f.riconcilia(&TagValue::Float(1.0)),
            TagValue::Struct(_)
        ));
    }

    /// Un array che si allunga tiene gli elementi che aveva.
    #[test]
    fn riconcilia_allunga_e_accorcia_gli_array() {
        let mut tag = TagDef::nuovo("v", "f32");
        tag.array = Some(vec![4]);
        let f = Forma::da_tag(&tag, &[]).unwrap().unwrap();
        let corto = TagValue::Array(vec![TagValue::Float(1.0), TagValue::Float(2.0)]);
        let TagValue::Array(v) = f.riconcilia(&corto) else {
            panic!()
        };
        assert_eq!(v.len(), 4);
        assert_eq!(v[1], TagValue::Float(2.0));

        tag.array = Some(vec![1]);
        let f = Forma::da_tag(&tag, &[]).unwrap().unwrap();
        let TagValue::Array(v) = f.riconcilia(&corto) else {
            panic!()
        };
        assert_eq!(v, vec![TagValue::Float(1.0)]);
    }
}

/// Chi può scrivere cosa (F3.1): percorso → ruolo minimo, dal tag e, per le
/// foglie di un'istanza, dal membro del tipo. È la mappa del `TagDb`
/// (`write_role_of`), e dal 04-11-2026 la legge anche il pannello LVGL per
/// disegnare il lucchetto sui comandi che chi guarda non può usare: una
/// regola, un posto.
pub fn soglie_di_scrittura(tags: &[TagDef], types: &[TypeDef]) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for t in tags {
        if let Some(r) = &t.write_min_role {
            out.insert(t.id.clone(), r.clone());
        }
        if let Ok(Some(f)) = Forma::da_tag(t, types) {
            for foglia in f.foglie(&t.id, types) {
                // The order (phase C3): the leaf of this instance, then the
                // member of the type; the root and Operator come after, in
                // `soglia_di_scrittura`.
                let istanza = t
                    .member_write_roles
                    .as_ref()
                    .and_then(|m| m.get(t.percorso_relativo(&foglia.percorso)).cloned());
                if let Some(r) = istanza.or_else(|| {
                    foglia
                        .membro
                        .as_ref()
                        .and_then(|m| m.write_min_role.clone())
                }) {
                    out.insert(foglia.percorso, r);
                }
            }
        }
    }
    out
}

/// Il ruolo che serve per scrivere `id`, come `write_role_of`: il suo (tag o
/// foglia), poi quello della radice se `id` è un percorso, poi `Operator`.
pub fn soglia_di_scrittura(soglie: &HashMap<String, String>, id: &str) -> String {
    if let Some(r) = soglie.get(id) {
        return r.clone();
    }
    if let Some(fine) = id.find(['.', '[']) {
        if let Some(r) = soglie.get(&id[..fine]) {
            return r.clone();
        }
    }
    "Operator".to_string()
}

#[cfg(test)]
mod soglie_tests {
    use super::*;

    /// Il membro vince sulla radice, la radice copre le foglie senza soglia,
    /// e senza niente vale Operator — come `write_role_of` del `TagDb`.
    #[test]
    fn la_soglia_del_membro_della_radice_e_quella_predefinita() {
        let types: Vec<TypeDef> = serde_yaml::from_str(
            "- { id: pompa, members: [{ name: comando, data_type: bool, write_min_role: Viewer }, { name: portata, data_type: f32 }] }",
        )
        .unwrap();
        let tags: Vec<TagDef> = serde_yaml::from_str(
            "- { id: p1, type_ref: pompa, write_min_role: Supervisor }\n- { id: p2, type_ref: pompa }\n- { id: luce, write_min_role: Viewer }\n- { id: x }",
        )
        .unwrap();
        let s = soglie_di_scrittura(&tags, &types);
        assert_eq!(soglia_di_scrittura(&s, "p1.comando"), "Viewer");
        assert_eq!(soglia_di_scrittura(&s, "p1.portata"), "Supervisor");
        assert_eq!(soglia_di_scrittura(&s, "p2.comando"), "Viewer");
        assert_eq!(soglia_di_scrittura(&s, "p2.portata"), "Operator");
        assert_eq!(soglia_di_scrittura(&s, "luce"), "Viewer");
        assert_eq!(soglia_di_scrittura(&s, "x"), "Operator");
    }

    /// Phase C3: the leaf of the instance wins over the member and the root,
    /// in both directions, and only on that instance.
    #[test]
    fn the_leaf_of_the_instance_wins_over_member_and_root() {
        let types: Vec<TypeDef> = serde_yaml::from_str(
            "- { id: pompa, members: [{ name: comando, data_type: bool, write_min_role: Viewer }, { name: portata, data_type: f32 }] }",
        )
        .unwrap();
        let tags: Vec<TagDef> = serde_yaml::from_str(
            "- { id: p1, type_ref: pompa, write_min_role: Supervisor, member_write_roles: { portata: Viewer, comando: Admin } }\n- { id: p2, type_ref: pompa }",
        )
        .unwrap();
        let s = soglie_di_scrittura(&tags, &types);
        assert_eq!(soglia_di_scrittura(&s, "p1.portata"), "Viewer");
        assert_eq!(soglia_di_scrittura(&s, "p1.comando"), "Admin");
        assert_eq!(soglia_di_scrittura(&s, "p2.portata"), "Operator");
        assert_eq!(soglia_di_scrittura(&s, "p2.comando"), "Viewer");
    }
}
