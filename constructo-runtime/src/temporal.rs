//! The values of the date and time literals: [`Date`], [`TimeOfDay`], [`DateTime`] and [`OffsetDateTime`].
//!
//! The text of each follows TOML 1.1.0, except that more than 9 digits of a fraction and a leap second are errors.
//! Each type reads its text with [`FromStr`] and writes it, in the canonical form, with [`Display`](fmt::Display).
//!
//! The Cargo features `chrono`, `jiff` and `time` each add conversions to and from the types of that crate. A
//! conversion that can fail is a [`TryFrom`], whose error is [`ConversionError`].
//!
//! | Here             | `chrono`                  | `jiff`            | `time`              |
//! |------------------|---------------------------|-------------------|---------------------|
//! | `Date`           | `NaiveDate`               | `civil::Date`     | `Date`              |
//! | `TimeOfDay`      | `NaiveTime`               | `civil::Time`     | `Time`              |
//! | `DateTime`       | `NaiveDateTime`           | `civil::DateTime` | `PrimitiveDateTime` |
//! | `OffsetDateTime` | `DateTime<FixedOffset>`   | `ZonedDateTime`   | `OffsetDateTime`    |

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

/// The text is not a valid value of the type that was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError {
    type_name: &'static str,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Invalid {}", self.type_name)
    }
}

impl std::error::Error for ParseError {}

/// A value has no equivalent in the type that it was to be converted to.
#[cfg(any(feature = "chrono", feature = "jiff", feature = "time"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConversionError;

#[cfg(any(feature = "chrono", feature = "jiff", feature = "time"))]
impl fmt::Display for ConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("The value is out of the range of the type that it was to be converted to")
    }
}

#[cfg(any(feature = "chrono", feature = "jiff", feature = "time"))]
impl std::error::Error for ConversionError {}

// The modules are not named after their crates, so that `time::` and the others still mean the crates.
#[cfg(feature = "chrono")]
mod with_chrono;
#[cfg(feature = "jiff")]
mod with_jiff;
#[cfg(feature = "time")]
mod with_time;

/// A day of the calendar, in the years 0000 to 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    // The order of the fields is the order of the values.
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// The date, or `None` if there is no such day or the year is over 9999.
    pub fn new(year: u16, month: u8, day: u8) -> Option<Date> {
        let valid = year <= 9999 && (1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month);
        valid.then_some(Date { year, month, day })
    }

    /// The year, from 0 to 9999.
    pub fn year(self) -> u16 {
        self.year
    }

    /// The month, from 1 to 12.
    pub fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 {
        self.day
    }

    /// The date that many months later, or earlier if negative. A day past the end of the month that is reached
    /// becomes its last day, so a month after January 31 is the end of February. `None` if the year would be outside
    /// 0000 to 9999.
    pub fn checked_add_months(self, months: i64) -> Option<Date> {
        let total = (i64::from(self.year) * 12 + i64::from(self.month) - 1).checked_add(months)?;
        let year = u16::try_from(total.div_euclid(12)).ok().filter(|year| *year <= 9999)?;
        // The remainder of a division by 12 is from 0 to 11.
        let month = total.rem_euclid(12) as u8 + 1;
        Date::new(year, month, self.day.min(days_in_month(year, month)))
    }

    /// The date that many days later, or earlier if negative. `None` if the year would be outside 0000 to 9999.
    pub fn checked_add_days(self, days: i64) -> Option<Date> {
        Date::from_day_number(self.day_number().checked_add(days)?)
    }

    /// The number of days from `other` to this date, which is negative if `other` is later.
    pub fn days_since(self, other: Date) -> i64 {
        self.day_number() - other.day_number()
    }

    /// The day with the number, as `day_number` counts them.
    fn from_day_number(number: i64) -> Option<Date> {
        let last = Date {
            year: 9999,
            month: 12,
            day: 31,
        };
        if !(0..=last.day_number()).contains(&number) {
            return None;
        }
        let first_of = |year: u16| Date { year, month: 1, day: 1 }.day_number();
        // There are 146097 days in every 400 years, so this is within a year of the right one.
        let mut year = (number * 400 / 146_097) as u16;
        while first_of(year) > number {
            year -= 1;
        }
        while year < 9999 && first_of(year + 1) <= number {
            year += 1;
        }
        let mut rest = number - first_of(year);
        let mut month = 1;
        while rest >= i64::from(days_in_month(year, month)) {
            rest -= i64::from(days_in_month(year, month));
            month += 1;
        }
        Date::new(year, month, u8::try_from(rest).ok()? + 1)
    }

    /// The number of this day, counting from 0 for 0000-01-01 in the proleptic Gregorian calendar.
    fn day_number(self) -> i64 {
        let year = i64::from(self.year);
        // The leap years before this one, of which year 0 is the first.
        let leaps = (year + 3) / 4 - (year + 99) / 100 + (year + 399) / 400;
        let months: i64 = (1..self.month).map(|m| i64::from(days_in_month(self.year, m))).sum();
        365 * year + leaps + months + i64::from(self.day) - 1
    }
}

