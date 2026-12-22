//! The project object style (`project.object_style`): one named style for all
//! the object types of a project.
//!
//! Precedence: **the field of the object → the table of the style → the
//! default of today**. A style only fills the fields that the object leaves
//! absent, with values that both engines already draw. A project without
//! `object_style` uses `classic`.
//!
//! The table is `editor/src/objectStyles.json`, one copy for the two
//! engines: the editor imports it, this module includes it. The twin is
//! `editor/src/objectStyle.ts`; the cases of
//! `tests/fixtures/object-styles.json` keep the two in step.
//! Plan: `docs/plans/2026-10-30-stile-grafico-di-progetto.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::{Map, Value};

/// The style of a project that names none.
pub const DEFAULT_STYLE: &str = "classic";

type TypeTable = BTreeMap<String, Value>;
type StyleTable = BTreeMap<String, TypeTable>;

#[derive(Deserialize)]
struct Tables {
    names: Vec<String>,
    /// Read by the test that forbids these values.
    #[cfg_attr(not(test), allow(dead_code))]
    #[serde(default)]
    web_only: BTreeMap<String, Vec<String>>,
    /// The types whose tone comes from the surface under them.
    #[serde(default)]
    tone_from_surface: Vec<String>,
    /// The types that count as a surface, and the field of their colour.
    #[serde(default)]
    surfaces: BTreeMap<String, String>,
    styles: BTreeMap<String, StyleTable>,
}

fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../editor/src/objectStyles.json"))
            .expect("objectStyles.json is valid")
    })
}

/// The names of the styles, in the order of the list in the IDE.
pub fn names() -> &'static [String] {
    &tables().names
}

pub fn is_known(name: &str) -> bool {
    tables().names.iter().any(|n| n == name)
}

/// The table in use: the one of `name`, or `classic` for a project without a
/// style or with a name that this version does not know.
fn style_table(name: Option<&str>) -> Option<&'static StyleTable> {
    let t = tables();
    name.and_then(|n| t.styles.get(n))
        .or_else(|| t.styles.get(DEFAULT_STYLE))
}

/// The page is dark, or its background is not a plain hex colour: the same
/// rule as `isDarkPage` of the editor (relative luminance, limit 0.5).
pub fn dark_page(background: Option<&str>) -> bool {
    let Some(h) = background.map(str::trim).and_then(|b| b.strip_prefix('#')) else {
        return true;
    };
    let full: String = match h.len() {
        3 => h.chars().flat_map(|c| [c, c]).collect(),
        6 => h.to_string(),
        _ => return true,
    };
    let mut lum = 0.0;
    for (i, k) in [0.2126, 0.7152, 0.0722].iter().enumerate() {
        let Ok(b) = u8::from_str_radix(&full[i * 2..i * 2 + 2], 16) else {
            return true;
        };
        let v = f64::from(b) / 255.0;
        let lin = if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        lum += k * lin;
    }
    lum <= 0.5
}

/// What the style says for one field: the value, or the member of the pair
/// for the tone of the page. `None`: the style leaves the default of today.
pub fn value(
    style: Option<&str>,
    obj_type: &str,
    field: &str,
    dark: bool,
) -> Option<&'static Value> {
    let rule = style_table(style)?.get(obj_type)?.get(field)?;
    let v = match rule {
        Value::Object(pair) => pair.get(if dark { "dark" } else { "light" })?,
        other => other,
    };
    (!v.is_null()).then_some(v)
}

/// The fields of a type that at least one style governs. The IDE does not
/// write their defaults into the file, so that a style can reach them.
pub fn governed(obj_type: &str) -> BTreeSet<&'static str> {
    tables()
        .styles
        .values()
        .filter_map(|s| s.get(obj_type))
        .flat_map(|t| t.keys().map(String::as_str))
        .collect()
}

/// The types whose engines draw `fill ?? bg_color` (rect, button, navbutton).
/// For the others `bg_color` is a surface of its own (the track of a progress
/// bar, the box of a gauge), and it must not stop the `fill` of the style.
/// Twin: `LEGACY_FILL_TYPES` in `objectStyle.ts`.
pub const LEGACY_FILL_TYPES: [&str; 3] = ["rect", "button", "navbutton"];

