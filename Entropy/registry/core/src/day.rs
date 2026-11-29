//! A real UTC date, held as the decimal number YYYYMMDD (u32), years 1 to 9999.

use crate::error::Error;

/// A real Gregorian date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day(u32);

const SECONDS: u64 = 86_400;
/// Days from 1 March of year 0 to 1 January 1970.
const EPOCH: u64 = 719_468;

impl Day {
    /// The decimal number YYYYMMDD, if it is a real date.
    pub fn new(value: u32) -> Result<Self, Error> {
        let (year, month, day) = (value / 10_000, value / 100 % 100, value % 100);
        let days = match month {
            2 if year.is_multiple_of(4)
                && (!year.is_multiple_of(100) || year.is_multiple_of(400)) =>
            {
                29
            }
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => 0,
        };
        if (1..=9999).contains(&year) && (1..=days).contains(&day) {
            Ok(Self(value))
        } else {
            Err(Error::BadDate)
        }
    }

    /// The UTC date of a Unix time.
    pub fn from_unix(seconds: u64) -> Result<Self, Error> {
        Self::from_number(seconds / SECONDS + EPOCH)
    }

    /// The day before.
    pub fn previous(self) -> Result<Self, Error> {
        Self::from_number(self.number().checked_sub(1).ok_or(Error::BadDate)?)
    }

    /// The decimal number YYYYMMDD.
    pub fn get(self) -> u32 {
        self.0
    }

    /// `YYYY-MM-DD`, for a snapshot's file name.
    pub fn dashed(self) -> String {
        let Self(v) = self;
        format!("{:04}-{:02}-{:02}", v / 10_000, v / 100 % 100, v % 100)
    }

    /// Days since 1 March of year 0 (H. Hinnant's days_from_civil, as core/src/seal/date.rs).
    fn number(self) -> u64 {
        let (year, month, day) = (
            u64::from(self.0 / 10_000),
            u64::from(self.0 / 100 % 100),
            u64::from(self.0 % 100),
        );
        let year = if month <= 2 { year - 1 } else { year };
        let month = if month > 2 { month - 3 } else { month + 9 };
        let of_era = year % 400;
        year / 400 * 146_097 + of_era * 365 + of_era / 4 - of_era / 100
            + (153 * month + 2) / 5
            + day
            - 1
    }

    /// The inverse (civil_from_days).
    fn from_number(number: u64) -> Result<Self, Error> {
        let era = number / 146_097;
        let of_era = number % 146_097;
        let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
        let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month = (5 * of_year + 2) / 153;
        let day = of_year - (153 * month + 2) / 5 + 1;
        let month = if month < 10 { month + 3 } else { month - 9 };
        let year = era
            .checked_mul(400)
            .and_then(|y| y.checked_add(year_of_era + u64::from(month <= 2)));
        match year {
            Some(year) if year <= 9999 => match u32::try_from(year * 10_000 + month * 100 + day) {
                Ok(value) => Self::new(value),
                Err(_) => Err(Error::BadDate),
            },
            _ => Err(Error::BadDate),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(value: u32) -> Day {
        Day::new(value).expect("a date")
    }

    #[test]
    fn real_dates_only() {
        for good in [
            20260301, 20280229, 20000229, 20261231, 20260430, 10101, 99991231,
        ] {
            assert_eq!(day(good).get(), good);
        }
        for bad in [
            20260229,
            21000229,
            19000229,
            20261310,
            20260001,
            20260300,
            20260431,
            20260132,
            101,
            0,
            100_000_101,
            u32::MAX,
        ] {
            assert_eq!(Day::new(bad), Err(Error::BadDate), "{bad}");
        }
        assert_eq!(day(20260301).dashed(), "2026-03-01");
    }

    #[test]
    fn unix_times_and_the_day_before() {
        assert_eq!(Day::from_unix(0), Ok(day(19700101)));
        assert_eq!(Day::from_unix(SECONDS - 1), Ok(day(19700101)));
        assert_eq!(Day::from_unix(SECONDS), Ok(day(19700102)));
        assert_eq!(Day::from_unix(951_782_400), Ok(day(20000229)));
        assert_eq!(Day::from_unix(1_795_910_400), Ok(day(20261129)));
        assert_eq!(Day::from_unix(u64::MAX), Err(Error::BadDate));
        assert_eq!(day(20280301).previous(), Ok(day(20280229)));
        assert_eq!(day(20260101).previous(), Ok(day(20251231)));
        assert_eq!(day(10101).previous(), Err(Error::BadDate));
        // Every day of 800 years, one at a time, both ways.
        let mut seconds = 0;
        let mut before = day(19700101);
        while before.get() < 27700101 {
            seconds += SECONDS;
            let next = Day::from_unix(seconds).expect("a date");
            assert!(next > before);
            assert_eq!(next.previous(), Ok(before));
            before = next;
        }
    }
}
