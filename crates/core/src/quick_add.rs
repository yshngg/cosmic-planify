use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};

use crate::models::{Priority, Recurrence, RecurrenceFrequency};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct QuickAdd {
    pub content: String,
    pub project: Option<String>,
    pub labels: Vec<String>,
    pub priority: Priority,
    pub due_date: Option<DateTime<Utc>>,
    pub recurrence: Option<Recurrence>,
}

/// Parses lightweight task syntax:
/// `#project`, `@label`, `!high`, `today`, `tomorrow`, weekdays, `YYYY-MM-DD`,
/// `HH:MM`, `daily|weekly|monthly|yearly` and `every N day(s)|week(s)|...`.
pub fn parse_quick_add(input: &str, now: DateTime<Utc>) -> QuickAdd {
    let mut result = QuickAdd::default();
    let tokens: Vec<&str> = input.split_whitespace().collect();
    let mut content = Vec::new();
    let mut date: Option<NaiveDate> = None;
    let mut time: Option<NaiveTime> = None;
    let mut index = 0usize;
    while index < tokens.len() {
        let token = tokens[index];
        let lower = token.to_ascii_lowercase();

        if let Some(project) = token.strip_prefix('#') {
            if !project.is_empty() {
                result.project = Some(project.to_string());
                index += 1;
                continue;
            }
        }
        if let Some(label) = token.strip_prefix('@') {
            if !label.is_empty() {
                if !result.labels.iter().any(|existing| existing.eq_ignore_ascii_case(label)) {
                    result.labels.push(label.to_string());
                }
                index += 1;
                continue;
            }
        }
        if let Some(priority) = token.strip_prefix('!') {
            if let Some(parsed) = parse_priority(priority) {
                result.priority = parsed;
                index += 1;
                continue;
            }
        }
        if let Some(parsed) = parse_priority(&lower) {
            if lower.starts_with('p') && lower.len() == 2 {
                result.priority = parsed;
                index += 1;
                continue;
            }
        }

        // every N day(s) / week(s) / month(s) / year(s)
        if lower == "every" {
            let (recurrence, consumed) = parse_every(&tokens, index, now);
            if let Some(recurrence) = recurrence {
                result.recurrence = Some(recurrence);
                index += consumed;
                continue;
            }
        }
        if let Some(frequency) = parse_frequency(&lower) {
            result.recurrence =
                Some(Recurrence { frequency, interval: 1, weekdays: Vec::new(), end_date: None });
            index += 1;
            continue;
        }

        if lower == "next" && index + 1 < tokens.len() {
            if let Some(weekday) = parse_weekday(&tokens[index + 1].to_ascii_lowercase()) {
                date = Some(next_weekday(now.date_naive(), weekday, true));
                index += 2;
                continue;
            }
        }
        if let Some(weekday) = parse_weekday(&lower) {
            date = Some(next_weekday(now.date_naive(), weekday, false));
            index += 1;
            continue;
        }
        if let Some(parsed_date) = parse_date_token(&lower, now.date_naive()) {
            date = Some(parsed_date);
            index += 1;
            continue;
        }
        if let Some(parsed_time) = parse_time_token(token) {
            time = Some(parsed_time);
            index += 1;
            continue;
        }

        content.push(token);
        index += 1;
    }

    result.content = content.join(" ");
    if result.due_date.is_none() && (date.is_some() || time.is_some()) {
        let target_date = date.unwrap_or_else(|| now.date_naive());
        let target_time = time.unwrap_or_else(|| NaiveTime::from_hms_opt(9, 0, 0).unwrap());
        result.due_date = Some(Utc.from_utc_datetime(&target_date.and_time(target_time)));
    }
    if let Some(existing) = result.due_date {
        // If only a time was supplied and it is already in the past today, use tomorrow.
        if date.is_none() && existing < now {
            result.due_date = Some(existing + Duration::days(1));
        }
    }
    result
}

fn parse_priority(value: &str) -> Option<Priority> {
    match value.trim().to_ascii_lowercase().as_str() {
        "none" | "0" | "p0" => Some(Priority::None),
        "low" | "1" | "p1" => Some(Priority::Low),
        "medium" | "normal" | "2" | "p2" => Some(Priority::Medium),
        "high" | "3" | "p3" => Some(Priority::High),
        "urgent" | "4" | "p4" => Some(Priority::Urgent),
        _ => None,
    }
}

fn parse_frequency(value: &str) -> Option<RecurrenceFrequency> {
    match value {
        "daily" | "everyday" => Some(RecurrenceFrequency::Daily),
        "weekly" => Some(RecurrenceFrequency::Weekly),
        "monthly" => Some(RecurrenceFrequency::Monthly),
        "yearly" | "annually" => Some(RecurrenceFrequency::Yearly),
        _ => None,
    }
}

fn parse_every(tokens: &[&str], start: usize, now: DateTime<Utc>) -> (Option<Recurrence>, usize) {
    let mut index = start + 1;
    let mut interval = 1u32;
    if index < tokens.len() {
        if let Ok(number) = tokens[index].parse::<u32>() {
            if number > 0 {
                interval = number;
                index += 1;
            }
        }
    }
    if index >= tokens.len() {
        return (None, 1);
    }
    let unit = tokens[index].to_ascii_lowercase();
    let frequency = match unit.trim_end_matches('s') {
        "day" => Some(RecurrenceFrequency::Daily),
        "week" => Some(RecurrenceFrequency::Weekly),
        "month" => Some(RecurrenceFrequency::Monthly),
        "year" => Some(RecurrenceFrequency::Yearly),
        _ => None,
    };
    let Some(frequency) = frequency else {
        return (None, 1);
    };
    let _ = now;
    (
        Some(Recurrence { frequency, interval, weekdays: Vec::new(), end_date: None }),
        index - start + 1,
    )
}

fn parse_date_token(value: &str, today: NaiveDate) -> Option<NaiveDate> {
    match value {
        "today" => Some(today),
        "tomorrow" => Some(today + Duration::days(1)),
        "yesterday" => Some(today - Duration::days(1)),
        _ => NaiveDate::parse_from_str(value, "%Y-%m-%d").ok(),
    }
}

fn parse_time_token(value: &str) -> Option<NaiveTime> {
    for fmt in ["%H:%M", "%H:%M:%S"] {
        if let Ok(time) = NaiveTime::parse_from_str(value, fmt) {
            return Some(time);
        }
    }
    None
}

fn parse_weekday(value: &str) -> Option<Weekday> {
    match value.trim_end_matches('.') {
        "mon" | "monday" | "mo" | "周一" => Some(Weekday::Mon),
        "tue" | "tues" | "tuesday" | "tu" | "周二" => Some(Weekday::Tue),
        "wed" | "wednesday" | "we" | "周三" => Some(Weekday::Wed),
        "thu" | "thur" | "thurs" | "thursday" | "th" | "周四" => Some(Weekday::Thu),
        "fri" | "friday" | "fr" | "周五" => Some(Weekday::Fri),
        "sat" | "saturday" | "sa" | "周六" => Some(Weekday::Sat),
        "sun" | "sunday" | "su" | "周日" | "周天" => Some(Weekday::Sun),
        _ => None,
    }
}

fn next_weekday(today: NaiveDate, weekday: Weekday, force_next_week: bool) -> NaiveDate {
    let current = today.weekday().num_days_from_monday() as i64;
    let target = weekday.num_days_from_monday() as i64;
    let mut delta = (target - current + 7) % 7;
    if force_next_week && delta == 0 {
        delta = 7;
    } else if delta == 0 && !force_next_week {
        delta = 0;
    }
    today + Duration::days(delta)
}
