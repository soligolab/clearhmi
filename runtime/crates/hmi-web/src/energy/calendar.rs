//! The periods of the energy in the local time of the panel, with the daylight
//! saving time: a day has 23, 24 or 25 hours, a month its own days.
//!
//! The runtime uses the zone of its process (`chrono::Local`; the quadlet gives
//! the container `Timezone=local`), as the clock of the pages does.

use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, TimeZone};

/// What a bucket of a series covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grain {
    Minute,
    Hour,
    Day,
    Month,
    Year,
}

impl Grain {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "minute" => Self::Minute,
            "hour" => Self::Hour,
            "day" => Self::Day,
            "month" => Self::Month,
            "year" => Self::Year,
            _ => return None,
        })
    }
}

/// The instant of a local wall time; a time the change to summer time skips
/// moves one hour on, a repeated one takes the first.
fn at(naive: NaiveDateTime) -> i64 {
    match Local.from_local_datetime(&naive) {
        chrono::LocalResult::Single(t) => t.timestamp_millis(),
        chrono::LocalResult::Ambiguous(a, _) => a.timestamp_millis(),
        chrono::LocalResult::None => at(naive + chrono::Duration::hours(1)),
    }
}

fn midnight(d: NaiveDate) -> i64 {
    at(d.and_hms_opt(0, 0, 0).expect("midnight"))
}

fn local_date(ms: i64) -> NaiveDate {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.date_naive())
        .unwrap_or_default()
}

/// The start of the bucket of `grain` that holds `ms`.
pub fn start_of(grain: Grain, ms: i64) -> i64 {
    match grain {
        Grain::Minute => ms - ms.rem_euclid(60_000),
        // In a zone a whole number of hours from UTC (Italy), a local hour starts
        // with a UTC hour, also on the days of the change of time.
        Grain::Hour => ms - ms.rem_euclid(3_600_000),
        Grain::Day => midnight(local_date(ms)),
        Grain::Month => {
            let d = local_date(ms);
            midnight(NaiveDate::from_ymd_opt(d.year(), d.month(), 1).expect("first of the month"))
        }
        Grain::Year => {
            let d = local_date(ms);
            midnight(NaiveDate::from_ymd_opt(d.year(), 1, 1).expect("first of the year"))
        }
    }
}

/// The start of the bucket after the one that starts at `start`.
pub fn next(grain: Grain, start: i64) -> i64 {
    match grain {
        Grain::Minute => start + 60_000,
        // An hour is an hour, also across the change of time.
        Grain::Hour => start + 3_600_000,
        Grain::Day => {
            let d = local_date(start);
            midnight(d.succ_opt().expect("next day"))
        }
        Grain::Month => {
            let d = local_date(start);
            let (y, m) = if d.month() == 12 {
                (d.year() + 1, 1)
            } else {
                (d.year(), d.month() + 1)
            };
            midnight(NaiveDate::from_ymd_opt(y, m, 1).expect("next month"))
        }
        Grain::Year => {
            let d = local_date(start);
            midnight(NaiveDate::from_ymd_opt(d.year() + 1, 1, 1).expect("next year"))
        }
    }
}

/// The start of the bucket before the one that starts at `start`.
pub fn previous(grain: Grain, start: i64) -> i64 {
    start_of(grain, start - 1)
}

/// The buckets of `grain` from `from` to `to`: `(start, end)`.
pub fn buckets(grain: Grain, from: i64, to: i64) -> Vec<(i64, i64)> {
    let mut out = Vec::new();
    let mut s = start_of(grain, from);
    while s < to && out.len() < 100_000 {
        let e = next(grain, s);
        out.push((s, e));
        s = e;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_starts_at_local_midnight_and_the_next_follows() {
        let now = chrono::Utc::now().timestamp_millis();
        let d = start_of(Grain::Day, now);
        assert!(d <= now && now < next(Grain::Day, d));
        let t = Local.timestamp_millis_opt(d).single().unwrap();
        assert_eq!(t.format("%H:%M").to_string(), "00:00");
        let span = next(Grain::Day, d) - d;
        assert!(
            [23, 24, 25].contains(&(span / 3_600_000)),
            "a day of {span} ms"
        );
    }

    #[test]
    fn months_and_years_follow_the_calendar() {
        let now = chrono::Utc::now().timestamp_millis();
        let m = start_of(Grain::Month, now);
        let t = Local.timestamp_millis_opt(m).single().unwrap();
        assert_eq!(t.day(), 1);
        let y = start_of(Grain::Year, now);
        assert_eq!(Local.timestamp_millis_opt(y).single().unwrap().ordinal(), 1);
        assert_eq!(buckets(Grain::Month, y, next(Grain::Year, y)).len(), 12);
        assert_eq!(previous(Grain::Month, next(Grain::Month, m)), m);
    }
}
