//! The database of the energy: `energy.db` in the folder of the project.
//!
//! Its own file, out of the retention of the history: the minutes are kept for
//! `minute_days`, then they become hours, kept for ever. The sums do not
//! change: compacting removes the detail inside the hour, not the energy. The
//! deploy keeps the file (it replaces only the design), and `*.db` is in the
//! `.gitignore` of the project.

use std::path::Path;

use rusqlite::{params, Connection};

/// The file in the folder of the project.
pub const FILE: &str = "energy.db";

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS minute (
    element   TEXT    NOT NULL,
    start_ms  INTEGER NOT NULL,
    kwh_in    REAL    NOT NULL,
    kwh_out   REAL    NOT NULL,
    covered_s REAL    NOT NULL,
    PRIMARY KEY (element, start_ms)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS hour (
    element   TEXT    NOT NULL,
    start_ms  INTEGER NOT NULL,
    kwh_in    REAL    NOT NULL,
    kwh_out   REAL    NOT NULL,
    covered_s REAL    NOT NULL,
    PRIMARY KEY (element, start_ms)
) WITHOUT ROWID;
-- The last value of each counter: after a restart the difference recovers
-- the energy of the time the runtime was off.
CREATE TABLE IF NOT EXISTS counter (
    element   TEXT    NOT NULL,
    direction TEXT    NOT NULL,
    value     REAL    NOT NULL,
    PRIMARY KEY (element, direction)
) WITHOUT ROWID;
"#;

/// One row: the energy of an element in a minute (or an hour).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Row {
    pub kwh_in: f64,
    pub kwh_out: f64,
    pub covered_s: f64,
}

impl Row {
    pub fn add(&mut self, o: Row) {
        self.kwh_in += o.kwh_in;
        self.kwh_out += o.kwh_out;
        self.covered_s += o.covered_s;
    }
}

/// Opens (and creates) the database.
pub fn open(dir: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(dir.join(FILE))?;
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
    c.execute_batch(SCHEMA)?;
    Ok(c)
}

/// The rows of a minute, in one transaction; a row that is there already (a
/// restart inside the same minute) adds up.
pub fn write_minute(
    c: &mut Connection,
    start_ms: i64,
    rows: &[(String, Row)],
) -> rusqlite::Result<()> {
    let tx = c.transaction()?;
    {
        let mut st = tx.prepare_cached(
            "INSERT INTO minute (element, start_ms, kwh_in, kwh_out, covered_s) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (element, start_ms) DO UPDATE SET
               kwh_in = kwh_in + excluded.kwh_in, kwh_out = kwh_out + excluded.kwh_out,
               covered_s = MIN(60, covered_s + excluded.covered_s)",
        )?;
        for (e, r) in rows {
            st.execute(params![e, start_ms, r.kwh_in, r.kwh_out, r.covered_s])?;
        }
    }
    tx.commit()
}

