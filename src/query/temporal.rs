//! The methods that a query has on dates and times: their parts, their arithmetic and the differences between them.

use crate::ast::ValueKind;
use crate::typecheck::TemporalType;
use constructo_runtime::codec;

/// What a method is given and gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Method {
    /// A part that is a number, which is a `Nat`.
    Part,
    /// `offset_minutes`, which is an `Int`.
    Offset,
    /// `date` or `time`, which take a date-time apart.
    Half(TemporalType),
    /// Arithmetic, which takes an `Int` and gives a value of the receiver's type.
    Add,
    /// A difference, which takes a value of the receiver's type and gives an `Int`.
    Since,
}

/// The method of the name, whichever types have it.
pub(super) fn method(name: &str) -> Option<Method> {
    Some(match name {
        "year" | "month" | "day" | "hour" | "minute" | "second" | "nanosecond" => Method::Part,
        "offset_minutes" => Method::Offset,
        "date" => Method::Half(TemporalType::Date),
        "time" => Method::Half(TemporalType::TimeOfDay),
        "add_years" | "add_months" | "add_weeks" | "add_days" | "add_hours" | "add_minutes" | "add_seconds"
        | "add_nanoseconds" => Method::Add,
        "days_since" | "seconds_since" => Method::Since,
        _ => return None,
    })
}

/// Whether the type has the method.
pub(super) fn has(ty: TemporalType, name: &str) -> bool {
    use TemporalType::{Date, DateTime, OffsetDateTime, TimeOfDay};
    let dated = matches!(ty, Date | DateTime | OffsetDateTime);
    let timed = matches!(ty, TimeOfDay | DateTime | OffsetDateTime);
    match name {
        "year" | "month" | "day" | "add_years" | "add_months" | "add_weeks" | "add_days" => dated,
        "hour" | "minute" | "second" | "nanosecond" | "add_hours" | "add_minutes" | "add_seconds"
        | "add_nanoseconds" => timed,
        "date" | "time" => dated && timed,
        "offset_minutes" => ty == OffsetDateTime,
        "days_since" => ty == Date,
        "seconds_since" => matches!(ty, DateTime | OffsetDateTime),
        _ => false,
    }
}

fn nat(number: impl Into<u64>) -> ValueKind {
    codec::nat(number.into()).kind
}

/// The value of a part of a date or time, or `None` if the value does not have it.
pub(super) fn part(of: &ValueKind, name: &str) -> Option<ValueKind> {
    let (date, time) = match of {
        ValueKind::Date { value, .. } => (Some(*value), None),
        ValueKind::TimeOfDay { value, .. } => (None, Some(*value)),
        ValueKind::DateTime { value, .. } => (Some(value.date()), Some(value.time())),
        ValueKind::OffsetDateTime { value, .. } => (Some(value.local().date()), Some(value.local().time())),
        _ => return None,
    };
    Some(match name {
        "year" => nat(date?.year()),
        "month" => nat(date?.month()),
        "day" => nat(date?.day()),
        "hour" => nat(time?.hour()),
        "minute" => nat(time?.minute()),
        "second" => nat(time?.second()),
        "nanosecond" => nat(time?.nanosecond()),
        "date" => codec::date(date.filter(|_| time.is_some())?).kind,
        "time" => codec::time_of_day(time.filter(|_| date.is_some())?).kind,
        "offset_minutes" => match of {
            ValueKind::OffsetDateTime { value, .. } => codec::int(value.offset_minutes().into()).kind,
            _ => return None,
        },
        _ => return None,
    })
}

/// What an amount of the unit of an `add_` method comes to.
enum Amount {
    Months(i64),
    Days(i64),
    Nanoseconds(i128),
}

fn amount(name: &str, count: i64) -> Option<Amount> {
    let nanoseconds = |each: i128| Amount::Nanoseconds(i128::from(count) * each);
    Some(match name {
        "add_years" => Amount::Months(count.checked_mul(12)?),
        "add_months" => Amount::Months(count),
        "add_weeks" => Amount::Days(count.checked_mul(7)?),
        "add_days" => Amount::Days(count),
        "add_hours" => nanoseconds(3_600_000_000_000),
        "add_minutes" => nanoseconds(60_000_000_000),
        "add_seconds" => nanoseconds(1_000_000_000),
        "add_nanoseconds" => nanoseconds(1),
        _ => return None,
    })
}

/// The value with `count` of the unit of the method added to it, for a value whose type has the method. `None` if the
/// result is outside the years 0000 to 9999.
pub(super) fn add(of: &ValueKind, name: &str, count: i64) -> Option<ValueKind> {
    let amount = amount(name, count)?;
    macro_rules! dated {
        ($value:expr) => {
            match amount {
                Amount::Months(n) => $value.checked_add_months(n),
                Amount::Days(n) => $value.checked_add_days(n),
                Amount::Nanoseconds(n) => $value.checked_add_nanoseconds(n),
            }?
        };
    }
    Some(
        match of {
            ValueKind::Date { value, .. } => codec::date(match amount {
                Amount::Months(n) => value.checked_add_months(n)?,
                Amount::Days(n) => value.checked_add_days(n)?,
                Amount::Nanoseconds(_) => return None,
            }),
            ValueKind::TimeOfDay { value, .. } => match amount {
                Amount::Nanoseconds(n) => codec::time_of_day(value.wrapping_add_nanoseconds(n)),
                _ => return None,
            },
            ValueKind::DateTime { value, .. } => codec::date_time(dated!(value)),
            ValueKind::OffsetDateTime { value, .. } => codec::offset_date_time(dated!(value)),
            _ => return None,
        }
        .kind,
    )
}

/// The difference from `other` to `of`, in days for dates and in whole seconds, truncated toward zero, for date-times.
/// `None` if the two are not of one type that has differences.
pub(super) fn since(of: &ValueKind, other: &ValueKind) -> Option<i64> {
    let seconds = |nanoseconds: i128| i64::try_from(nanoseconds / 1_000_000_000).ok();
    match (of, other) {
        (ValueKind::Date { value: a, .. }, ValueKind::Date { value: b, .. }) => Some(a.days_since(*b)),
        (ValueKind::DateTime { value: a, .. }, ValueKind::DateTime { value: b, .. }) => {
            seconds(a.nanoseconds_since(*b))
        }
        (ValueKind::OffsetDateTime { value: a, .. }, ValueKind::OffsetDateTime { value: b, .. }) => {
            seconds(a.nanoseconds_since(*b))
        }
        _ => None,
    }
}
