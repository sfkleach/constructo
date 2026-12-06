//! Conversions to and from the types of jiff.
//!
//! An `OffsetDateTime` becomes a `ZonedDateTime` whose time zone is its fixed offset. That can fail, because the instants of
//! jiff stop short of the ends of the years -9999 and 9999 so that every offset can be applied to them.

use super::{ConversionError, Date, DateTime, OffsetDateTime, TimeOfDay};
use jiff::tz::{Offset, TimeZone};
use jiff::{civil, ZonedDateTime};

impl From<Date> for civil::Date {
    fn from(date: Date) -> civil::Date {
        // A year is at most 9999 and a month and a day at most 31, and every date here is one that jiff has, so the
        // `expect` is a defensive check.
        civil::Date::new(date.year() as i16, date.month() as i8, date.day() as i8).expect("a date")
    }
}

/// Fails for a year before 0000.
impl TryFrom<civil::Date> for Date {
    type Error = ConversionError;

    fn try_from(date: civil::Date) -> Result<Date, ConversionError> {
        let year = u16::try_from(date.year()).map_err(|_| ConversionError)?;
        // A month and a day are from 1.
        Date::new(year, date.month() as u8, date.day() as u8).ok_or(ConversionError)
    }
}

impl From<TimeOfDay> for civil::Time {
    fn from(time: TimeOfDay) -> civil::Time {
        let (hour, minute, second) = (time.hour() as i8, time.minute() as i8, time.second() as i8);
        // Every time here is one that jiff has, so the `expect` is a defensive check.
        civil::Time::new(hour, minute, second, time.nanosecond() as i32).expect("a time")
    }
}

impl From<civil::Time> for TimeOfDay {
    fn from(at: civil::Time) -> TimeOfDay {
        let (hour, minute, second) = (at.hour() as u8, at.minute() as u8, at.second() as u8);
        // The parts of a time are in the same ranges there as here, so the `expect` is a defensive check.
        TimeOfDay::new(hour, minute, second, at.subsec_nanosecond() as u32).expect("a time")
    }
}

impl From<DateTime> for civil::DateTime {
    fn from(at: DateTime) -> civil::DateTime {
        civil::DateTime::from_parts(at.date().into(), at.time().into())
    }
}

/// Fails where the date does.
impl TryFrom<civil::DateTime> for DateTime {
    type Error = ConversionError;

    fn try_from(at: civil::DateTime) -> Result<DateTime, ConversionError> {
        Ok(DateTime::new(at.date().try_into()?, at.time().into()))
    }
}

/// Fails for an instant outside the range of jiff, near the end of the year 9999.
impl TryFrom<OffsetDateTime> for ZonedDateTime {
    type Error = ConversionError;

    fn try_from(at: OffsetDateTime) -> Result<ZonedDateTime, ConversionError> {
        // The offset is under a day, so the `expect` is a defensive check.
        let offset = Offset::from_seconds(i32::from(at.offset_minutes()) * 60).expect("an offset");
        civil::DateTime::from(at.local())
            .to_zoned_datetime(TimeZone::fixed(offset))
            .map_err(|_| ConversionError)
    }
}

/// Keeps the offset that the time zone has at that instant, and not the name of the zone. Fails where the local date
/// does, and for an offset that is not a whole number of minutes within 23:59.
impl TryFrom<&ZonedDateTime> for OffsetDateTime {
    type Error = ConversionError;

    fn try_from(at: &ZonedDateTime) -> Result<OffsetDateTime, ConversionError> {
        let seconds = at.offset().seconds();
        let minutes = i16::try_from(seconds / 60).map_err(|_| ConversionError)?;
        if seconds % 60 != 0 {
            return Err(ConversionError);
        }
        OffsetDateTime::new(at.datetime().try_into()?, minutes).ok_or(ConversionError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_to_jiff_and_back() {
        for text in [
            "0000-01-01T00:00:00+23:59",
            "2024-02-29T12:34:56.123456789-01:30",
            "9999-12-30T22:00:00Z",
        ] {
            let at: OffsetDateTime = text.parse().unwrap();
            let there = ZonedDateTime::try_from(at).unwrap();
            let back = OffsetDateTime::try_from(&there).unwrap();
            assert_eq!((back.local(), back.offset_minutes()), (at.local(), at.offset_minutes()));
        }
    }

    #[test]
    fn values_that_have_no_equivalent_are_errors() {
        let early = civil::Date::new(-1, 1, 1).unwrap();
        assert_eq!(Date::try_from(early), Err(ConversionError));
        let late: OffsetDateTime = "9999-12-31T23:00:00Z".parse().unwrap();
        assert_eq!(ZonedDateTime::try_from(late).err(), Some(ConversionError));
        let local: civil::DateTime = "2026-01-01T00:00:00".parse::<DateTime>().unwrap().into();
        let odd = local
            .to_zoned_datetime(TimeZone::fixed(Offset::from_seconds(30).unwrap()))
            .unwrap();
        assert_eq!(OffsetDateTime::try_from(&odd), Err(ConversionError));
    }
}
