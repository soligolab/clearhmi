//! The tree of the variables of a LogicLab PLC, for the discovery window of
//! the IDE (phase 2a, session 3): every variable with its layout, the fields
//! of the structures and function blocks, the element of the arrays, and the
//! SWS type each leaf becomes.
//!
//! Paths are relative so that the IDE builds the absolute path by
//! concatenation: a root has its full symbol (`cnt`, `main.tstSt`), a field
//! `.inner`, the element of an array `[*]` (the IDE puts the indices in place
//! of `*`, with the bounds of `dims`).

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use crate::sym::{IecType, Layout, SymTable};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Node {
    /// The name as written in the source (`tstSt`, `inner`, `PT`).
    pub name: String,
    /// The path relative to the parent; the full symbol for a root.
    pub rel: String,
    /// `scalar`, `enum`, `struct`, `fb` or `array`.
    pub kind: &'static str,
    /// The type as LogicLab writes it (`INT`, `swsOuter`, `ARRAY[5..9] OF DINT`).
    pub iec: String,
    /// Bytes in memory: one READ carries at most `transport::MAX_READ`.
    pub size: u32,
    /// The SWS `data_type` of a scalar or an enum (`i16`, `datetime`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sws: Option<&'static str>,
    /// The unit of a duration or a time of day (`ms`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<&'static str>,
    /// The labels of an enum: value → name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub labels: Option<BTreeMap<i64, String>>,
    /// The bounds of each dimension of an array: `[[5, 9]]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dims: Option<Vec<[i64; 2]>>,
    /// The element of an array.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elem: Option<Box<Node>>,
    /// The fields of a structure or of a function block.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    /// The name of the structure or function block type (`swsOuter`, `TON`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    /// Only on a root: the group of LogicLab, or the program of a local.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Only on a root: a variable of the system (hidden by default).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub system: bool,
}

/// The SWS `data_type` and unit of a scalar (decisions of the maintainer,
/// 01-12-2026: durations and times of day in ms, dates as `datetime`).
pub fn sws_type(t: IecType) -> (&'static str, Option<&'static str>) {
    match t {
        IecType::Bool => ("bool", None),
        IecType::Sint => ("i8", None),
        IecType::Usint | IecType::Byte => ("u8", None),
        IecType::Int => ("i16", None),
        IecType::Uint | IecType::Word => ("u16", None),
        IecType::Dint => ("i32", None),
        IecType::Udint | IecType::Dword => ("u32", None),
        IecType::Lint => ("i64", None),
        IecType::Ulint | IecType::Lword => ("u64", None),
        IecType::Real => ("f32", None),
        IecType::Lreal => ("f64", None),
        IecType::Time | IecType::Tod => ("u32", Some("ms")),
        IecType::Ltime | IecType::Ltod => ("i64", Some("ms")),
        IecType::Date | IecType::Ldate | IecType::Dt | IecType::Ldt => ("datetime", None),
        IecType::Str(_) | IecType::WStr(_) => ("string", None),
    }
}

fn iec_name(t: IecType) -> String {
    match t {
        IecType::Bool => "BOOL".into(),
        IecType::Sint => "SINT".into(),
        IecType::Usint => "USINT".into(),
        IecType::Byte => "BYTE".into(),
        IecType::Int => "INT".into(),
        IecType::Uint => "UINT".into(),
        IecType::Word => "WORD".into(),
        IecType::Dint => "DINT".into(),
        IecType::Udint => "UDINT".into(),
        IecType::Dword => "DWORD".into(),
        IecType::Lint => "LINT".into(),
        IecType::Ulint => "ULINT".into(),
        IecType::Lword => "LWORD".into(),
        IecType::Real => "REAL".into(),
        IecType::Lreal => "LREAL".into(),
        IecType::Time => "TIME".into(),
        IecType::Ltime => "LTIME".into(),
        IecType::Date => "DATE".into(),
        IecType::Ldate => "LDATE".into(),
        IecType::Tod => "TIME_OF_DAY".into(),
        IecType::Ltod => "LTIME_OF_DAY".into(),
        IecType::Dt => "DATE_AND_TIME".into(),
        IecType::Ldt => "LDATE_AND_TIME".into(),
        IecType::Str(n) => format!("STRING[{n}]"),
        IecType::WStr(n) => format!("WSTRING[{n}]"),
    }
}

/// The deepest nesting followed: a structure that contains itself through a
/// pointer is not possible in `PLC.sym.xml`, but a wrong file must not loop.
const MAX_DEPTH: usize = 16;

