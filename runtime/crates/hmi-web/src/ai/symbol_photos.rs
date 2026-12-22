//! The photos of the symbol editor's assistant (plan
//! `docs/archive/2026-11-23-assistente-dei-simboli.md`, session 3).
//!
//! - T2a: candidate base photos, two a call; the person approves one in the
//!   chat with «Use as base».
//! - T2b: variants of the approved base, one for each step or state of the
//!   sheet (`photo.varies_with`), as edits of the base.
//! - T2c, code and not the model: where the photos go in the drawing.
//!
//! The photos are saved in the project's `images/` as they arrive, as «Genera
//! foto» did: they are paid for. A proposal carries only their names.

use hmi_core::simboli_prj::{Descrizione, Op};
use serde_json::{json, Map, Value};

use super::symbol_sheet::Sheet;

/// At most this many entries in a signal (the compiler's limit).
const MAX_ENTRIES: usize = 8;

/// One photo of this conversation.
#[derive(Debug, Clone)]
pub struct SymbolPhoto {
    pub id: String,
    /// The file in the project's `images/`.
    pub file: String,
    /// What the provider sent, trimmed: what a variant starts from.
    pub bytes: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// `None` for a base; the base it comes from for a variant.
    pub base: Option<String>,
    /// For a variant: `on`, `step-<i>` or `state-<i>`.
    pub key: Option<String>,
    /// Only a base: the person chose it with «Use as base».
    pub approved: bool,
}

/// «Use as base» on a base photo. One base at a time: choosing another one
/// replaces the choice. `false` for an unknown id or a variant.
pub fn approve(photos: &mut [SymbolPhoto], id: &str) -> bool {
    if !photos.iter().any(|p| p.id == id && p.base.is_none()) {
        return false;
    }
    for p in photos.iter_mut().filter(|p| p.base.is_none()) {
        p.approved = p.id == id;
    }
    true
}

/// The base the person approved, if any.
pub fn approved_base(photos: &[SymbolPhoto]) -> Option<&SymbolPhoto> {
    photos.iter().find(|p| p.base.is_none() && p.approved)
}

/// The variants of `base` made so far, as `(key, file)`; a key made twice
/// keeps the last one.
pub fn variants_of(photos: &[SymbolPhoto], base: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for p in photos.iter().filter(|p| p.base.as_deref() == Some(base)) {
        if let Some(k) = &p.key {
            out.retain(|(kk, _)| kk != k);
            out.push((k.clone(), p.file.clone()));
        }
    }
    out
}

/// The variants the base needs, from the sheet, as `(key, description)`.
/// The base is the state at rest (decision of the maintainer, 29-11-2026): off
/// for on/off, the first step, the first state. `descriptions`, when given,
/// win in their order; a step falls back to its own description.
pub fn wanted_variants(
    sheet: &Sheet,
    descriptions: &[String],
) -> Result<Vec<(String, String)>, String> {
    let photo = sheet
        .photo
        .as_ref()
        .ok_or("la scheda non ha una foto: prima `photo` nella scheda")?;
    let vw = photo.varies_with.as_ref().ok_or(
        "la foto della scheda non cambia con un ingresso (`varies_with`): non servono varianti",
    )?;
    let given = |i: usize| {
        descriptions
            .get(i)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };
    match vw.mode.as_str() {
        "on_off" => {
            let d = given(0).ok_or(
                "manca la descrizione della variante «acceso»: passala in `descriptions` (cosa \
                 cambia rispetto alla base spenta: fiamma, luci, display)",
            )?;
            Ok(vec![("on".into(), d)])
        }
        "steps" => {
            if vw.steps.len() < 2 {
                return Err("`varies_with.steps` ha meno di due gradini".into());
            }
            Ok(vw
                .steps
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, st)| {
                    (
                        format!("step-{i}"),
                        given(i - 1).unwrap_or(st.description.clone()),
                    )
                })
                .collect())
        }
        "states" => {
            let input = sheet
                .inputs
                .iter()
                .find(|x| x.id == vw.input)
                .ok_or_else(|| format!("l'ingresso «{}» non è nella scheda", vw.input))?;
            if input.states.len() < 2 {
                return Err(format!("l'ingresso «{}» ha meno di due stati", vw.input));
            }
            input
                .states
                .iter()
                .enumerate()
                .skip(1)
                .map(|(i, name)| {
                    given(i - 1)
                        .map(|d| (format!("state-{i}"), d))
                        .ok_or_else(|| {
                            format!(
                            "manca la descrizione dello stato «{name}»: passale in `descriptions`, \
                             una per stato dopo il primo"
                        )
                        })
                })
                .collect()
        }
        m => Err(format!("`varies_with.mode` «{m}» sconosciuto")),
    }
}

