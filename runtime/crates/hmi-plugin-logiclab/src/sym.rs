//! The symbol table of a LogicLab PLC (`PLC.sym.xml`): the address and the
//! layout of every variable, by name, down to the fields of the structures
//! and the elements of the arrays.
//!
//! Measured on the PLX800 with LLExec 3.2.46 (30-11 and 01-12-2026):
//! - `DataRelocation` is `none` and `Addr` is the true address in the process
//!   of LLExec; the globals are `GlobalVars/Var`, the locals of a program
//!   `Programs/Prog/Var`; names are upper case (`Name`), `OrigName` keeps the
//!   case of the source;
//! - `Structures/Stru` has `Size` and fields with `Addr="0x0[offset]"`;
//!   `FunctionBlocks/FBlock` has `FrameSize` and fields `VarI`, `VarO`, `Var`
//!   with `Addr="0x7[offset]"` (`VarExt` is not in the frame);
//! - an enum variable is its base type with `Range="<enum>"`; `Enums/Enum`
//!   has `baseType` and the values;
//! - arrays: `Dims="3,4"` from 0, or `idxMin<k>`/`idx<k>` for each dimension
//!   when a lower bound is not 0; elements in row order (the last index runs
//!   fastest); natural alignment, all little endian.

use std::collections::{HashMap, HashSet};

/// A scalar IEC type the source can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IecType {
    Bool,
    Sint,
    Usint,
    Byte,
    Int,
    Uint,
    Word,
    Dint,
    Udint,
    Dword,
    Lint,
    Ulint,
    Lword,
    Real,
    Lreal,
    /// Milliseconds in 32 bits.
    Time,
    /// Nanoseconds in 64 bits.
    Ltime,
    /// Seconds since 1970 in 32 bits, a clock time without a time zone.
    Date,
    /// Nanoseconds since 1970 in 64 bits, a clock time without a time zone.
    Ldate,
    /// Milliseconds since midnight in 32 bits.
    Tod,
    /// Nanoseconds since midnight in 64 bits.
    Ltod,
    /// Seconds since 1970 in 32 bits, a clock time without a time zone.
    Dt,
    /// Nanoseconds since 1970 in 64 bits, a clock time without a time zone.
    Ldt,
    /// A STRING of `n` characters: `n + 1` bytes, closed by a zero.
    Str(u32),
    /// A WSTRING of `n` characters: UTF-16LE, `2 * (n + 1)` bytes.
    WStr(u32),
}

impl IecType {
    pub fn parse(ty: &str, length: Option<u32>) -> Option<IecType> {
        Some(match ty {
            "BOOL" => IecType::Bool,
            "SINT" => IecType::Sint,
            "USINT" => IecType::Usint,
            "BYTE" => IecType::Byte,
            "INT" => IecType::Int,
            "UINT" => IecType::Uint,
            "WORD" => IecType::Word,
            "DINT" => IecType::Dint,
            "UDINT" => IecType::Udint,
            "DWORD" => IecType::Dword,
            "LINT" => IecType::Lint,
            "ULINT" => IecType::Ulint,
            "LWORD" => IecType::Lword,
            "REAL" => IecType::Real,
            "LREAL" => IecType::Lreal,
            "TIME" => IecType::Time,
            "LTIME" => IecType::Ltime,
            "DATE" => IecType::Date,
            "LDATE" => IecType::Ldate,
            "TIME_OF_DAY" | "TOD" => IecType::Tod,
            "LTIME_OF_DAY" | "LTOD" => IecType::Ltod,
            "DATE_AND_TIME" | "DT" => IecType::Dt,
            "LDATE_AND_TIME" | "LDT" => IecType::Ldt,
            "STRING" => IecType::Str(length.unwrap_or(80)),
            "WSTRING" => IecType::WStr(length.unwrap_or(80)),
            _ => return None,
        })
    }

    /// Bytes in memory.
    pub fn size(self) -> u32 {
        match self {
            IecType::Bool | IecType::Sint | IecType::Usint | IecType::Byte => 1,
            IecType::Int | IecType::Uint | IecType::Word => 2,
            IecType::Dint
            | IecType::Udint
            | IecType::Dword
            | IecType::Real
            | IecType::Time
            | IecType::Date
            | IecType::Tod
            | IecType::Dt => 4,
            IecType::Lint
            | IecType::Ulint
            | IecType::Lword
            | IecType::Lreal
            | IecType::Ltime
            | IecType::Ldate
            | IecType::Ltod
            | IecType::Ldt => 8,
            IecType::Str(n) => n + 1,
            IecType::WStr(n) => 2 * (n + 1),
        }
    }
}