fn node(t: &SymTable, name: &str, rel: String, l: &Layout, depth: usize) -> Option<Node> {
    let mut n = Node {
        name: name.to_string(),
        rel,
        kind: "scalar",
        iec: String::new(),
        size: t.size_of(l)?,
        sws: None,
        unit: None,
        labels: None,
        dims: None,
        elem: None,
        children: vec![],
        type_name: None,
        group: None,
        system: false,
    };
    match l {
        Layout::Scalar(s) => {
            let (sws, unit) = sws_type(*s);
            n.iec = iec_name(*s);
            n.sws = Some(sws);
            n.unit = unit;
        }
        Layout::Enum { base, name: en } => {
            let e = t.enums.get(en)?;
            n.kind = "enum";
            n.iec = e.name.clone();
            n.sws = Some(sws_type(*base).0);
            n.labels = Some(e.values.iter().map(|(k, v)| (*v, k.clone())).collect());
        }
        Layout::Compound(c) => {
            let c = t.compounds.get(c)?;
            if depth >= MAX_DEPTH {
                return None;
            }
            n.kind = if c.fb { "fb" } else { "struct" };
            n.iec = c.name.clone();
            n.type_name = Some(c.name.clone());
            n.children = c
                .fields
                .iter()
                .filter_map(|f| node(t, &f.name, format!(".{}", f.name), &f.layout, depth + 1))
                .collect();
        }
        Layout::Array { elem, dims } => {
            if depth >= MAX_DEPTH {
                return None;
            }
            let e = node(t, name, "[*]".into(), elem, depth + 1)?;
            n.kind = "array";
            n.iec = format!(
                "ARRAY[{}] OF {}",
                dims.iter()
                    .map(|d| format!("{}..{}", d.lo, d.hi))
                    .collect::<Vec<_>>()
                    .join(", "),
                e.iec
            );
            n.dims = Some(dims.iter().map(|d| [d.lo, d.hi]).collect());
            n.elem = Some(Box::new(e));
        }
    }
    Some(n)
}

/// The roots: globals first, then the locals of each program, each group in
/// the order of the names. The variables that move at each start of LLExec
/// are left out (they cannot be read).
pub fn tree(t: &SymTable) -> Vec<Node> {
    let mut keys: Vec<&String> = t.vars.keys().collect();
    keys.sort_by_key(|k| (k.contains('.'), t.vars[*k].group.clone(), (*k).clone()));
    let mut seen = HashSet::new();
    keys.into_iter()
        .filter_map(|k| {
            let v = &t.vars[k];
            if !seen.insert(k) {
                return None;
            }
            let rel = match k.split_once('.') {
                Some(_) => format!("{}.{}", v.group, v.name),
                None => v.name.clone(),
            };
            let mut n = node(t, &v.name, rel, &v.layout, 0)?;
            n.group = Some(v.group.clone());
            n.system = v.system;
            Some(n)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sym::tests::TEST2;

    #[test]
    fn the_tree_of_sws_test2() {
        let t = SymTable::parse(TEST2).unwrap();
        let tree = tree(&t);
        let find = |rel: &str| {
            tree.iter()
                .find(|n| n.rel == rel)
                .unwrap_or_else(|| panic!("{rel}"))
        };
        let cnt = find("cnt");
        assert_eq!(
            (cnt.kind, cnt.sws, cnt.system),
            ("scalar", Some("i16"), false)
        );
        assert_eq!(cnt.group.as_deref(), Some("Global_vars"));
        assert!(find("sysTimer").system);
        let st = find("main.tstSt");
        assert_eq!(
            (st.kind, st.type_name.as_deref()),
            ("struct", Some("swsOuter"))
        );
        let inner = st.children.iter().find(|c| c.rel == ".inner").unwrap();
        assert_eq!(inner.children[1].rel, ".b");
        let color = st.children.iter().find(|c| c.rel == ".color").unwrap();
        assert_eq!(color.kind, "enum");
        assert_eq!(color.labels.as_ref().unwrap()[&2], "BLUE");
        let off = find("main.tstOff");
        assert_eq!(off.iec, "ARRAY[5..9] OF DINT");
        assert_eq!(off.size, 20);
        assert_eq!(st.size, 44);
        assert_eq!(off.dims, Some(vec![[5, 9]]));
        assert_eq!(off.elem.as_ref().unwrap().rel, "[*]");
        let ast = find("main.tstASt");
        assert_eq!(ast.elem.as_ref().unwrap().kind, "struct");
        let ton = find("main.tstTon");
        assert_eq!(ton.kind, "fb");
        let dt = find("main.tstDt");
        assert_eq!((dt.sws, dt.unit), (Some("datetime"), None));
        let time = find("main.tstTime");
        assert_eq!((time.sws, time.unit), (Some("u32"), Some("ms")));
        assert!(tree.iter().all(|n| n.rel != "FS_LastError"), "it moves");
        // the globals first
        let first_local = tree.iter().position(|n| n.rel.contains('.')).unwrap();
        assert!(tree[..first_local].iter().all(|n| !n.rel.contains('.')));
        // every path of the tree resolves
        for n in &tree {
            assert!(t.resolve(&n.rel).is_some(), "{}", n.rel);
        }
    }
}
