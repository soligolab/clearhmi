//! The bytes of the PLC → the values of SWS (all little endian, measured on
//! the PLX800 on 01-12-2026, `tmp/logiclab/tipi/dump.txt`).
//!
//! - TIME and TIME_OF_DAY: ms in 32 bits; LTIME and LTIME_OF_DAY: ns in 64
//!   bits. In SWS: an integer of ms.
//! - DATE and DATE_AND_TIME: s since 1970 in 32 bits; LDATE and
//!   LDATE_AND_TIME: ns since 1970 in 64 bits. They are clock times without a
//!   time zone (`DT#2026-12-01-12:34:56` is 12:34:56 in memory): SWS reads
//!   them as the local time of the panel (decision of the maintainer,
//!   01-12-2026) and keeps ms UTC, like every `datetime`.
//! - WSTRING: UTF-16LE closed by a zero.
//! - An enum: the number of its base type.
//! - A structure or a function block: a `Struct` with the names of the
//!   source; an array: an `Array`, one level for each dimension.

use std::collections::BTreeMap;

use chrono::{DateTime, LocalResult, NaiveDateTime, TimeZone};
use hmi_core::TagValue;

use crate::sym::{IecType, Layout, SymTable};

fn le<const N: usize>(b: &[u8]) -> Option<[u8; N]> {
    b.get(..N)?.try_into().ok()
}

/// A clock time of the PLC (seconds and nanoseconds since 1970, no time
/// zone) → ms UTC, read in the time zone `tz`.
pub fn clock_to_utc_ms<Tz: TimeZone>(tz: &Tz, secs: i64, nanos: u32) -> Option<i64> {
    let naive: NaiveDateTime = DateTime::from_timestamp(secs, nanos)?.naive_utc();
    let t = match tz.from_local_datetime(&naive) {
        LocalResult::Single(t) => t,
        // The hour that comes twice in autumn: the first one.
        LocalResult::Ambiguous(a, _) => a,
        // The hour that does not exist in spring: read it as UTC + the offset
        // of one hour later.
        LocalResult::None => tz.from_utc_datetime(&naive),
    };
    Some(t.timestamp_millis())
}

/// A scalar, with the time zone of the panel for the clock times.
pub fn decode_scalar<Tz: TimeZone>(tz: &Tz, ty: IecType, b: &[u8]) -> Option<TagValue> {
    Some(match ty {
        IecType::Bool => TagValue::Bool(*b.first()? != 0),
        IecType::Sint => TagValue::Int(*b.first()? as i8 as i64),
        IecType::Usint | IecType::Byte => TagValue::Int(*b.first()? as i64),
        IecType::Int => TagValue::Int(i16::from_le_bytes(le(b)?) as i64),
        IecType::Uint | IecType::Word => TagValue::Int(u16::from_le_bytes(le(b)?) as i64),
        IecType::Dint => TagValue::Int(i32::from_le_bytes(le(b)?) as i64),
        IecType::Udint | IecType::Dword | IecType::Time | IecType::Tod => {
            TagValue::Int(u32::from_le_bytes(le(b)?) as i64)
        }
        IecType::Lint | IecType::Ulint | IecType::Lword => {
            TagValue::Int(i64::from_le_bytes(le(b)?))
        }
        IecType::Real => TagValue::Float(f32::from_le_bytes(le(b)?) as f64),
        IecType::Lreal => TagValue::Float(f64::from_le_bytes(le(b)?)),
        IecType::Ltime | IecType::Ltod => TagValue::Int(i64::from_le_bytes(le(b)?) / 1_000_000),
        IecType::Date | IecType::Dt => {
            TagValue::Int(clock_to_utc_ms(tz, u32::from_le_bytes(le(b)?) as i64, 0)?)
        }
        IecType::Ldate | IecType::Ldt => {
            let ns = i64::from_le_bytes(le(b)?);
            TagValue::Int(clock_to_utc_ms(
                tz,
                ns.div_euclid(1_000_000_000),
                ns.rem_euclid(1_000_000_000) as u32,
            )?)
        }
        IecType::Str(_) => {
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            TagValue::Str(String::from_utf8_lossy(&b[..end]).into_owned())
        }
        IecType::WStr(_) => {
            let units: Vec<u16> = b
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&u| u != 0)
                .collect();
            TagValue::Str(String::from_utf16_lossy(&units))
        }
    })
}

