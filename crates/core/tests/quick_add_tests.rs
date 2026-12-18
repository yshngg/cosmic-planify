use chrono::{TimeZone, Utc};
use cosmic_planify_core::quick_add::parse_quick_add;
use cosmic_planify_core::{Priority, RecurrenceFrequency};

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 18, 10, 0, 0).unwrap() // Friday
}

#[test]
fn parses_project_label_priority_and_date_time() {
    let parsed = parse_quick_add("Write report #Work @Urgent @docs !high tomorrow 14:30", now());
    assert_eq!(parsed.content, "Write report");
    assert_eq!(parsed.project.as_deref(), Some("Work"));
    assert_eq!(parsed.labels, vec!["Urgent", "docs"]);
    assert_eq!(parsed.priority, Priority::High);
    assert_eq!(parsed.due_date, Some(Utc.with_ymd_and_hms(2026, 12, 19, 14, 30, 0).unwrap()));
    assert!(parsed.recurrence.is_none());
}

#[test]
fn parses_iso_date_weekdays_and_priority_shorthand() {
    let parsed = parse_quick_add("Plan sprint !p1 @work 2026-12-25", now());
    assert_eq!(parsed.content, "Plan sprint");
    assert_eq!(parsed.priority, Priority::Low);
    assert_eq!(parsed.labels, vec!["work"]);
    assert_eq!(parsed.due_date, Some(Utc.with_ymd_and_hms(2026, 12, 25, 9, 0, 0).unwrap()));

    let monday = parse_quick_add("Standup next monday 09:15", now());
    assert_eq!(monday.content, "Standup");
    assert_eq!(monday.due_date, Some(Utc.with_ymd_and_hms(2026, 12, 21, 9, 15, 0).unwrap()));

    let today_time = parse_quick_add("Call mom 18:00", now());
    assert_eq!(today_time.due_date, Some(Utc.with_ymd_and_hms(2026, 12, 18, 18, 0, 0).unwrap()));
}

#[test]
fn parses_recurrence_forms() {
    let daily = parse_quick_add("Exercise !medium daily", now());
    assert_eq!(daily.content, "Exercise");
    assert_eq!(daily.recurrence.as_ref().unwrap().frequency, RecurrenceFrequency::Daily);
    assert_eq!(daily.recurrence.as_ref().unwrap().interval, 1);

    let every = parse_quick_add("Pay rent every 2 months #Home", now());
    assert_eq!(every.content, "Pay rent");
    assert_eq!(every.project.as_deref(), Some("Home"));
    let recurrence = every.recurrence.as_ref().unwrap();
    assert_eq!(recurrence.frequency, RecurrenceFrequency::Monthly);
    assert_eq!(recurrence.interval, 2);
}

#[test]
fn leaves_plain_text_intact() {
    let parsed = parse_quick_add("Buy milk and bread", now());
    assert_eq!(parsed.content, "Buy milk and bread");
    assert_eq!(parsed.project, None);
    assert!(parsed.labels.is_empty());
    assert_eq!(parsed.priority, Priority::None);
    assert!(parsed.due_date.is_none());
    assert!(parsed.recurrence.is_none());
}
