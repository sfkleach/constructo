//! Conversions to and from the types of chrono.

use super::{ConversionError, Date, DateTime, OffsetDateTime, TimeOfDay};
use chrono::{Datelike, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike};

impl From<Date> for NaiveDate {
    fn from(date: Date) -> NaiveDate {
        // Every date here is one that chrono has, so the `expect` is a defensive check.
        NaiveDate::from_ymd_opt(date.year().into(), date.month().into(), date.day().into()).expect("a date")
    }
}

/// Fails for a year before 0000 or after 9999.
impl TryFrom<NaiveDate> for Date {
    type Error = ConversionError;

    fn try_from(date: NaiveDate) -> Result<Date, ConversionError> {
        let year = u16::try_from(date.year()).map_err(|_| ConversionError)?;
        // A month and a day are at most 31.
        Date::new(year, date.month() as u8, date.day() as u8).ok_or(ConversionError)
    }
}

impl From<TimeOfDay> for NaiveTime {
    fn from(time: TimeOfDay) -> NaiveTime {
        let (hour, minute, second) = (time.hour().into(), time.minute().into(), time.second().into());
        // Every time here is one that chrono has, so the `expect` is a defensive check.
        NaiveTime::from_hms_nano_opt(hour, minute, second, time.nanosecond()).expect("a time")
    }
}

/// Fails for a leap second, which chrono holds as 1,000,000,000 nanoseconds or more.
impl TryFrom<NaiveTime> for TimeOfDay {
    type Error = ConversionError;

    fn try_from(time: NaiveTime) -> Result<TimeOfDay, ConversionError> {
        // An hour, a minute and a second are all under 60.
        let (hour, minute, second) = (time.hour() as u8, time.minute() as u8, time.second() as u8);
        TimeOfDay::new(hour, minute, second, time.nanosecond()).ok_or(ConversionError)
    }
}

impl From<DateTime> for NaiveDateTime {
    fn from(at: DateTime) -> NaiveDateTime {
        NaiveDateTime::new(at.date().into(), at.time().into())
    }
}

/// Fails where the date or the time does.
impl TryFrom<NaiveDateTime> for DateTime {
    type Error = ConversionError;

    fn try_from(at: NaiveDateTime) -> Result<DateTime, ConversionError> {
        Ok(DateTime::new(at.date().try_into()?, at.time().try_into()?))
    }
}

impl From<OffsetDateTime> for chrono::DateTime<FixedOffset> {
    fn from(at: OffsetDateTime) -> chrono::DateTime<FixedOffset> {
        // The offset is under a day, and chrono has years far beyond ours, so the `expect`s are defensive checks.
        let offset = FixedOffset::east_opt(i32::from(at.offset_minutes()) * 60).expect("an offset");
        offset
            .from_local_datetime(&at.local().into())
            .single()
            .expect("a fixed offset has one instant for a local date-time")
    }
}

/// Fails where the local date-time does, and for an offset that is not a whole number of minutes within 23:59.
impl TryFrom<chrono::DateTime<FixedOffset>> for OffsetDateTime {
    type Error = ConversionError;

    fn try_from(at: chrono::DateTime<FixedOffset>) -> Result<OffsetDateTime, ConversionError> {
        let seconds = at.offset().local_minus_utc();
        let minutes = i16::try_from(seconds / 60).map_err(|_| ConversionError)?;
        if seconds % 60 != 0 {
            return Err(ConversionError);
        }
        OffsetDateTime::new(at.naive_local().try_into()?, minutes).ok_or(ConversionError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_to_chrono_and_back() {
        for text in [
            "0000-01-01T00:00:00+23:59",
            "2024-02-29T12:34:56.123456789-01:30",
            "9999-12-31T23:59:59.999999999-23:59",
        ] {
            let at: OffsetDateTime = text.parse().unwrap();
            let there = chrono::DateTime::<FixedOffset>::from(at);
            let back = OffsetDateTime::try_from(there).unwrap();
            assert_eq!((back.local(), back.offset_minutes()), (at.local(), at.offset_minutes()));
        }
    }

    #[test]
    fn values_that_have_no_equivalent_are_errors() {
        let late = NaiveDate::from_ymd_opt(10_000, 1, 1).unwrap();
        assert_eq!(Date::try_from(late), Err(ConversionError));
        let early = NaiveDate::from_ymd_opt(-1, 1, 1).unwrap();
        assert_eq!(Date::try_from(early), Err(ConversionError));
        let leap = NaiveTime::from_hms_nano_opt(23, 59, 59, 1_000_000_000).unwrap();
        assert_eq!(TimeOfDay::try_from(leap), Err(ConversionError));
        let local: NaiveDateTime = "2026-01-01T00:00:00".parse::<DateTime>().unwrap().into();
        let odd = FixedOffset::east_opt(30).unwrap().from_local_datetime(&local).unwrap();
        assert_eq!(OffsetDateTime::try_from(odd), Err(ConversionError));
    }
}