/// Any layout: `b` starts at the value and has at least its size.
pub fn decode<Tz: TimeZone>(t: &SymTable, tz: &Tz, l: &Layout, b: &[u8]) -> Option<TagValue> {
    match l {
        Layout::Scalar(s) | Layout::Enum { base: s, .. } => decode_scalar(tz, *s, b),
        Layout::Compound(c) => {
            let c = t.compounds.get(c)?;
            let mut m = BTreeMap::new();
            for f in &c.fields {
                let sub = b.get(f.offset as usize..)?;
                m.insert(f.name.clone(), decode(t, tz, &f.layout, sub)?);
            }
            Some(TagValue::Struct(m))
        }
        Layout::Array { elem, dims } => {
            let first = dims.first()?;
            let inner = if dims.len() > 1 {
                Layout::Array {
                    elem: elem.clone(),
                    dims: dims[1..].to_vec(),
                }
            } else {
                (**elem).clone()
            };
            let step = t.size_of(&inner)? as usize;
            (0..first.count() as usize)
                .map(|i| decode(t, tz, &inner, b.get(i * step..)?))
                .collect::<Option<Vec<_>>>()
                .map(TagValue::Array)
        }
    }
}

/// A clock time of the panel (ms UTC) → seconds and nanoseconds of the clock
/// of the PLC (no time zone), read in the time zone `tz`. The inverse of
/// `clock_to_utc_ms`.
pub fn utc_ms_to_clock<Tz: TimeZone>(tz: &Tz, ms: i64) -> Option<(i64, u32)> {
    let utc = DateTime::from_timestamp_millis(ms)?;
    let local = utc.with_timezone(tz).naive_local();
    let t = local.and_utc();
    Some((t.timestamp(), t.timestamp_subsec_nanos()))
}

fn intero(v: &TagValue) -> Result<i64, String> {
    match v {
        TagValue::Int(i) => Ok(*i),
        TagValue::Bool(b) => Ok(*b as i64),
        TagValue::Float(f) if f.fract() == 0.0 && f.is_finite() => Ok(*f as i64),
        TagValue::Str(s) => s
            .trim()
            .parse()
            .map_err(|_| format!("«{s}» is not an integer")),
        v => Err(format!("{v:?} is not an integer")),
    }
}

fn reale(v: &TagValue) -> Result<f64, String> {
    match v {
        TagValue::Float(f) => Ok(*f),
        TagValue::Int(i) => Ok(*i as f64),
        TagValue::Bool(b) => Ok(*b as i64 as f64),
        TagValue::Str(s) => s
            .trim()
            .parse()
            .map_err(|_| format!("«{s}» is not a number")),
        v => Err(format!("{v:?} is not a number")),
    }
}

fn nei_limiti(n: i64, lo: i64, hi: i64) -> Result<i64, String> {
    if n < lo || n > hi {
        Err(format!("{n} is outside {lo}..{hi}"))
    } else {
        Ok(n)
    }
}