/// One dimension of an array, with the bounds of the source (`ARRAY[5..9]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dim {
    pub lo: i64,
    pub hi: i64,
}

impl Dim {
    pub fn count(self) -> u64 {
        (self.hi - self.lo + 1).max(0) as u64
    }
}

/// How a value sits in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    Scalar(IecType),
    /// An enum: its base type, and the upper-case name of the enum.
    Enum {
        base: IecType,
        name: String,
    },
    /// A structure or a function block instance, by upper-case type name.
    Compound(String),
    Array {
        elem: Box<Layout>,
        dims: Vec<Dim>,
    },
}

/// A field of a structure or of a function block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// The name as written in the source (`inner`, `PT`).
    pub name: String,
    pub offset: u32,
    pub layout: Layout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compound {
    pub name: String,
    pub size: u32,
    /// True for a function block instance.
    pub fb: bool,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumDef {
    pub name: String,
    pub base: IecType,
    pub values: Vec<(String, i64)>,
}

/// A variable of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Var {
    pub addr: u64,
    pub layout: Layout,
    /// The name as written in the source.
    pub name: String,
    /// The group of LogicLab (`Global_vars`, `System_Timers`…), or the name
    /// of the program for a local.
    pub group: String,
    /// A variable of the system (on a data block of LLExec, or of the
    /// compiler): the discovery hides it by default.
    pub system: bool,
    /// SWS may write it (phase 2): a variable of the program, not of the
    /// system, without `Access="1"` (read only). The plugin also checks that
    /// the address is inside DATA or RETAIN.
    pub writable: bool,
}

#[derive(Debug, Default)]
pub struct SymTable {
    pub code_id: String,
    /// Upper-case name → variable. Locals as `PROGRAM.VAR`.
    pub vars: HashMap<String, Var>,
    /// Upper-case names of the variables on a data block that LLExec puts in
    /// memory it gets at each start (stack, heap): their `Addr` is the one of
    /// the start before the download, so they are not read.
    pub moving: HashSet<String>,
    /// Structures and function blocks, by upper-case name.
    pub compounds: HashMap<String, Compound>,
    /// Enums, by upper-case name.
    pub enums: HashMap<String, EnumDef>,
}

/// A path resolved down to memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolved {
    pub addr: u64,
    pub layout: Layout,
    pub size: u32,
    /// The variable the path starts from may be written (see `Var::writable`).
    pub writable: bool,
}

/// The 4 GiB window of the areas that the LLExec configuration fixes (DATA,
/// RETAIN, code, data blocks: on the PLX800 all in `0x7F75_xxxx_xxxx`).
/// Measured on 01-12-2026: the blocks 60040, 60041, 60200 and 60311 are at
/// `0xFFFF_xxxx_xxxx` in `PLC.sym.xml` and give EFAULT, or other bytes, after
/// a restart of LLExec (`DbRelocation="patch"`).
fn same_window(a: u64, b: u64) -> bool {
    a >> 32 == b >> 32
}

fn parse_addr(s: &str) -> Option<u64> {
    u64::from_str_radix(
        s.trim().trim_start_matches("0x").trim_start_matches("0X"),
        16,
    )
    .ok()
}

/// `0x0[24]` or `0x7[4]` → 24 or 4: the offset of a relative field.
fn parse_offset(s: &str) -> Option<u32> {
    let (_, rest) = s.split_once('[')?;
    rest.strip_suffix(']')?.trim().parse().ok()
}

/// The dimensions of a node: `Dims="3,4"` (from 0) or `idxMin<k>`/`idx<k>`.
fn dims_of(n: roxmltree::Node) -> Option<Vec<Dim>> {
    if let Some(d) = n.attribute("Dims") {
        let mut v = vec![];
        for c in d.split(',') {
            let c: i64 = c.trim().parse().ok()?;
            v.push(Dim { lo: 0, hi: c - 1 });
        }
        return Some(v);
    }
    let mut v = vec![];
    for k in 0.. {
        match (
            n.attribute(format!("idxMin{k}").as_str()),
            n.attribute(format!("idx{k}").as_str()),
        ) {
            (Some(lo), Some(hi)) => v.push(Dim {
                lo: lo.trim().parse().ok()?,
                hi: hi.trim().parse().ok()?,
            }),
            _ => break,
        }
    }
    if v.is_empty() {
        None
    } else {
        Some(v)
    }
}