fn is_leap_year(year: u16) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const NANOSECONDS_PER_SECOND: i128 = 1_000_000_000;
const NANOSECONDS_PER_DAY: i128 = 86_400 * NANOSECONDS_PER_SECOND;

/// A time of day, to the nanosecond, without a leap second.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeOfDay {
    // The order of the fields is the order of the values.
    hour: u8,
    minute: u8,
    second: u8,
    nanosecond: u32,
}

impl TimeOfDay {
    /// The time, or `None` if a part is out of range.
    pub fn new(hour: u8, minute: u8, second: u8, nanosecond: u32) -> Option<TimeOfDay> {
        let valid = hour < 24 && minute < 60 && second < 60 && nanosecond < 1_000_000_000;
        valid.then_some(TimeOfDay {
            hour,
            minute,
            second,
            nanosecond,
        })
    }

    /// The hour, from 0 to 23.
    pub fn hour(self) -> u8 {
        self.hour
    }

    /// The minute, from 0 to 59.
    pub fn minute(self) -> u8 {
        self.minute
    }

    /// The second, from 0 to 59.
    pub fn second(self) -> u8 {
        self.second
    }

    /// The fraction of the second, in nanoseconds.
    pub fn nanosecond(self) -> u32 {
        self.nanosecond
    }

    /// The time that many nanoseconds later, or earlier if negative, going round midnight as a clock does.
    pub fn wrapping_add_nanoseconds(self, nanoseconds: i128) -> TimeOfDay {
        let total = self.nanosecond_of_day() + nanoseconds.rem_euclid(NANOSECONDS_PER_DAY);
        TimeOfDay::from_nanosecond_of_day(total.rem_euclid(NANOSECONDS_PER_DAY))
    }

    fn nanosecond_of_day(self) -> i128 {
        let seconds = (i128::from(self.hour) * 60 + i128::from(self.minute)) * 60 + i128::from(self.second);
        seconds * NANOSECONDS_PER_SECOND + i128::from(self.nanosecond)
    }

    /// The time that is `of_day` nanoseconds after midnight, which must be less than a day.
    fn from_nanosecond_of_day(of_day: i128) -> TimeOfDay {
        let seconds = of_day / NANOSECONDS_PER_SECOND;
        TimeOfDay {
            hour: (seconds / 3600) as u8,
            minute: (seconds / 60 % 60) as u8,
            second: (seconds % 60) as u8,
            nanosecond: (of_day % NANOSECONDS_PER_SECOND) as u32,
        }
    }
}

/// A date and a time of day in no particular zone, so not an instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    date: Date,
    time: TimeOfDay,
}

impl DateTime {
    /// The time on the date.
    pub fn new(date: Date, time: TimeOfDay) -> DateTime {
        DateTime { date, time }
    }

    /// The date.
    pub fn date(self) -> Date {
        self.date
    }

    /// The time of day.
    pub fn time(self) -> TimeOfDay {
        self.time
    }

    /// As `Date::checked_add_months`, at the same time of day.
    pub fn checked_add_months(self, months: i64) -> Option<DateTime> {
        Some(DateTime::new(self.date.checked_add_months(months)?, self.time))
    }

    /// As `Date::checked_add_days`, at the same time of day.
    pub fn checked_add_days(self, days: i64) -> Option<DateTime> {
        Some(DateTime::new(self.date.checked_add_days(days)?, self.time))
    }

    /// The date-time that many nanoseconds later, or earlier if negative, where every day is 24 hours. `None` if the
    /// year would be outside 0000 to 9999.
    pub fn checked_add_nanoseconds(self, nanoseconds: i128) -> Option<DateTime> {
        let total = self.time.nanosecond_of_day().checked_add(nanoseconds)?;
        let days = i64::try_from(total.div_euclid(NANOSECONDS_PER_DAY)).ok()?;
        let time = TimeOfDay::from_nanosecond_of_day(total.rem_euclid(NANOSECONDS_PER_DAY));
        Some(DateTime::new(self.date.checked_add_days(days)?, time))
    }