fn op(v: Value) -> Op {
    serde_json::from_value(v).expect("a well-formed op")
}

/// T2c: the approved base and its variants put into the drawing by code.
///
/// - No variation: the base in a fixed layer, under everything.
/// - A variation: a `signal` part with the id of the input, the base inside
///   it, and one entry per variant: `value_min` 0.5 for «on», the range of a
///   step, the index range and the name of a state. The base shows at rest.
///
/// The photos of a previous proposal are replaced, not doubled.
pub fn place(
    d: &mut Descrizione,
    sheet: &Sheet,
    base: &str,
    variants: &[(String, String)],
) -> Result<(), String> {
    let files: Vec<&str> = std::iter::once(base)
        .chain(variants.iter().map(|(_, f)| f.as_str()))
        .collect();
    d.ops
        .retain(|o| !matches!(o, Op::Image { src, .. } if files.contains(&src.as_str())));
    let image = op(json!({ "op": "image", "src": base,
        "geo": { "x": 0, "y": 0, "width": sheet.size.w, "height": sheet.size.h } }));
    let vw = sheet
        .photo
        .as_ref()
        .and_then(|p| p.varies_with.as_ref())
        .filter(|_| !variants.is_empty());
    let Some(vw) = vw else {
        d.ops.insert(0, image);
        return Ok(());
    };
    if d.ops
        .iter()
        .any(|o| matches!(o, Op::Parte { id, kind, .. } if *id == vw.input && kind != "signal"))
    {
        return Err(format!(
            "la foto cambia con «{0}», ma il disegno ha già una parte «{0}» che non è un segnale: \
             la foto ha bisogno di quell'ingresso. Ridisegna senza la parte «{0}», o cambia \
             `varies_with` nella scheda.",
            vw.input
        ));
    }
    // The signal part carries the input: an `ingresso` with the same id, or
    // the part of a previous proposal, goes.
    d.ops
        .retain(|o| !matches!(o, Op::Parte { id, .. } | Op::Ingresso { id } if *id == vw.input));
    let file_of = |k: &str| {
        variants
            .iter()
            .find(|(kk, _)| kk == k)
            .map(|(_, f)| f.clone())
    };
    let mut entries: Vec<Value> = Vec::new();
    match vw.mode.as_str() {
        "on_off" => {
            if let Some(f) = file_of("on") {
                entries.push(json!({ "value_min": 0.5, "image": f }));
            }
        }
        "steps" => {
            // With a blend the base needs its range too: the photo of the
            // second step fades in over it. No photo = the part as drawn.
            if let Some(st) = vw.steps.first().filter(|_| vw.blend) {
                entries.push(json!({ "value_min": st.min, "value_max": st.max }));
            }
            for (i, st) in vw.steps.iter().enumerate().skip(1) {
                if let Some(f) = file_of(&format!("step-{i}")) {
                    entries.push(json!({ "value_min": st.min, "value_max": st.max, "image": f }));
                }
            }
        }
        "states" => {
            let names = sheet
                .inputs
                .iter()
                .find(|x| x.id == vw.input)
                .map(|x| x.states.clone())
                .unwrap_or_default();
            for (i, name) in names.iter().enumerate().skip(1) {
                if let Some(f) = file_of(&format!("state-{i}")) {
                    // The tag may carry the index or the name of the state.
                    entries.push(json!({ "value_min": i, "value_max": i + 1, "image": f }));
                    entries.push(json!({ "value": name, "image": f }));
                }
            }
        }
        _ => {}
    }
    entries.truncate(MAX_ENTRIES);
    let mut geo = Map::new();
    geo.insert("entries".into(), Value::Array(entries));
    if vw.blend && vw.mode == "steps" {
        geo.insert("blend".into(), Value::Bool(true));
    }
    let mut head = vec![
        op(json!({ "op": "parte", "id": vw.input, "kind": "signal", "geo": geo })),
        image,
    ];
    // What follows must not fall into the photo's part.
    if !matches!(
        d.ops.first(),
        None | Some(Op::Statico) | Some(Op::Corpo) | Some(Op::Parte { .. })
    ) {
        head.push(op(json!({ "op": "statico" })));
    }
    d.ops.splice(0..0, head);
    Ok(())
}