/// The layout of a `Var` node, with the names of the compounds and enums known.
fn layout_of(
    n: roxmltree::Node,
    compounds: &HashSet<String>,
    enums: &HashMap<String, EnumDef>,
) -> Option<Layout> {
    let ty = n.attribute("Type")?;
    let length = n.attribute("length").and_then(|l| l.parse().ok());
    let base = if let Some(s) = IecType::parse(ty, length) {
        match n.attribute("Range").map(|r| r.to_ascii_uppercase()) {
            Some(r) if enums.contains_key(&r) => Layout::Enum { base: s, name: r },
            _ => Layout::Scalar(s),
        }
    } else if compounds.contains(&ty.to_ascii_uppercase()) {
        Layout::Compound(ty.to_ascii_uppercase())
    } else {
        return None;
    };
    Some(match dims_of(n) {
        Some(dims) => Layout::Array {
            elem: Box::new(base),
            dims,
        },
        None => base,
    })
}

impl SymTable {
    pub fn parse(xml: &str) -> Result<SymTable, String> {
        let doc = roxmltree::Document::parse(xml).map_err(|e| format!("PLC.sym.xml: {e}"))?;
        let root = doc.root_element();
        if root.attribute("isBigEndian") == Some("true") {
            return Err("a big-endian PLC is not supported".into());
        }
        if root
            .attribute("DataRelocation")
            .is_some_and(|r| r != "none")
        {
            return Err(format!(
                "DataRelocation {:?} is not supported",
                root.attribute("DataRelocation")
            ));
        }
        let mut t = SymTable {
            code_id: root.attribute("CodeId").unwrap_or("").to_string(),
            ..Default::default()
        };
        let section = |name: &str| root.children().find(|c| c.has_tag_name(name));

        // Enums first, then the names of the compounds, then their fields: a
        // field can be of any compound, in any order of the file.
        if let Some(es) = section("Enums") {
            for e in es.children().filter(|c| c.has_tag_name("Enum")) {
                let (Some(name), Some(base)) = (
                    e.attribute("Name"),
                    e.attribute("baseType")
                        .and_then(|b| IecType::parse(b, None)),
                ) else {
                    continue;
                };
                let values = e
                    .children()
                    .filter(|c| c.has_tag_name("Var"))
                    .filter_map(|v| {
                        Some((
                            v.attribute("OrigName").or(v.attribute("Name"))?.to_string(),
                            v.attribute("Value")?.trim().parse().ok()?,
                        ))
                    })
                    .collect();
                t.enums.insert(
                    name.to_ascii_uppercase(),
                    EnumDef {
                        name: e.attribute("OrigName").unwrap_or(name).to_string(),
                        base,
                        values,
                    },
                );
            }
        }
        let compound_nodes: Vec<(roxmltree::Node, bool)> = section("Structures")
            .into_iter()
            .flat_map(|s| s.children().filter(|c| c.has_tag_name("Stru")))
            .map(|n| (n, false))
            .chain(
                section("FunctionBlocks")
                    .into_iter()
                    .flat_map(|s| s.children().filter(|c| c.has_tag_name("FBlock")))
                    .map(|n| (n, true)),
            )
            .collect();
        let names: HashSet<String> = compound_nodes
            .iter()
            .filter_map(|(n, _)| n.attribute("Name").map(|s| s.to_ascii_uppercase()))
            .collect();
        for (n, fb) in &compound_nodes {
            let Some(name) = n.attribute("Name") else {
                continue;
            };
            let size = if *fb {
                n.attribute("FrameSize")
            } else {
                n.attribute("Size")
            }
            .and_then(|s| s.trim().parse().ok());
            let Some(size) = size else { continue };
            let fields = n
                .children()
                .filter(|c| matches!(c.tag_name().name(), "Var" | "VarI" | "VarO"))
                .filter_map(|f| {
                    Some(Field {
                        name: f.attribute("OrigName").or(f.attribute("Name"))?.to_string(),
                        offset: parse_offset(f.attribute("Addr")?)?,
                        layout: layout_of(f, &names, &t.enums)?,
                    })
                })
                .collect();
            t.compounds.insert(
                name.to_ascii_uppercase(),
                Compound {
                    name: n.attribute("OrigName").unwrap_or(name).to_string(),
                    size,
                    fb: *fb,
                    fields,
                },
            );
        }

        // The DATA area: the first global that is not on a data block.
        let data_base = root
            .descendants()
            .filter(|v| v.has_tag_name("Var") && v.attribute("OnDataBlock") != Some("true"))
            .filter(|v| {
                v.attribute("Attribs")
                    .is_none_or(|a| !a.contains("relative"))
            })
            .filter_map(|v| v.attribute("Addr").and_then(parse_addr))
            .find(|&a| a != 0);
        let var_of = |v: roxmltree::Node| -> Option<Var> {
            let addr = parse_addr(v.attribute("Addr")?)?;
            if addr == 0 {
                return None;
            }
            let name = v.attribute("OrigName").or(v.attribute("Name"))?.to_string();
            let group = v.attribute("Group").unwrap_or("").to_string();
            let system = v.attribute("OnDataBlock") == Some("true")
                || name.starts_with("$$")
                || group.starts_with("$$");
            Some(Var {
                addr,
                layout: layout_of(v, &names, &t.enums)?,
                writable: !system && v.attribute("Access").is_none_or(|a| a != "1"),
                system,
                name,
                group,
            })
        };
        let fixed = |v: &roxmltree::Node, var: &Var| {
            v.attribute("OnDataBlock") != Some("true")
                || data_base.is_some_and(|d| same_window(d, var.addr))
        };
        let mut vars = HashMap::new();
        let mut moving = HashSet::new();
        if let Some(g) = section("GlobalVars") {
            for v in g.children().filter(|c| c.has_tag_name("Var")) {
                if let (Some(name), Some(var)) = (v.attribute("Name"), var_of(v)) {
                    if fixed(&v, &var) {
                        vars.entry(name.to_ascii_uppercase()).or_insert(var);
                    } else {
                        moving.insert(name.to_ascii_uppercase());
                    }
                }
            }
        }
        if let Some(ps) = section("Programs") {
            for p in ps.children().filter(|c| c.has_tag_name("Prog")) {
                let Some(pn) = p.attribute("Name") else {
                    continue;
                };
                let prog = p.attribute("OrigName").unwrap_or(pn).to_string();
                for v in p.children().filter(|c| c.has_tag_name("Var")) {
                    if let (Some(name), Some(mut var)) = (v.attribute("Name"), var_of(v)) {
                        var.group = prog.clone();
                        vars.insert(format!("{pn}.{name}").to_ascii_uppercase(), var);
                    }
                }
            }
        }
        t.vars = vars;
        t.moving = moving;
        Ok(t)
    }

