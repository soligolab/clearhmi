//! A daily time window on the minutes of the day (17-12-2026, plan
//! `docs/plans/2026-12-17-assenza-prevista-e-code-inverter.md`, phase P1).
//!
//! Pure: `hmi-core` does not depend on `chrono`. The caller converts the local
//! time of the panel into a minute of the day (0…1439) and asks
//! [`DailyWindow::contains`]. The same parse of «HH:MM» serves the update
//! window of `hmi-web` (`aggiornamento_finestra::leggi_ora`).

/// The minutes in one day: a minute of the day is `0..MINUTES_PER_DAY`.
pub const MINUTES_PER_DAY: u16 = 24 * 60;

/// «HH:MM» → the minute of the day (`"07:30"` → 450). Spaces around the text
/// are ignored. The hour has one or two digits (`7:30` is accepted, as the
/// `chrono` format `%H:%M` accepted it), the minutes always two. `None` for an
/// hour above 23, minutes above 59, a sign, or any other text.
pub fn parse_hhmm(text: &str) -> Option<u16> {
    let (h, m) = text.trim().split_once(':')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || h.len() > 2 || !digits(m) || m.len() != 2 {
        return None;
    }
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// A minute of the day back to «HH:MM» (`450` → `"07:30"`).
pub fn format_hhmm(minute: u16) -> String {
    let minute = minute % MINUTES_PER_DAY;
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// A window that repeats every day, in local time.
///
/// `from` is included and `to` is excluded. When `from` is after `to` the
/// window passes midnight (`22:00`–`06:00`). When `from` equals `to` the
/// window is empty: it never holds. «Always» is not a window: for it a project
/// uses a constant true tag (decision 2 of the maintainer, 17-12-2026), so no
/// minute of the night stays outside by mistake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DailyWindow {
    from: u16,
    to: u16,
}

impl DailyWindow {
    /// `None` if a minute is not a minute of the day.
    pub fn new(from: u16, to: u16) -> Option<Self> {
        (from < MINUTES_PER_DAY && to < MINUTES_PER_DAY).then_some(Self { from, to })
    }

    /// The window from two «HH:MM» texts; `None` if one of them is wrong.
    pub fn parse(from: &str, to: &str) -> Option<Self> {
        Self::new(parse_hhmm(from)?, parse_hhmm(to)?)
    }

    /// The first minute of the window.
    pub fn from_minute(&self) -> u16 {
        self.from
    }

    /// The first minute after the window.
    pub fn to_minute(&self) -> u16 {
        self.to
    }

    /// True when `from` equals `to`: the window never holds.
    pub fn is_empty(&self) -> bool {
        self.from == self.to
    }

    /// Does the window hold at `minute` of the day? A minute out of the day
    /// (1440 or more) is never in the window.
    pub fn contains(&self, minute: u16) -> bool {
        if minute >= MINUTES_PER_DAY {
            return false;
        }
        if self.from <= self.to {
            self.from <= minute && minute < self.to
        } else {
            minute >= self.from || minute < self.to
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(from: &str, to: &str) -> DailyWindow {
        DailyWindow::parse(from, to).unwrap()
    }

    #[test]
    fn parse_reads_hours_and_minutes() {
        assert_eq!(parse_hhmm("00:00"), Some(0));
        assert_eq!(parse_hhmm("07:30"), Some(450));
        assert_eq!(parse_hhmm(" 23:59 "), Some(1439));
        assert_eq!(parse_hhmm("7:30"), Some(450));
    }

    #[test]
    fn parse_refuses_wrong_times() {
        for wrong in [
            "",
            " ",
            "25:00",
            "24:00",
            "12:60",
            "7:5",
            "07:5",
            "123:00",
            "1230",
            "12:",
            ":30",
            "12:30:00",
            "+7:30",
            "-1:30",
            "7:+3",
            "aa:bb",
            "12 :30",
            "١٢:٣٠",
        ] {
            assert_eq!(parse_hhmm(wrong), None, "{wrong:?}");
        }
    }

    #[test]
    fn format_is_the_inverse_of_parse() {
        for m in [0, 1, 59, 60, 450, 1439] {
            assert_eq!(parse_hhmm(&format_hhmm(m)), Some(m));
        }
        assert_eq!(format_hhmm(450), "07:30");
    }

    #[test]
    fn a_window_in_the_day_includes_from_and_excludes_to() {
        let day = w("08:00", "17:00");
        assert!(!day.contains(479));
        assert!(day.contains(480));
        assert!(day.contains(1019));
        assert!(!day.contains(1020));
        assert!(!day.contains(0));
    }

    #[test]
    fn a_window_across_midnight_holds_on_both_sides() {
        let night = w("22:00", "06:00");
        assert!(!night.contains(1319));
        assert!(night.contains(1320));
        assert!(night.contains(1439));
        assert!(night.contains(0));
        assert!(night.contains(359));
        assert!(!night.contains(360));
        assert!(!night.contains(720));
    }

    #[test]
    fn from_equal_to_never_holds() {
        let never = w("05:00", "05:00");
        assert!(never.is_empty());
        assert!((0..MINUTES_PER_DAY).all(|m| !never.contains(m)));
    }

    #[test]
    fn the_last_minute_of_the_day_is_outside_00_00_23_59() {
        // Why «always» is a constant tag and not this window: 23:59 is out.
        let almost = w("00:00", "23:59");
        assert!(almost.contains(0) && almost.contains(1438));
        assert!(!almost.contains(1439));
    }

    #[test]
    fn minutes_out_of_the_day_are_refused() {
        assert_eq!(DailyWindow::new(1440, 0), None);
        assert_eq!(DailyWindow::new(0, 1440), None);
        assert!(!w("22:00", "06:00").contains(1440));
        assert_eq!(DailyWindow::parse("25:00", "06:00"), None);
    }
}