/// An empty drawing for a photographic symbol, for `propose_symbol` when
/// nothing was drawn: the structure comes from the sheet, the photos from
/// [`place`]. Name and labels are the editor's when it applies.
pub fn empty_drawing(sheet: &Sheet) -> Descrizione {
    serde_json::from_value(json!({
        "slug": "photo", "w": sheet.size.w, "h": sheet.size.h, "tipo": "project",
        "body": "body-pump", "it": sheet.name, "en": sheet.name, "ops": []
    }))
    .expect("a well-formed description")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(photo: Value, inputs: Value) -> Sheet {
        super::super::symbol_sheet::read(&json!({
            "name": "Stufa", "size": { "w": 100, "h": 140 }, "style": "photo",
            "inputs": inputs, "photo": photo,
        }))
        .unwrap()
    }

    fn photo(id: &str, base: Option<&str>, key: Option<&str>) -> SymbolPhoto {
        SymbolPhoto {
            id: id.into(),
            file: format!("{id}.png"),
            bytes: vec![],
            w: 100,
            h: 140,
            base: base.map(str::to_string),
            key: key.map(str::to_string),
            approved: false,
        }
    }

    #[test]
    fn only_a_base_is_approved_and_one_at_a_time() {
        let mut p = vec![
            photo("a", None, None),
            photo("b", None, None),
            photo("a-on", Some("a"), Some("on")),
        ];
        assert!(!approve(&mut p, "a-on"), "a variant is not a base");
        assert!(!approve(&mut p, "zzz"));
        assert!(approve(&mut p, "a"));
        assert!(approve(&mut p, "b"));
        assert_eq!(approved_base(&p).map(|x| x.id.as_str()), Some("b"));
        assert!(!p[0].approved);
    }

    #[test]
    fn the_variants_come_from_the_sheet() {
        let on_off = sheet(
            json!({ "description": "stufa", "varies_with": { "input": "on", "mode": "on_off" } }),
            json!([{ "id": "on", "type": "bool" }]),
        );
        assert!(
            wanted_variants(&on_off, &[]).is_err(),
            "«on» needs a description"
        );
        assert_eq!(
            wanted_variants(&on_off, &["accesa, fiamma viva".into()]).unwrap(),
            vec![("on".to_string(), "accesa, fiamma viva".to_string())]
        );
        let steps = sheet(
            json!({ "description": "lago", "varies_with": { "input": "sun", "mode": "steps", "steps": [
                { "min": 0, "max": 10, "description": "notte" },
                { "min": 10, "max": 50, "description": "alba" },
                { "min": 50, "max": 101, "description": "giorno" } ] } }),
            json!([{ "id": "sun", "type": "number", "min": 0, "max": 100 }]),
        );
        let v = wanted_variants(&steps, &[]).unwrap();
        assert_eq!(
            v,
            vec![
                ("step-1".into(), "alba".into()),
                ("step-2".into(), "giorno".into())
            ]
        );
        let states = sheet(
            json!({ "description": "valvola", "varies_with": { "input": "mode", "mode": "states" } }),
            json!([{ "id": "mode", "type": "states", "states": ["chiusa", "aperta", "guasta"] }]),
        );
        assert!(wanted_variants(&states, &["aperta".into()])
            .unwrap_err()
            .contains("guasta"));
        assert_eq!(
            wanted_variants(&states, &["aperta".into(), "guasta".into()])
                .unwrap()
                .len(),
            2
        );
        let fixed = sheet(json!({ "description": "x" }), json!([]));
        assert!(wanted_variants(&fixed, &[]).is_err());
    }

    #[test]
    fn a_fixed_photo_goes_under_everything_and_compiles() {
        let s = sheet(json!({ "description": "stufa" }), json!([]));
        let mut d = empty_drawing(&s);
        place(&mut d, &s, "stufa.png", &[]).unwrap();
        assert!(matches!(&d.ops[0], Op::Image { src, .. } if src == "stufa.png"));
        let c = hmi_core::simboli_prj::compila_e_controlla(&d).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(c.voce["images"], json!(["stufa.png"]));
    }

    #[test]
    fn on_off_makes_a_signal_part_with_the_input_and_compiles() {
        let s = sheet(
            json!({ "description": "stufa", "varies_with": { "input": "on", "mode": "on_off" } }),
            json!([{ "id": "on", "type": "bool" }]),
        );
        let (d0, _) = super::super::symbol_sheet::complete(empty_drawing(&s), &s);
        let mut d = d0;
        assert!(d
            .ops
            .iter()
            .any(|o| matches!(o, Op::Ingresso { id } if id == "on")));
        place(&mut d, &s, "off.png", &[("on".into(), "on.png".into())]).unwrap();
        // Placed twice (a second proposal): the same, not doubled.
        place(&mut d, &s, "off.png", &[("on".into(), "on.png".into())]).unwrap();
        assert!(
            !d.ops
                .iter()
                .any(|o| matches!(o, Op::Ingresso { id } if id == "on")),
            "the signal part carries the input"
        );
        let parts = d
            .ops
            .iter()
            .filter(|o| matches!(o, Op::Parte { .. }))
            .count();
        assert_eq!(parts, 1);
        let c = hmi_core::simboli_prj::compila_e_controlla(&d).unwrap_or_else(|e| panic!("{e:?}"));
        let mut images: Vec<String> =
            serde_json::from_value(c.voce["images"].clone()).unwrap_or_default();
        images.sort();
        assert_eq!(
            images,
            ["off.png", "on.png"],
            "both photos travel with the manifest"
        );
        let s2 = c.simbolo().unwrap();
        let hmi_core::simboli_lib::ParteLib::Signal { entries, .. } = &s2.parts[0] else {
            panic!("{:?}", s2.parts)
        };
        assert_eq!(entries[0].value_min, Some(0.5));
        assert_eq!(entries[0].image.as_deref(), Some("on.png"));
    }

    #[test]
    fn steps_with_a_blend_give_the_base_its_range_and_set_blend() {
        let s = sheet(
            json!({ "description": "lago", "varies_with": { "input": "sun", "mode": "steps", "blend": true, "steps": [
                { "min": 0, "max": 10, "description": "notte" },
                { "min": 10, "max": 50, "description": "alba" },
                { "min": 50, "max": 101, "description": "giorno" } ] } }),
            json!([{ "id": "sun", "type": "number", "min": 0, "max": 100 }]),
        );
        let mut d = empty_drawing(&s);
        place(
            &mut d,
            &s,
            "night.png",
            &[
                ("step-1".into(), "dawn.png".into()),
                ("step-2".into(), "day.png".into()),
            ],
        )
        .unwrap();
        let Op::Parte { geo, .. } = &d.ops[0] else {
            panic!("{:?}", d.ops[0])
        };
        assert_eq!(geo["blend"], json!(true));
        assert_eq!(
            geo["entries"],
            json!([
            { "value_min": 0.0, "value_max": 10.0 },
            { "value_min": 10.0, "value_max": 50.0, "image": "dawn.png" },
            { "value_min": 50.0, "value_max": 101.0, "image": "day.png" }])
        );
        hmi_core::simboli_prj::compila_e_controlla(&d).unwrap_or_else(|e| panic!("{e:?}"));
    }

    #[test]
    fn steps_get_their_ranges_and_the_first_is_the_base() {
        let s = sheet(
            json!({ "description": "lago", "varies_with": { "input": "sun", "mode": "steps", "steps": [
                { "min": 0, "max": 10, "description": "notte" },
                { "min": 10, "max": 50, "description": "alba" },
                { "min": 50, "max": 101, "description": "giorno" } ] } }),
            json!([{ "id": "sun", "type": "number", "min": 0, "max": 100 }]),
        );
        let mut d = empty_drawing(&s);
        place(
            &mut d,
            &s,
            "night.png",
            &[
                ("step-1".into(), "dawn.png".into()),
                ("step-2".into(), "day.png".into()),
            ],
        )
        .unwrap();
        let Op::Parte { geo, .. } = &d.ops[0] else {
            panic!("{:?}", d.ops[0])
        };
        assert_eq!(
            geo["entries"],
            json!([
            { "value_min": 10.0, "value_max": 50.0, "image": "dawn.png" },
            { "value_min": 50.0, "value_max": 101.0, "image": "day.png" }])
        );
        hmi_core::simboli_prj::compila_e_controlla(&d).unwrap_or_else(|e| panic!("{e:?}"));
    }

    #[test]
    fn a_drawn_part_with_the_same_input_is_said_not_overwritten() {
        let s = sheet(
            json!({ "description": "pompa", "varies_with": { "input": "speed", "mode": "on_off" } }),
            json!([{ "id": "speed", "type": "bool" }]),
        );
        let mut d = empty_drawing(&s);
        d.ops.push(op(
            json!({ "op": "parte", "id": "speed", "kind": "rotor", "geo": { "cx": 50, "cy": 50 } }),
        ));
        let e = place(&mut d, &s, "b.png", &[("on".into(), "o.png".into())]).unwrap_err();
        assert!(e.contains("speed"), "{e}");
    }

    #[test]
    fn the_variants_of_a_base_keep_the_last_of_a_key() {
        let p = vec![
            photo("a", None, None),
            photo("a-on-1", Some("a"), Some("on")),
            photo("a-on-2", Some("a"), Some("on")),
            photo("b-on", Some("b"), Some("on")),
        ];
        assert_eq!(
            variants_of(&p, "a"),
            vec![("on".to_string(), "a-on-2.png".to_string())]
        );
    }
}