    /// The nanoseconds from `other` to this, where every day is 24 hours.
    pub fn nanoseconds_since(self, other: DateTime) -> i128 {
        i128::from(self.date.days_since(other.date)) * NANOSECONDS_PER_DAY + self.time.nanosecond_of_day()
            - other.time.nanosecond_of_day()
    }
}

/// An instant, with the offset from UTC that it is written in.
///
/// Equality, ordering and hashing compare the instant alone, so two spellings of one instant are equal.
#[derive(Debug, Clone, Copy)]
pub struct OffsetDateTime {
    local: DateTime,
    offset_minutes: i16,
}

impl OffsetDateTime {
    /// The local date-time at the offset, or `None` if the offset is not within 23:59 of UTC.
    pub fn new(local: DateTime, offset_minutes: i16) -> Option<OffsetDateTime> {
        (-1439..=1439)
            .contains(&offset_minutes)
            .then_some(OffsetDateTime { local, offset_minutes })
    }

    /// The date and time as written, at the offset.
    pub fn local(self) -> DateTime {
        self.local
    }

    /// The offset from UTC, in minutes, which is positive to the east.
    pub fn offset_minutes(self) -> i16 {
        self.offset_minutes
    }

    /// As `DateTime::checked_add_months` on the local date-time, so the months are those of the date as written, and
    /// the offset is kept.
    pub fn checked_add_months(self, months: i64) -> Option<OffsetDateTime> {
        self.with_local(self.local.checked_add_months(months)?)
    }

    /// As `DateTime::checked_add_days` on the local date-time, keeping the offset.
    pub fn checked_add_days(self, days: i64) -> Option<OffsetDateTime> {
        self.with_local(self.local.checked_add_days(days)?)
    }

    /// As `DateTime::checked_add_nanoseconds` on the local date-time, keeping the offset.
    pub fn checked_add_nanoseconds(self, nanoseconds: i128) -> Option<OffsetDateTime> {
        self.with_local(self.local.checked_add_nanoseconds(nanoseconds)?)
    }

    /// The nanoseconds from the instant of `other` to the instant of this.
    pub fn nanoseconds_since(self, other: OffsetDateTime) -> i128 {
        let ((seconds, nanos), (other_seconds, other_nanos)) = (self.instant(), other.instant());
        i128::from(seconds - other_seconds) * NANOSECONDS_PER_SECOND + i128::from(nanos) - i128::from(other_nanos)
    }

    fn with_local(self, local: DateTime) -> Option<OffsetDateTime> {
        OffsetDateTime::new(local, self.offset_minutes)
    }

    /// The seconds and nanoseconds in UTC since the start of 0000-01-01. The seconds may be negative, or past the end
    /// of 9999, because of the offset.
    fn instant(self) -> (i64, u32) {
        let DateTime { date, time } = self.local;
        let minutes = (date.day_number() * 24 + i64::from(time.hour)) * 60 + i64::from(time.minute)
            - i64::from(self.offset_minutes);
        (minutes * 60 + i64::from(time.second), time.nanosecond)
    }
}

impl PartialEq for OffsetDateTime {
    fn eq(&self, other: &Self) -> bool {
        self.instant() == other.instant()
    }
}

impl Eq for OffsetDateTime {}

impl PartialOrd for OffsetDateTime {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OffsetDateTime {
    fn cmp(&self, other: &Self) -> Ordering {
        self.instant().cmp(&other.instant())
    }
}

impl Hash for OffsetDateTime {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.instant().hash(state);
    }
}

// The readers work on bytes, so that text which is not ASCII is rejected without ever slicing inside a character.

/// Exactly `count` ASCII digits from the front of the text.
fn digits(text: &mut &[u8], count: usize) -> Option<u32> {
    let (head, tail) = text.split_at_checked(count)?;
    let mut number = 0;
    for byte in head {
        number = number * 10 + char::from(*byte).to_digit(10)?;
    }
    *text = tail;
    Some(number)
}

/// One of the bytes in `choices` from the front of the text.
fn one_of(text: &mut &[u8], choices: &[u8]) -> Option<u8> {
    let (first, tail) = text.split_first()?;
    if !choices.contains(first) {
        return None;
    }
    *text = tail;
    Some(*first)
}

fn date(text: &mut &[u8]) -> Option<Date> {
    let year = digits(text, 4)?;
    one_of(text, b"-")?;
    let month = digits(text, 2)?;
    one_of(text, b"-")?;
    let day = digits(text, 2)?;
    Date::new(year.try_into().ok()?, month.try_into().ok()?, day.try_into().ok()?)
}