/// The last values of the counters.
pub fn write_counters(
    c: &mut Connection,
    values: &[(String, &'static str, f64)],
) -> rusqlite::Result<()> {
    let tx = c.transaction()?;
    {
        let mut st = tx.prepare_cached(
            "INSERT INTO counter (element, direction, value) VALUES (?1, ?2, ?3)
             ON CONFLICT (element, direction) DO UPDATE SET value = excluded.value",
        )?;
        for (e, d, v) in values {
            st.execute(params![e, d, v])?;
        }
    }
    tx.commit()
}

/// The last value of a counter, if saved.
pub fn read_counter(c: &Connection, element: &str, direction: &str) -> Option<f64> {
    c.query_row(
        "SELECT value FROM counter WHERE element = ?1 AND direction = ?2",
        params![element, direction],
        |r| r.get(0),
    )
    .ok()
}

/// The energy of an element from `from` to `to` (ms, `to` excluded), minutes
/// and hours together.
pub fn sum(c: &Connection, element: &str, from: i64, to: i64) -> Row {
    let mut out = Row::default();
    for table in ["minute", "hour"] {
        let q = format!(
            "SELECT COALESCE(SUM(kwh_in),0), COALESCE(SUM(kwh_out),0), COALESCE(SUM(covered_s),0)
             FROM {table} WHERE element = ?1 AND start_ms >= ?2 AND start_ms < ?3"
        );
        if let Ok(r) = c.query_row(&q, params![element, from, to], |r| {
            Ok(Row {
                kwh_in: r.get(0)?,
                kwh_out: r.get(1)?,
                covered_s: r.get(2)?,
            })
        }) {
            out.add(r);
        }
    }
    out
}

/// The minutes of an element from `from` to `to`.
pub fn minutes(c: &Connection, element: &str, from: i64, to: i64) -> Vec<(i64, Row)> {
    let Ok(mut st) = c.prepare_cached(
        "SELECT start_ms, kwh_in, kwh_out, covered_s FROM minute
         WHERE element = ?1 AND start_ms >= ?2 AND start_ms < ?3 ORDER BY start_ms",
    ) else {
        return Vec::new();
    };
    st.query_map(params![element, from, to], |r| {
        Ok((
            r.get(0)?,
            Row {
                kwh_in: r.get(1)?,
                kwh_out: r.get(2)?,
                covered_s: r.get(3)?,
            },
        ))
    })
    .map(|it| it.filter_map(Result::ok).collect())
    .unwrap_or_default()
}

/// The compaction: the minutes older than `before_ms` become hours (sums), and
/// go. Returns how many minutes became hours.
pub fn compact(c: &mut Connection, before_ms: i64) -> rusqlite::Result<usize> {
    let before = before_ms - before_ms.rem_euclid(3_600_000);
    let tx = c.transaction()?;
    tx.execute(
        "INSERT INTO hour (element, start_ms, kwh_in, kwh_out, covered_s)
         SELECT element, start_ms - (start_ms % 3600000), SUM(kwh_in), SUM(kwh_out), SUM(covered_s)
           FROM minute WHERE start_ms < ?1 GROUP BY element, start_ms - (start_ms % 3600000)
         ON CONFLICT (element, start_ms) DO UPDATE SET
           kwh_in = kwh_in + excluded.kwh_in, kwh_out = kwh_out + excluded.kwh_out,
           covered_s = covered_s + excluded.covered_s",
        params![before],
    )?;
    let n = tx.execute("DELETE FROM minute WHERE start_ms < ?1", params![before])?;
    tx.commit()?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_compaction_keeps_the_sums() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path()).unwrap();
        let h = 1_765_000_800_000_i64; // the start of an hour
        assert_eq!(h % 3_600_000, 0);
        for m in 0..60 {
            let r = Row {
                kwh_in: 0.01,
                kwh_out: 0.0,
                covered_s: 60.0,
            };
            write_minute(&mut c, h + m * 60_000, &[("tv".into(), r)]).unwrap();
        }
        let before = sum(&c, "tv", h, h + 3_600_000);
        assert!((before.kwh_in - 0.6).abs() < 1e-9);
        assert_eq!(compact(&mut c, h + 3_600_000).unwrap(), 60);
        let after = sum(&c, "tv", h, h + 3_600_000);
        assert!((after.kwh_in - before.kwh_in).abs() < 1e-9, "{after:?}");
        assert!(minutes(&c, "tv", h, h + 3_600_000).is_empty());
    }

    #[test]
    fn a_minute_written_twice_adds_up_and_the_counters_stay() {
        let d = tempfile::tempdir().unwrap();
        let mut c = open(d.path()).unwrap();
        let r = Row {
            kwh_in: 0.1,
            kwh_out: 0.0,
            covered_s: 30.0,
        };
        write_minute(&mut c, 60_000, &[("a".into(), r)]).unwrap();
        write_minute(&mut c, 60_000, &[("a".into(), r)]).unwrap();
        let s = sum(&c, "a", 0, 120_000);
        assert!((s.kwh_in - 0.2).abs() < 1e-9 && (s.covered_s - 60.0).abs() < 1e-9);
        write_counters(&mut c, &[("a".into(), "in", 123.4)]).unwrap();
        assert_eq!(read_counter(&c, "a", "in"), Some(123.4));
        assert_eq!(read_counter(&c, "a", "out"), None);
    }
}
