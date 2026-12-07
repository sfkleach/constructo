//! The functions of the adoptions of the basic types, which meet the codec at a `Literal`, and the harness's own types
//! that they convert to and from. Each may refuse.

use constructo_runtime::literal::{kind, Literal};
use constructo_runtime::temporal;

/// A `Nat` that does not fit a `u32` is refused.
pub fn nat_from(nat: &Literal<kind::Nat>) -> Result<u32, String> {
    nat.value()
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| format!("{} does not fit a u32", nat.text()))
}

pub fn nat_to(nat: &u32) -> Result<Literal<'static, kind::Nat>, String> {
    Ok(Literal::<kind::Nat>::new(u64::from(*nat)))
}

/// A decimal that keeps the digits that it was written with, as `1.50`, which an `f64` would not.
#[derive(Debug, Clone, PartialEq)]
pub struct Decimal(pub String);

pub fn decimal_from(float: &Literal<kind::Float>) -> Result<Decimal, String> {
    Ok(Decimal(float.text().to_string()))
}

pub fn decimal_to(decimal: &Decimal) -> Result<Literal<'static, kind::Float>, String> {
    Ok(Literal::<kind::Float>::from_text(&decimal.0)?)
}

/// A day of the harness's own, which refuses the days before 2000, and cannot be written if it is not a real date.
#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

pub fn day_from(date: &Literal<kind::Date>) -> Result<Day, String> {
    // A date always fits, so this is a defensive check.
    let date = date.value().ok_or("a date has a value")?;
    if date.year() < 2000 {
        return Err(format!("The day {} is before 2000", date));
    }
    Ok(Day {
        year: date.year(),
        month: date.month(),
        day: date.day(),
    })
}

pub fn day_to(day: &Day) -> Result<Literal<'static, kind::Date>, String> {
    let date = temporal::Date::new(day.year, day.month, day.day)
        .ok_or_else(|| format!("{}-{}-{} is not a date", day.year, day.month, day.day))?;
    Ok(Literal::<kind::Date>::new(date))
}

/// A time of the harness's own, to the minute.
#[derive(Debug, Clone, PartialEq)]
pub struct Clock {
    pub hour: u8,
    pub minute: u8,
}

pub fn clock_from(time: &Literal<kind::TimeOfDay>) -> Result<Clock, String> {
    // A time always fits, so this is a defensive check.
    let time = time.value().ok_or("a time has a value")?;
    Ok(Clock {
        hour: time.hour(),
        minute: time.minute(),
    })
}

/// Written with text that is not in the canonical form, which the literal writes in it.
pub fn clock_to(clock: &Clock) -> Result<Literal<'static, kind::TimeOfDay>, String> {
    Ok(Literal::<kind::TimeOfDay>::from_text(&format!(
        "{:02}:{:02}",
        clock.hour, clock.minute
    ))?)
}

/// The adopted constructor `Slot(day: Date, at: TimeOfDay)`, whose arguments are of the adopted types.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub day: Day,
    pub at: Clock,
}

pub fn slot_from((day, at): (Day, Clock)) -> Result<Slot, String> {
    Ok(Slot { day, at })
}

pub fn slot_to(slot: &Slot) -> Result<(Day, Clock), String> {
    Ok((slot.day.clone(), slot.at.clone()))
}