/// Fills the absent fields of one object, and of the objects it holds in its
/// grid cells and sub-cells.
pub fn apply(obj: &mut Map<String, Value>, style: Option<&str>, dark: bool) {
    let obj_type = obj.get("type").and_then(Value::as_str).map(str::to_string);
    if let Some(t) = obj_type.as_deref() {
        if let Some(table) = style_table(style).and_then(|s| s.get(t)) {
            // The object's own `bg_color`, read before the loop: a `bg_color`
            // that the style writes (the track of a progress bar, read first
            // in key order) must not stop its `fill`. As `legacyFill` in the IDE.
            let own_bg =
                LEGACY_FILL_TYPES.contains(&t) && obj.get("bg_color").is_some_and(|v| !v.is_null());
            for field in table.keys() {
                if obj.get(field).is_some_and(|v| !v.is_null()) {
                    continue;
                }
                // An old object keeps its colour in `bg_color`: the engines
                // draw `fill ?? bg_color`, and a `fill` from the style would
                // hide it. The same rule as `riempiPredefiniti` in the IDE.
                if field == "fill" && own_bg {
                    continue;
                }
                if let Some(v) = value(style, t, field, dark) {
                    obj.insert(field.clone(), v.clone());
                }
            }
        }
    }
    if let Some(Value::Array(cells)) = obj.get_mut("grid_cells") {
        for cell in cells.iter_mut().filter_map(Value::as_object_mut) {
            apply_cell(cell, style, dark);
        }
    }
}

fn apply_cell(cell: &mut Map<String, Value>, style: Option<&str>, dark: bool) {
    if let Some(child) = cell.get_mut("child").and_then(Value::as_object_mut) {
        apply(child, style, dark);
    }
    if let Some(sub) = cell.get_mut("sub").and_then(Value::as_object_mut) {
        for slot in ["a", "b"] {
            if let Some(entry) = sub.get_mut(slot).and_then(Value::as_object_mut) {
                apply_cell(entry, style, dark);
            }
        }
    }
}

/// The type takes the member of its pairs from the surface under it, not from
/// the page (`tone_from_surface` of the table: the clock on a header band).
pub fn tone_from_surface(obj_type: &str) -> bool {
    tables().tone_from_surface.iter().any(|t| t == obj_type)
}

/// `#rgb` or `#rrggbb`: the only colours that make a surface.
fn plain_hex(s: &str) -> bool {
    let Some(h) = s.trim().strip_prefix('#') else {
        return false;
    };
    matches!(h.len(), 3 | 6) && h.chars().all(|c| c.is_ascii_hexdigit())
}

/// `x`, `y`, `width`, `height` of an object, with a size above 0. The rotation
/// is not read: a rotated object counts with its rectangle as written.
fn rect_of(o: &Map<String, Value>) -> Option<(f64, f64, f64, f64)> {
    let n = |k: &str| o.get(k).and_then(Value::as_f64);
    let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
    (w > 0.0 && h > 0.0).then_some((x, y, w, h))
}

/// The plain colour that an object paints over its whole rectangle, or `None`
/// (not a surface type, hidden, a gradient, `none`, `var(...)`, absent).
/// Twin: `surfaceColour` in `objectStyle.ts`.
fn surface_colour<'a>(
    o: &'a Map<String, Value>,
    style: Option<&str>,
    dark: bool,
) -> Option<&'a str> {
    let t = o.get("type").and_then(Value::as_str)?;
    let field = tables().surfaces.get(t)?;
    if o.get("visible") == Some(&Value::Bool(false))
        || o.get("fill_gradient")
            .and_then(Value::as_str)
            .is_some_and(|g| !g.is_empty())
    {
        return None;
    }
    let present = |k: &str| o.get(k).filter(|v| !v.is_null());
    let v = match present(field) {
        Some(v) => v,
        None if field == "fill"
            && LEGACY_FILL_TYPES.contains(&t)
            && present("bg_color").is_some() =>
        {
            present("bg_color")?
        }
        // A `tone_from_surface` object carries the style of its own tone
        // already: the page tone would invent a box it does not paint.
        None if tone_from_surface(t) => return None,
        None => value(style, t, field, dark)?,
    };
    v.as_str().filter(|c| plain_hex(c))
}

/// The tone for a `tone_from_surface` object at `index` of `objects`, in the
/// order they are drawn: the last surface drawn before it that holds its
/// centre decides; none, the page. The objects before `index` carry the style
/// already (`apply_page` fills in order). Twin: `surfaceDarkAt` in `objectStyle.ts`.
pub fn surface_dark(objects: &[Value], index: usize, page_dark: bool, style: Option<&str>) -> bool {
    let Some((x, y, w, h)) = objects
        .get(index)
        .and_then(Value::as_object)
        .and_then(rect_of)
    else {
        return page_dark;
    };
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    for o in objects[..index].iter().rev().filter_map(Value::as_object) {
        let Some((sx, sy, sw, sh)) = rect_of(o) else {
            continue;
        };
        if cx < sx || cx > sx + sw || cy < sy || cy > sy + sh {
            continue;
        }
        if let Some(c) = surface_colour(o, style, page_dark) {
            return dark_page(Some(c));
        }
    }
    page_dark
}