fn time(text: &mut &[u8]) -> Option<TimeOfDay> {
    let hour = digits(text, 2)?;
    one_of(text, b":")?;
    let minute = digits(text, 2)?;
    let (mut second, mut nanosecond) = (0, 0);
    if one_of(text, b":").is_some() {
        second = digits(text, 2)?;
        if one_of(text, b".").is_some() {
            let count = text.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=9).contains(&count) {
                return None;
            }
            nanosecond = digits(text, count)? * 10u32.pow(9 - count as u32);
        }
    }
    TimeOfDay::new(
        hour.try_into().ok()?,
        minute.try_into().ok()?,
        second.try_into().ok()?,
        nanosecond,
    )
}

fn date_time(text: &mut &[u8]) -> Option<DateTime> {
    let date = date(text)?;
    one_of(text, b"Tt ")?;
    Some(DateTime::new(date, time(text)?))
}

fn offset_date_time(text: &mut &[u8]) -> Option<OffsetDateTime> {
    let local = date_time(text)?;
    let sign = one_of(text, b"Zz+-")?;
    let mut offset = 0;
    if sign == b'+' || sign == b'-' {
        let hours = digits(text, 2)?;
        one_of(text, b":")?;
        let minutes = digits(text, 2)?;
        if hours > 23 || minutes > 59 {
            return None;
        }
        offset = i16::try_from(hours * 60 + minutes).ok()?;
        if sign == b'-' {
            offset = -offset;
        }
    }
    OffsetDateTime::new(local, offset)
}

/// Reads the whole of the text, with nothing before or after.
fn whole<T>(text: &str, type_name: &'static str, read: fn(&mut &[u8]) -> Option<T>) -> Result<T, ParseError> {
    let mut rest = text.as_bytes();
    read(&mut rest)
        .filter(|_| rest.is_empty())
        .ok_or(ParseError { type_name })
}

impl FromStr for Date {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Date, ParseError> {
        whole(text, "Date", date)
    }
}

impl FromStr for TimeOfDay {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<TimeOfDay, ParseError> {
        whole(text, "TimeOfDay", time)
    }
}

impl FromStr for DateTime {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<DateTime, ParseError> {
        whole(text, "DateTime", date_time)
    }
}

impl FromStr for OffsetDateTime {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<OffsetDateTime, ParseError> {
        whole(text, "OffsetDateTime", offset_date_time)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}:{:02}", self.hour, self.minute, self.second)?;
        if self.nanosecond != 0 {
            let fraction = format!("{:09}", self.nanosecond);
            write!(f, ".{}", fraction.trim_end_matches('0'))?;
        }
        Ok(())
    }
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}T{}", self.date, self.time)
    }
}

