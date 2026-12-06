//! Conversions to and from the types of the time crate.

use super::{ConversionError, Date, DateTime, OffsetDateTime, TimeOfDay};
use time::{Month, PrimitiveDateTime, UtcOffset};

impl From<Date> for time::Date {
    fn from(date: Date) -> time::Date {
        // Every date here is one that time has, so the `expect`s are defensive checks.
        let month = Month::try_from(date.month()).expect("a month");
        time::Date::from_calendar_date(date.year().into(), month, date.day()).expect("a date")
    }
}

/// Fails for a year before 0000 or after 9999.
impl TryFrom<time::Date> for Date {
    type Error = ConversionError;

    fn try_from(date: time::Date) -> Result<Date, ConversionError> {
        let year = u16::try_from(date.year()).map_err(|_| ConversionError)?;
        Date::new(year, date.month().into(), date.day()).ok_or(ConversionError)
    }
}

impl From<TimeOfDay> for time::Time {
    fn from(at: TimeOfDay) -> time::Time {
        // Every time here is one that time has, so the `expect` is a defensive check.
        time::Time::from_hms_nano(at.hour(), at.minute(), at.second(), at.nanosecond()).expect("a time")
    }
}

impl From<time::Time> for TimeOfDay {
    fn from(at: time::Time) -> TimeOfDay {
        // The parts of a time are in the same ranges there as here, so the `expect` is a defensive check.
        TimeOfDay::new(at.hour(), at.minute(), at.second(), at.nanosecond()).expect("a time")
    }
}

impl From<DateTime> for PrimitiveDateTime {
    fn from(at: DateTime) -> PrimitiveDateTime {
        PrimitiveDateTime::new(at.date().into(), at.time().into())
    }
}

/// Fails where the date does.
impl TryFrom<PrimitiveDateTime> for DateTime {
    type Error = ConversionError;

    fn try_from(at: PrimitiveDateTime) -> Result<DateTime, ConversionError> {
        Ok(DateTime::new(at.date().try_into()?, at.time().into()))
    }
}

impl From<OffsetDateTime> for time::OffsetDateTime {
    fn from(at: OffsetDateTime) -> time::OffsetDateTime {
        // The offset is under a day, so the `expect` is a defensive check.
        let offset = UtcOffset::from_whole_seconds(i32::from(at.offset_minutes()) * 60).expect("an offset");
        PrimitiveDateTime::from(at.local()).assume_offset(offset)
    }
}

/// Fails where the local date does, and for an offset that is not a whole number of minutes within 23:59.
impl TryFrom<time::OffsetDateTime> for OffsetDateTime {
    type Error = ConversionError;

    fn try_from(at: time::OffsetDateTime) -> Result<OffsetDateTime, ConversionError> {
        let seconds = at.offset().whole_seconds();
        let minutes = i16::try_from(seconds / 60).map_err(|_| ConversionError)?;
        if seconds % 60 != 0 {
            return Err(ConversionError);
        }
        let local = DateTime::new(at.date().try_into()?, at.time().into());
        OffsetDateTime::new(local, minutes).ok_or(ConversionError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_to_time_and_back() {
        for text in [
            "0000-01-01T00:00:00+23:59",
            "2024-02-29T12:34:56.123456789-01:30",
            "9999-12-31T23:59:59.999999999-23:59",
        ] {
            let at: OffsetDateTime = text.parse().unwrap();
            let there = time::OffsetDateTime::from(at);
            let back = OffsetDateTime::try_from(there).unwrap();
            assert_eq!((back.local(), back.offset_minutes()), (at.local(), at.offset_minutes()));
        }
    }

    #[test]
    fn values_that_have_no_equivalent_are_errors() {
        let early = time::Date::from_calendar_date(-1, Month::January, 1).unwrap();
        assert_eq!(Date::try_from(early), Err(ConversionError));
        let local: PrimitiveDateTime = "2026-01-01T00:00:00".parse::<DateTime>().unwrap().into();
        for seconds in [30, 24 * 3600] {
            let odd = local.assume_offset(UtcOffset::from_whole_seconds(seconds).unwrap());
            assert_eq!(OffsetDateTime::try_from(odd), Err(ConversionError));
        }
    }
}