    /// Bytes of a layout in memory; `None` for a compound the table does not
    /// know.
    pub fn size_of(&self, l: &Layout) -> Option<u32> {
        Some(match l {
            Layout::Scalar(s) | Layout::Enum { base: s, .. } => s.size(),
            Layout::Compound(c) => self.compounds.get(c)?.size,
            Layout::Array { elem, dims } => {
                let n: u64 = dims.iter().map(|d| d.count()).product();
                u32::try_from(n * u64::from(self.size_of(elem)?)).ok()?
            }
        })
    }

    /// True when the first name of the path is a variable that moves at each
    /// start of LLExec (see `moving`).
    pub fn is_moving(&self, symbol: &str) -> bool {
        matches!(parse_path(symbol).as_deref(), Some([Seg::Name(n), ..]) if self.moving.contains(n))
    }

    /// A symbol of the project → address and layout. Accepted forms: `cnt`,
    /// `main.swsReal` (a local), `tstSt.inner.a`, `arr[3]`, `tstM2[1,2]` or
    /// `tstM2[1][2]` (the indices of the source: `tstOff[5]` for
    /// `ARRAY[5..9]`), `tstASt[1].name`. Fewer indices than dimensions give
    /// the sub-array.
    pub fn resolve(&self, symbol: &str) -> Option<Resolved> {
        let segs = parse_path(symbol)?;
        let mut it = segs.into_iter().peekable();
        let Some(Seg::Name(first)) = it.next() else {
            return None;
        };
        let var = match self.vars.get(&first) {
            Some(v) => v,
            None => {
                // `PROGRAM.VAR`
                let Some(Seg::Name(second)) = it.next() else {
                    return None;
                };
                self.vars.get(&format!("{first}.{second}"))?
            }
        };
        let mut addr = var.addr;
        let mut layout = var.layout.clone();
        while let Some(seg) = it.next() {
            match seg {
                Seg::Name(f) => {
                    let Layout::Compound(c) = &layout else {
                        return None;
                    };
                    let field = self
                        .compounds
                        .get(c)?
                        .fields
                        .iter()
                        .find(|x| x.name.eq_ignore_ascii_case(&f))?;
                    addr += u64::from(field.offset);
                    layout = field.layout.clone();
                }
                Seg::Index(mut idx) => {
                    // `[1][2]` is the same as `[1,2]`.
                    while let Some(Seg::Index(more)) = it.peek() {
                        idx.extend_from_slice(more);
                        it.next();
                    }
                    let Layout::Array { elem, dims } = &layout else {
                        return None;
                    };
                    if idx.len() > dims.len() {
                        return None;
                    }
                    let elem_size = u64::from(self.size_of(elem)?);
                    let mut stride: u64 =
                        elem_size * dims[idx.len()..].iter().map(|d| d.count()).product::<u64>();
                    let mut off = 0u64;
                    for (k, &i) in idx.iter().enumerate().rev() {
                        let d = dims[k];
                        if i < d.lo || i > d.hi {
                            return None;
                        }
                        off += (i - d.lo) as u64 * stride;
                        stride *= d.count();
                    }
                    addr += off;
                    layout = if idx.len() == dims.len() {
                        (**elem).clone()
                    } else {
                        Layout::Array {
                            elem: elem.clone(),
                            dims: dims[idx.len()..].to_vec(),
                        }
                    };
                }
            }
        }
        let size = self.size_of(&layout)?;
        Some(Resolved {
            addr,
            layout,
            size,
            writable: var.writable,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Seg {
    Name(String),
    Index(Vec<i64>),
}

/// `a.b[1,2][3].c` → names (upper case) and index groups.
fn parse_path(s: &str) -> Option<Vec<Seg>> {
    let mut out = vec![];
    let mut rest = s.trim();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix('.') {
            rest = r;
            continue;
        }
        if let Some(r) = rest.strip_prefix('[') {
            let (inside, after) = r.split_once(']')?;
            let idx = inside
                .split(',')
                .map(|x| x.trim().parse::<i64>().ok())
                .collect::<Option<Vec<_>>>()?;
            out.push(Seg::Index(idx));
            rest = after;
            continue;
        }
        let end = rest.find(['.', '[']).unwrap_or(rest.len());
        let name = rest[..end].trim();
        if name.is_empty() {
            return None;
        }
        out.push(Seg::Name(name.to_ascii_uppercase()));
        rest = &rest[end..];
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const XML: &str = r#"<?xml version="1.0"?>
<LLSymbolTable CodeId="0x34DA69E4" DataRelocation="none" is64bit="true" isBigEndian="false">
 <GlobalVars>
  <Var Name="CNT" OrigName="cnt" Type="INT" Addr="0x7F7571000014"/>
  <Var Name="ARR" OrigName="arr" Type="INT" Addr="0x7F757100005A" Dims="10"/>
  <Var Name="X" Type="PLC_STATUS" Addr="0x7F758100B2C8"/>
  <Var Name="SYSTIMER" Type="UDINT" Addr="0x7F758100B2C8" OnDataBlock="true"/>
  <Var Name="SYSALARMCOUNT" Type="UINT" Addr="0xFFFFBAC11528" OnDataBlock="true"/>
 </GlobalVars>
 <Programs>
  <Prog Name="MAIN">
   <Var Name="SWSREAL" Type="REAL" Addr="0x7F7571000030"/>
   <Var Name="SWSSTRING" Type="STRING" Addr="0x7F7571000044" length="20"/>
  </Prog>
 </Programs>
</LLSymbolTable>"#;

    /// The table of the test program of the maintainer (`sws_test2`,
    /// 01-12-2026, without the library functions and the descriptions):
    /// structures, a function block, an enum, arrays with two and three
    /// dimensions and with lower bounds that are not 0.
    pub(crate) const TEST2: &str = include_str!("../tests/data/sws_test2.sym.xml");

    #[test]
    fn resolves_globals_locals_and_arrays() {
        let t = SymTable::parse(XML).unwrap();
        let r = |s: &str| t.resolve(s).map(|r| (r.addr, r.layout));
        assert_eq!(t.code_id, "0x34DA69E4");
        assert_eq!(
            r("cnt"),
            Some((0x7F7571000014, Layout::Scalar(IecType::Int)))
        );
        assert_eq!(
            r("main.swsReal"),
            Some((0x7F7571000030, Layout::Scalar(IecType::Real)))
        );
        assert_eq!(
            r("Main.SwsString"),
            Some((0x7F7571000044, Layout::Scalar(IecType::Str(20))))
        );
        assert_eq!(
            r("arr[3]"),
            Some((0x7F757100005A + 6, Layout::Scalar(IecType::Int)))
        );
        assert_eq!(t.resolve("arr").map(|r| r.size), Some(20));
        assert_eq!(r("arr[10]"), None);
        assert_eq!(r("x"), None, "a type the source cannot read");
        assert_eq!(r("nope"), None);
    }

    #[test]
    fn refuses_data_blocks_outside_the_fixed_areas() {
        let t = SymTable::parse(XML).unwrap();
        assert_eq!(t.resolve("sysTimer").map(|r| r.addr), Some(0x7F758100B2C8));
        assert_eq!(t.resolve("sysTimer").map(|r| r.writable), Some(false));
        assert_eq!(t.resolve("cnt").map(|r| r.writable), Some(true));
        assert_eq!(t.resolve("sysAlarmCount"), None);
        assert!(t.is_moving("sysAlarmCount"));
        assert!(!t.is_moving("cnt"));
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        assert!(SymTable::parse(r#"<LLSymbolTable isBigEndian="true"/>"#).is_err());
        assert!(SymTable::parse(r#"<LLSymbolTable DataRelocation="patch"/>"#).is_err());
    }

    #[test]
    fn resolves_the_types_of_sws_test2() {
        let t = SymTable::parse(TEST2).unwrap();
        let r = |s: &str| t.resolve(s).unwrap_or_else(|| panic!("{s}"));
        // structure: name at 4, inner at 24, vals at 32, color at 40
        assert_eq!(r("main.tstSt").size, 44);
        assert_eq!(r("main.tstSt.name").addr, 0x7F7571000164 + 4);
        assert_eq!(r("main.tstSt.inner.b").addr, 0x7F7571000164 + 24 + 4);
        assert_eq!(r("main.tstSt.vals[2]").addr, 0x7F7571000164 + 32 + 4);
        assert_eq!(
            r("main.tstSt.color").layout,
            Layout::Enum {
                base: IecType::Dint,
                name: "SWSCOLOR".into()
            }
        );
        // array of structures
        assert_eq!(r("main.tstASt[1].inner.a").addr, 0x7F7571000190 + 44 + 24);
        // two and three dimensions, row order, bounds of the source
        assert_eq!(r("main.tstM2[1,2]").addr, 0x7F7571000104 + (4 + 2) * 2);
        assert_eq!(r("main.tstM2[1][2]").addr, r("main.tstM2[1,2]").addr);
        // The middle index is at its lower bound: it adds nothing.
        assert_eq!(
            r("main.tstM3[2,1,3]").addr,
            0x7F7571000120 + (2 * 3 + 2) * 4
        );
        assert_eq!(r("main.tstM3[2]").size, 2 * 3 * 4, "a sub-array");
        assert_eq!(r("main.tstOff[5]").addr, 0x7F7571000150);
        assert_eq!(r("main.tstOff[9]").addr, 0x7F7571000150 + 16);
        assert!(t.resolve("main.tstOff[4]").is_none());
        // function block
        assert_eq!(r("main.tstTon").size, 20);
        assert_eq!(r("main.tstTon.PT").addr, 0x7F75710001EC + 8);
        assert_eq!(r("main.tstTon.ET").addr, 0x7F75710001EC + 16);
        // the other types
        assert_eq!(r("main.tstWstr").layout, Layout::Scalar(IecType::WStr(20)));
        assert_eq!(r("main.tstLdt").layout, Layout::Scalar(IecType::Ldt));
        let col = t.enums.get("SWSCOLOR").unwrap();
        assert_eq!(col.values[2], ("BLUE".to_string(), 2));
    }
}
