//! Days of a month, and the keys that go through them.
use dioxus::prelude::{Key, Modifiers};
use time::{Date, Duration, Month, Weekday};

/// Six weeks that hold the month of `day`, always as many, so that nothing moves.
pub(super) fn weeks(day: Date, start: Weekday) -> Vec<Date> {
    let first = day.replace_day(1).unwrap_or(day);
    let before = days_since(first.weekday(), start);
    (0..42)
        .filter_map(|offset| first.checked_add(Duration::days(offset - before)))
        .collect()
}

fn days_since(day: Weekday, start: Weekday) -> i64 {
    let (day, start) = (
        i64::from(day.number_days_from_monday()),
        i64::from(start.number_days_from_monday()),
    );
    (day - start).rem_euclid(7)
}

/// The days of a week in their order.
pub(super) fn weekdays(start: Weekday) -> [Weekday; 7] {
    let mut day = start;
    [(); 7].map(|()| {
        let current = day;
        day = day.next();
        current
    })
}

/// The same day `months` later, or the last one of a shorter month.
pub(super) fn add_months(day: Date, months: i32) -> Date {
    let index = day.year() * 12 + i32::from(u8::from(day.month())) - 1 + months;
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
    let month = Month::try_from(month as u8).unwrap_or(Month::January);
    let last = month.length(year);
    Date::from_calendar_date(year, month, day.day().min(last)).unwrap_or(day)
}

pub(super) fn go(day: Date, key: &Key, modifiers: Modifiers, start: Weekday) -> Option<Date> {
    let days = |days| day.checked_add(Duration::days(days));
    let months = |months| Some(add_months(day, months));
    let in_week = days_since(day.weekday(), start);
    match key {
        Key::ArrowLeft => days(-1),
        Key::ArrowRight => days(1),
        Key::ArrowUp => days(-7),
        Key::ArrowDown => days(7),
        Key::Home => days(-in_week),
        Key::End => days(6 - in_week),
        Key::PageUp => months(if modifiers.shift() { -12 } else { -1 }),
        Key::PageDown => months(if modifiers.shift() { 12 } else { 1 }),
        _ => None,
    }
}

/// As the `input` of the browser wants it: `2026-12-26`.
pub(super) fn show(day: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        day.year(),
        u8::from(day.month()),
        day.day()
    )
}

pub(super) fn parse(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    let month = Month::try_from(month.parse::<u8>().ok()?).ok()?;
    let year = year.parse().ok()?;
    // Years of less than four digits are not typed to their end yet.
    if year < 1000 {
        return None;
    }
    Date::from_calendar_date(year, month, day.parse().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::date;

    #[test]
    fn a_month_starts_at_the_right_weekday() {
        for (day, start, first) in [
            (
                date!(2026 - 12 - 26),
                Weekday::Monday,
                date!(2026 - 11 - 30),
            ),
            (
                date!(2026 - 12 - 26),
                Weekday::Sunday,
                date!(2026 - 11 - 29),
            ),
            (
                date!(2027 - 02 - 03),
                Weekday::Monday,
                date!(2027 - 02 - 01),
            ),
        ] {
            let weeks = weeks(day, start);
            assert_eq!((weeks[0], weeks.len()), (first, 42), "{day}");
        }
    }

    #[test]
    fn keys_go_over_the_ends_of_months() {
        let none = Modifiers::empty();
        for (from, key, modifiers, to) in [
            (
                date!(2026 - 12 - 31),
                Key::ArrowRight,
                none,
                date!(2027 - 01 - 01),
            ),
            (
                date!(2027 - 01 - 31),
                Key::PageDown,
                none,
                date!(2027 - 02 - 28),
            ),
            (
                date!(2027 - 01 - 15),
                Key::PageUp,
                none,
                date!(2026 - 12 - 15),
            ),
            (
                date!(2024 - 02 - 29),
                Key::PageDown,
                Modifiers::SHIFT,
                date!(2025 - 02 - 28),
            ),
            (
                date!(2026 - 12 - 26),
                Key::Home,
                none,
                date!(2026 - 12 - 21),
            ),
            (date!(2026 - 12 - 26), Key::End, none, date!(2026 - 12 - 27)),
        ] {
            assert_eq!(
                go(from, &key, modifiers, Weekday::Monday),
                Some(to),
                "{from} {key}"
            );
        }
    }
}