impl fmt::Display for OffsetDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.local)?;
        if self.offset_minutes == 0 {
            return f.write_str("Z");
        }
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let minutes = self.offset_minutes.unsigned_abs();
        write!(f, "{}{:02}:{:02}", sign, minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canonical<T: FromStr + fmt::Display>(text: &str) -> Option<String> {
        text.parse::<T>().ok().map(|value| value.to_string())
    }

    #[test]
    fn dates_are_checked_against_the_calendar() {
        for good in [
            "0000-01-01",
            "0000-02-29",
            "2000-02-29",
            "2024-02-29",
            "9999-12-31",
            "2026-04-30",
        ] {
            assert_eq!(canonical::<Date>(good).as_deref(), Some(good));
        }
        for bad in [
            "1900-02-29",
            "2026-02-29",
            "2026-02-30",
            "2026-04-31",
            "2026-00-01",
            "2026-13-01",
            "2026-01-00",
            "2026-1-01",
            "10000-01-01",
            "+2026-01-01",
            " 2026-01-01",
            "2026-01-01 ",
            "2026-01-0é",
            "",
        ] {
            assert_eq!(canonical::<Date>(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn times_are_written_canonically() {
        for (text, written) in [
            ("14:30", "14:30:00"),
            ("23:59:59", "23:59:59"),
            ("00:00:00.000", "00:00:00"),
            ("00:00:00.500", "00:00:00.5"),
            ("00:00:00.000000001", "00:00:00.000000001"),
        ] {
            assert_eq!(canonical::<TimeOfDay>(text).as_deref(), Some(written));
        }
        for bad in [
            "24:00",
            "00:60",
            "00:00:60",
            "00:00:00.",
            "00:00:00.1234567890",
            "00:00.5",
            "1:00",
            "00:00Z",
        ] {
            assert_eq!(canonical::<TimeOfDay>(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn date_times_accept_the_spellings_of_toml() {
        for text in ["2026-12-03T14:30", "2026-12-03t14:30:00", "2026-12-03 14:30:00"] {
            assert_eq!(canonical::<DateTime>(text).as_deref(), Some("2026-12-03T14:30:00"));
        }
        assert_eq!(canonical::<DateTime>("2026-12-03"), None);
        assert_eq!(canonical::<DateTime>("2026-12-03T14:30:00Z"), None);
    }

    #[test]
    fn offsets_are_checked_and_written_canonically() {
        for (offset, written) in [
            ("Z", "Z"),
            ("z", "Z"),
            ("+00:00", "Z"),
            ("-00:00", "Z"),
            ("+05:45", "+05:45"),
            ("-23:59", "-23:59"),
        ] {
            let text = format!("2026-12-03T14:30:00{offset}");
            let expected = format!("2026-12-03T14:30:00{written}");
            assert_eq!(canonical::<OffsetDateTime>(&text), Some(expected));
        }
        for bad in ["", "+24:00", "+01:60", "+0100", "+01", "ZZ"] {
            let text = format!("2026-12-03T14:30:00{bad}");
            assert_eq!(canonical::<OffsetDateTime>(&text), None, "{bad:?}");
        }
    }

    #[test]
    fn offset_date_times_compare_by_instant() {
        let at = |text: &str| text.parse::<OffsetDateTime>().unwrap();
        assert_eq!(at("2026-12-03T14:30+01:00"), at("2026-12-03T13:30Z"));
        assert!(at("2026-12-03T14:30+01:00") < at("2026-12-03T14:00Z"));
        // Across the end of a year, and before the start of year 0.
        assert_eq!(at("2027-01-01T00:30+01:00"), at("2026-12-31T23:30Z"));
        assert!(at("0000-01-01T00:00+01:00") < at("0000-01-01T00:00Z"));
    }

    #[test]
    fn months_clamp_to_the_end_of_the_month() {
        let date = |text: &str| text.parse::<Date>().unwrap();
        let added = |text: &str, months| date(text).checked_add_months(months).map(|d| d.to_string());
        assert_eq!(added("2026-01-31", 1).as_deref(), Some("2026-02-28"));
        assert_eq!(added("2024-02-29", 12).as_deref(), Some("2025-02-28"));
        assert_eq!(added("2026-01-15", -1).as_deref(), Some("2025-12-15"));
        assert_eq!(added("9999-12-01", 1), None);
        assert_eq!(added("0000-01-01", -1), None);
        assert_eq!(added("2026-01-01", i64::MAX), None);
        assert_eq!(date("9999-12-31").checked_add_days(1), None);
        assert_eq!(date("0000-01-01").checked_add_days(-1), None);
        assert_eq!(date("2026-03-01").days_since(date("2026-02-01")), 28);
    }

    #[test]
    fn times_go_round_midnight_and_date_times_carry() {
        let hour = 3600 * NANOSECONDS_PER_SECOND;
        let time = "23:00".parse::<TimeOfDay>().unwrap();
        assert_eq!(time.wrapping_add_nanoseconds(2 * hour).to_string(), "01:00:00");
        assert_eq!(time.wrapping_add_nanoseconds(-24 * hour), time);
        assert_eq!(
            time.wrapping_add_nanoseconds(i128::MIN)
                .wrapping_add_nanoseconds(i128::MAX)
                .hour(),
            22
        );
        let start = "2026-12-31T23:59:59.999999999".parse::<DateTime>().unwrap();
        let next = start.checked_add_nanoseconds(1).unwrap();
        assert_eq!(next.to_string(), "2027-01-01T00:00:00");
        assert_eq!(next.checked_add_nanoseconds(-1), Some(start));
        assert_eq!(next.nanoseconds_since(start), 1);
        assert_eq!(start.nanoseconds_since(next), -1);
    }

    #[test]
    fn offset_arithmetic_is_on_the_local_fields() {
        let at = |text: &str| text.parse::<OffsetDateTime>().unwrap();
        // The local date is February 1, and the date in UTC is January 31.
        let start = at("2026-02-01T00:30+01:00");
        assert_eq!(
            start.checked_add_months(1).unwrap().to_string(),
            "2026-03-01T00:30:00+01:00"
        );
        assert_eq!(
            at("2026-02-01T01:00+01:00").nanoseconds_since(at("2026-02-01T00:00Z")),
            0
        );
    }

    #[test]
    fn day_numbers_are_consecutive_over_every_year() {
        let mut next = 0;
        for year in 0..=9999 {
            for month in 1..=12 {
                for day in 1..=days_in_month(year, month) {
                    let date = Date::new(year, month, day).unwrap();
                    assert_eq!(date.day_number(), next);
                    assert_eq!(Date::from_day_number(next), Some(date));
                    next += 1;
                }
            }
        }
    }
}