/// A value of SWS → the bytes of a scalar of the PLC (phase 2, writes). A
/// number outside the range of the type is refused, never cut; a string longer
/// than the type is cut to its length and closed by a zero.
pub fn encode_scalar<Tz: TimeZone>(tz: &Tz, ty: IecType, v: &TagValue) -> Result<Vec<u8>, String> {
    Ok(match ty {
        IecType::Bool => vec![match v {
            TagValue::Bool(b) => *b as u8,
            v => (intero(v)? != 0) as u8,
        }],
        IecType::Sint => vec![nei_limiti(intero(v)?, i8::MIN as i64, i8::MAX as i64)? as i8 as u8],
        IecType::Usint | IecType::Byte => vec![nei_limiti(intero(v)?, 0, u8::MAX as i64)? as u8],
        IecType::Int => (nei_limiti(intero(v)?, i16::MIN as i64, i16::MAX as i64)? as i16)
            .to_le_bytes()
            .to_vec(),
        IecType::Uint | IecType::Word => (nei_limiti(intero(v)?, 0, u16::MAX as i64)? as u16)
            .to_le_bytes()
            .to_vec(),
        IecType::Dint => (nei_limiti(intero(v)?, i32::MIN as i64, i32::MAX as i64)? as i32)
            .to_le_bytes()
            .to_vec(),
        IecType::Udint | IecType::Dword | IecType::Time | IecType::Tod => {
            (nei_limiti(intero(v)?, 0, u32::MAX as i64)? as u32)
                .to_le_bytes()
                .to_vec()
        }
        IecType::Lint | IecType::Ulint | IecType::Lword => intero(v)?.to_le_bytes().to_vec(),
        IecType::Real => (reale(v)? as f32).to_le_bytes().to_vec(),
        IecType::Lreal => reale(v)?.to_le_bytes().to_vec(),
        IecType::Ltime | IecType::Ltod => intero(v)?
            .checked_mul(1_000_000)
            .ok_or("too large")?
            .to_le_bytes()
            .to_vec(),
        IecType::Date | IecType::Dt => {
            let (s, _) = utc_ms_to_clock(tz, intero(v)?).ok_or("not a date")?;
            (nei_limiti(s, 0, u32::MAX as i64)? as u32)
                .to_le_bytes()
                .to_vec()
        }
        IecType::Ldate | IecType::Ldt => {
            let (s, ns) = utc_ms_to_clock(tz, intero(v)?).ok_or("not a date")?;
            s.checked_mul(1_000_000_000)
                .and_then(|x| x.checked_add(ns as i64))
                .ok_or("too large")?
                .to_le_bytes()
                .to_vec()
        }
        IecType::Str(n) => {
            let testo = match v {
                TagValue::Str(s) => s.clone(),
                v => crate::codec::testo(v),
            };
            let mut b: Vec<u8> = testo.into_bytes();
            // Cut on a character boundary.
            while b.len() > n as usize {
                b.pop();
                while !b.is_empty() && std::str::from_utf8(&b).is_err() {
                    b.pop();
                }
            }
            b.resize(n as usize + 1, 0);
            b
        }
        IecType::WStr(n) => {
            let testo = match v {
                TagValue::Str(s) => s.clone(),
                v => crate::codec::testo(v),
            };
            let mut u: Vec<u16> = testo.encode_utf16().take(n as usize).collect();
            u.resize(n as usize + 1, 0);
            u.iter().flat_map(|x| x.to_le_bytes()).collect()
        }
    })
}

fn testo(v: &TagValue) -> String {
    match v {
        TagValue::Int(i) => i.to_string(),
        TagValue::Float(f) => f.to_string(),
        TagValue::Bool(b) => b.to_string(),
        TagValue::Str(s) => s.clone(),
        v => format!("{v:?}"),
    }
}