/// Fills the objects of a composed page (the JSON a viewer receives), in the
/// order they are drawn (stable on `z_index`, as `sort_by_z` of the panel and
/// `sortByZ` of the web). A `tone_from_surface` object takes the tone of the
/// surface under it. The children of grids keep the page tone.
pub fn apply_page(page: &mut Value, style: Option<&str>) {
    let dark = dark_page(page.get("background").and_then(Value::as_str));
    let Some(Value::Array(objects)) = page.get_mut("objects") else {
        return;
    };
    let z = |v: &Value| v.get("z_index").and_then(Value::as_f64).unwrap_or(0.0);
    let mut order: Vec<usize> = (0..objects.len()).collect();
    order.sort_by(|&a, &b| z(&objects[a]).total_cmp(&z(&objects[b])));
    let mut drawn: Vec<Value> = order
        .iter()
        .map(|&i| std::mem::take(&mut objects[i]))
        .collect();
    for k in 0..drawn.len() {
        let t = drawn[k]
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let d = if tone_from_surface(t) {
            surface_dark(&drawn, k, dark, style)
        } else {
            dark
        };
        if let Some(o) = drawn[k].as_object_mut() {
            apply(o, style, d);
        }
    }
    for (k, &i) in order.iter().enumerate() {
        objects[i] = std::mem::take(&mut drawn[k]);
    }
}

/// Fills the objects of a faceplate opened as a window (LVGL panel): all take
/// the tone of the window, as the children of a faceplate do on the web.
pub fn apply_window(page: &mut Value, style: Option<&str>) {
    let dark = dark_page(page.get("background").and_then(Value::as_str));
    if let Some(Value::Array(objects)) = page.get_mut("objects") {
        for o in objects.iter_mut().filter_map(Value::as_object_mut) {
            apply(o, style, dark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        serde_json::from_str(include_str!(
            "../../../../tests/fixtures/object-styles.json"
        ))
        .unwrap()
    }

    #[test]
    fn the_tone_of_the_fixture() {
        for c in fixture()["tone"].as_array().unwrap() {
            assert_eq!(
                dark_page(c["background"].as_str()),
                c["dark"].as_bool().unwrap(),
                "{}",
                c["background"]
            );
        }
    }

    #[test]
    fn the_cases_of_the_fixture() {
        for c in fixture()["cases"].as_array().unwrap() {
            let mut obj = c["object"].as_object().unwrap().clone();
            let dark = dark_page(c["background"].as_str());
            apply(&mut obj, c["style"].as_str(), dark);
            // A null field of the case stays null when the style has no value:
            // compare as the IDE does, null = absent.
            obj.retain(|_, v| !v.is_null());
            assert_eq!(Value::Object(obj), c["expected"], "{}", c["name"]);
        }
    }

    #[test]
    fn the_surfaces_of_the_fixture() {
        for c in fixture()["surface"].as_array().unwrap() {
            let mut page = serde_json::json!({
                "background": c["background"],
                "objects": c["objects"],
            });
            apply_page(&mut page, c["style"].as_str());
            for (id, bg) in c["expected"].as_object().unwrap() {
                let o = page["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|o| o["id"] == id.as_str())
                    .unwrap();
                assert_eq!(&o["bg_color"], bg, "{}: {id}", c["name"]);
            }
        }
    }

    #[test]
    fn every_style_is_listed_and_classic_exists() {
        let t = tables();
        let keys: Vec<&String> = t.styles.keys().collect();
        let mut names: Vec<&String> = t.names.iter().collect();
        names.sort();
        assert_eq!(keys, names);
        assert!(is_known(DEFAULT_STYLE));
    }

    /// A style never chooses a value that only the web engine draws.
    #[test]
    fn no_style_chooses_a_web_only_value() {
        let t = tables();
        for (style, types) in &t.styles {
            for (typ, fields) in types {
                for (field, rule) in fields {
                    let Some(forbidden) = t.web_only.get(field) else {
                        continue;
                    };
                    let chosen: Vec<&Value> = match rule {
                        Value::Object(pair) => pair.values().collect(),
                        v => vec![v],
                    };
                    for v in chosen {
                        let s = v.as_str().unwrap_or_default().to_string();
                        assert!(
                            !forbidden.contains(&s),
                            "{style}.{typ}.{field} = {s} exists only on the web"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_governed_fields_are_the_union_of_the_styles() {
        assert!(governed("led").contains("on_color"));
        assert!(governed("image").is_empty());
    }
}