/// A value for a layout: a scalar or an enum. A structure or an array is
/// written by its leaves, one at a time (phase 2): `None`.
pub fn encode<Tz: TimeZone>(tz: &Tz, l: &Layout, v: &TagValue) -> Option<Result<Vec<u8>, String>> {
    match l {
        Layout::Scalar(s) | Layout::Enum { base: s, .. } => Some(encode_scalar(tz, *s, v)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sym::tests::TEST2;
    use chrono::{FixedOffset, Utc};

    /// The bytes read on the PLX800 on 01-12-2026 (`dump.txt`), with the
    /// values the test program writes.
    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|h| u8::from_str_radix(h, 16).unwrap())
            .collect()
    }

    #[test]
    fn decodes_the_measured_bytes() {
        let t = SymTable::parse(TEST2).unwrap();
        let utc = Utc;
        let d = |sym: &str, bytes: &str| {
            let r = t.resolve(sym).unwrap();
            decode(&t, &utc, &r.layout, &hex(bytes)).unwrap()
        };
        assert_eq!(d("main.tstTime", "fc ce 38 00"), TagValue::Int(3_723_004));
        assert_eq!(
            d("main.tstLtime", "00 b7 54 d4 62 03 00 00"),
            TagValue::Int(3_723_004)
        );
        assert_eq!(d("main.tstTod", "95 2c b3 02"), TagValue::Int(45_296_789));
        assert_eq!(
            d("main.tstLtod", "40 8f 04 7b 32 29 00 00"),
            TagValue::Int(45_296_789)
        );
        // 2026-12-01, and 2026-12-01 12:34:56(.789), here in UTC
        assert_eq!(
            d("main.tstDate", "00 0e 0e 6b"),
            TagValue::Int(1_796_083_200_000)
        );
        assert_eq!(
            d("main.tstDt", "f0 be 0e 6b"),
            TagValue::Int(1_796_128_496_000)
        );
        assert_eq!(
            d("main.tstLdt", "40 8f 10 fe 59 21 ed 18"),
            TagValue::Int(1_796_128_496_789)
        );
        assert_eq!(
            d(
                "main.tstWstr",
                "43 00 69 00 61 00 6f 00 20 00 57 00 53 00 54 00 52 00 49 00 4e 00 47 00 00 00"
            ),
            TagValue::Str("Ciao WSTRING".into())
        );
        assert_eq!(
            d("main.tstUlint", "f2 2f ce 73 3a 0b 00 00"),
            TagValue::Int(12_345_678_901_234)
        );
        assert_eq!(d("main.tstCol", "02 00 00 00"), TagValue::Int(2));
        let m2 = d(
            "main.tstM2",
            "00 00 01 00 02 00 03 00 0a 00 0b 00 0c 00 0d 00 14 00 15 00 16 00 17 00",
        );
        let TagValue::Array(rows) = m2 else { panic!() };
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[1],
            TagValue::Array((10..14).map(TagValue::Int).collect())
        );
        let st = d(
            "main.tstSt",
            "2a 00 00 00 6f 75 74 65 72 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 \
             9a 2e 00 00 00 00 c0 3f 00 00 00 00 07 00 00 00 01 00 00 00",
        );
        let TagValue::Struct(st) = st else { panic!() };
        assert_eq!(st["id"], TagValue::Int(42));
        assert_eq!(st["name"], TagValue::Str("outer".into()));
        let TagValue::Struct(inner) = &st["inner"] else {
            panic!()
        };
        assert_eq!(inner["a"], TagValue::Int(0x2e9a));
        assert_eq!(inner["b"], TagValue::Float(1.5));
        assert_eq!(st["color"], TagValue::Int(1));
        let ton = d(
            "main.tstTon",
            "8c e3 05 00 01 00 00 00 d0 07 00 00 00 00 00 00 7d 05 00 00",
        );
        let TagValue::Struct(ton) = ton else { panic!() };
        assert_eq!(ton["PT"], TagValue::Int(2000));
        assert_eq!(ton["IN"], TagValue::Bool(true));
        assert_eq!(ton["ET"], TagValue::Int(1405));
    }

    #[test]
    fn encodes_what_it_decodes() {
        let utc = Utc;
        let cet = FixedOffset::east_opt(3600).unwrap();
        let rt = |tz: &FixedOffset, ty: IecType, v: TagValue| {
            let b = encode_scalar(tz, ty, &v).unwrap();
            assert_eq!(b.len(), ty.size() as usize, "{ty:?}");
            assert_eq!(decode_scalar(tz, ty, &b), Some(v), "{ty:?}");
        };
        let z = FixedOffset::east_opt(0).unwrap();
        rt(&z, IecType::Int, TagValue::Int(-1234));
        rt(&z, IecType::Udint, TagValue::Int(3_000_000_000));
        rt(&z, IecType::Bool, TagValue::Bool(true));
        rt(&z, IecType::Real, TagValue::Float(3.25));
        rt(&z, IecType::Ltime, TagValue::Int(3_723_004));
        rt(
            &cet,
            IecType::Dt,
            TagValue::Int(1_796_128_496_000 - 3_600_000),
        );
        rt(
            &cet,
            IecType::Ldt,
            TagValue::Int(1_796_128_496_789 - 3_600_000),
        );
        rt(&z, IecType::Str(20), TagValue::Str("Ciao".into()));
        rt(&z, IecType::WStr(20), TagValue::Str("Ciao àè".into()));
        // limits: refused, never cut
        assert!(encode_scalar(&utc, IecType::Int, &TagValue::Int(40000)).is_err());
        assert!(encode_scalar(&utc, IecType::Usint, &TagValue::Int(-1)).is_err());
        assert!(encode_scalar(&utc, IecType::Int, &TagValue::Float(1.5)).is_err());
        // a string longer than the type is cut and closed by a zero
        let b = encode_scalar(&utc, IecType::Str(3), &TagValue::Str("abcdef".into())).unwrap();
        assert_eq!(b, b"abc\0");
        let b = encode_scalar(&utc, IecType::Str(2), &TagValue::Str("aè".into())).unwrap();
        assert_eq!(b, b"a\0\0", "not half of a character");
    }

    #[test]
    fn reads_the_clock_times_in_the_time_zone_of_the_panel() {
        // 12:34:56 on the clock of the PLC, in Italy in winter = 11:34:56 UTC.
        let cet = FixedOffset::east_opt(3600).unwrap();
        assert_eq!(
            clock_to_utc_ms(&cet, 1_796_128_496, 0),
            Some(1_796_128_496_000 - 3_600_000)
        );
    }
}
