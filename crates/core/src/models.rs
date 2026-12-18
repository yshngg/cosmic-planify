use chrono::{DateTime, Datelike, Duration, Months, Utc, Weekday};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub const INBOX_PROJECT_ID: &str = "00000000-0000-0000-0000-000000000001";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    #[default]
    None,
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    pub fn as_i64(self) -> i64 {
        match self {
            Self::None => 0,
            Self::Low => 1,
            Self::Medium => 2,
            Self::High => 3,
            Self::Urgent => 4,
        }
    }

    pub fn from_i64(value: i64) -> Self {
        match value {
            1 => Self::Low,
            2 => Self::Medium,
            3 => Self::High,
            4 => Self::Urgent,
            _ => Self::None,
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "none" | "0" => Ok(Self::None),
            "low" | "1" => Ok(Self::Low),
            "medium" | "normal" | "2" => Ok(Self::Medium),
            "high" | "3" => Ok(Self::High),
            "urgent" | "4" => Ok(Self::Urgent),
            other => Err(Error::InvalidValue(format!("unknown priority: {other}"))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }

    /// Map to RFC 5545 priority (1 highest, 9 lowest, 0 undefined).
    pub fn to_ics(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Urgent => 1,
            Self::High => 3,
            Self::Medium => 5,
            Self::Low => 7,
        }
    }

    pub fn from_ics(value: u8) -> Self {
        match value {
            1..=2 => Self::Urgent,
            3..=4 => Self::High,
            5..=6 => Self::Medium,
            7..=9 => Self::Low,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectViewStyle {
    #[default]
    List,
    Board,
}

impl ProjectViewStyle {
    pub fn parse(value: &str) -> Self {
        match value {
            "board" => Self::Board,
            _ => Self::List,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::Board => "board",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProjectSort {
    #[default]
    Manual,
    DueDate,
    Priority,
    Created,
    Alphabetical,
}

impl ProjectSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::DueDate => "due_date",
            Self::Priority => "priority",
            Self::Created => "created",
            Self::Alphabetical => "alphabetical",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "due_date" | "due" => Self::DueDate,
            "priority" => Self::Priority,
            "created" => Self::Created,
            "alphabetical" | "alpha" | "content" => Self::Alphabetical,
            _ => Self::Manual,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Manual => Self::DueDate,
            Self::DueDate => Self::Priority,
            Self::Priority => Self::Created,
            Self::Created => Self::Alphabetical,
            Self::Alphabetical => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecurrenceFrequency {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl RecurrenceFrequency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "daily" | "day" => Ok(Self::Daily),
            "weekly" | "week" => Ok(Self::Weekly),
            "monthly" | "month" => Ok(Self::Monthly),
            "yearly" | "year" => Ok(Self::Yearly),
            other => Err(Error::InvalidValue(format!("unknown recurrence: {other}"))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recurrence {
    pub frequency: RecurrenceFrequency,
    #[serde(default = "default_interval")]
    pub interval: u32,
    /// ISO weekday numbers: 1 = Monday, 7 = Sunday. Used by weekly recurrence.
    #[serde(default)]
    pub weekdays: Vec<u8>,
    #[serde(default)]
    pub end_date: Option<DateTime<Utc>>,
}

fn default_interval() -> u32 {
    1
}

impl Recurrence {
    pub fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let interval = self.interval.max(1) as i64;
        let candidate = match self.frequency {
            RecurrenceFrequency::Daily => {
                let days =
                    after.checked_add_signed(Duration::days(interval)).map(|dt| dt.date_naive());
                days.map(|date| adjust_date(after, date))
            }
            RecurrenceFrequency::Weekly => {
                let weekdays: Vec<Weekday> = if self.weekdays.is_empty() {
                    vec![after.weekday()]
                } else {
                    self.weekdays.iter().filter_map(|d| weekday_from_iso(*d)).collect()
                };
                if weekdays.is_empty() {
                    None
                } else {
                    let start_week = start_of_week(after.date_naive());
                    let mut found = None;
                    // Search enough weeks to cover the interval.
                    for week in 0..=(interval * 2 + 1) {
                        let base = start_week
                            .checked_add_signed(Duration::days(week * interval * 7))
                            .unwrap();
                        for wd in 0..7 {
                            let date = base.checked_add_signed(Duration::days(wd)).unwrap();
                            let date_wd = weekday_from_iso(iso_weekday(date)).unwrap();
                            if !weekdays.contains(&date_wd) {
                                continue;
                            }
                            let candidate = adjust_date(after, date);
                            if candidate > after
                                && (week == 0
                                    || self.weekdays.is_empty()
                                    || is_valid_week(week, interval, weekdays.len()))
                            {
                                found = Some(candidate);
                                break;
                            }
                        }
                        if found.is_some() {
                            break;
                        }
                    }
                    found
                }
            }
            RecurrenceFrequency::Monthly => {
                after.checked_add_months(Months::new(self.interval.max(1)))
            }
            RecurrenceFrequency::Yearly => {
                after.checked_add_months(Months::new(self.interval.max(1).saturating_mul(12)))
            }
        }?;
        if let Some(end) = self.end_date {
            if candidate > end {
                return None;
            }
        }
        Some(candidate)
    }

    pub fn to_rule_string(&self) -> String {
        let freq = match self.frequency {
            RecurrenceFrequency::Daily => "DAILY",
            RecurrenceFrequency::Weekly => "WEEKLY",
            RecurrenceFrequency::Monthly => "MONTHLY",
            RecurrenceFrequency::Yearly => "YEARLY",
        };
        let mut out = format!("FREQ={freq};INTERVAL={}", self.interval.max(1));
        if self.frequency == RecurrenceFrequency::Weekly && !self.weekdays.is_empty() {
            let days: Vec<&str> = self
                .weekdays
                .iter()
                .filter_map(|d| match d {
                    1 => Some("MO"),
                    2 => Some("TU"),
                    3 => Some("WE"),
                    4 => Some("TH"),
                    5 => Some("FR"),
                    6 => Some("SA"),
                    7 => Some("SU"),
                    _ => None,
                })
                .collect();
            if !days.is_empty() {
                out.push_str(";BYDAY=");
                out.push_str(&days.join(","));
            }
        }
        out
    }

    pub fn from_rule_string(rule: &str, end_date: Option<DateTime<Utc>>) -> Result<Self> {
        let mut frequency = None;
        let mut interval = 1;
        let mut weekdays = Vec::new();
        for part in rule.split(';') {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            match key.to_ascii_uppercase().as_str() {
                "FREQ" => {
                    frequency = Some(match value.to_ascii_uppercase().as_str() {
                        "DAILY" => RecurrenceFrequency::Daily,
                        "WEEKLY" => RecurrenceFrequency::Weekly,
                        "MONTHLY" => RecurrenceFrequency::Monthly,
                        "YEARLY" => RecurrenceFrequency::Yearly,
                        other => {
                            return Err(Error::InvalidValue(format!(
                                "unsupported recurrence frequency: {other}"
                            )));
                        }
                    });
                }
                "INTERVAL" => {
                    interval = value.parse::<u32>().unwrap_or(1).max(1);
                }
                "BYDAY" => {
                    for day in value.split(',') {
                        let wd = match day.trim().to_ascii_uppercase().as_str() {
                            "MO" => 1,
                            "TU" => 2,
                            "WE" => 3,
                            "TH" => 4,
                            "FR" => 5,
                            "SA" => 6,
                            "SU" => 7,
                            _ => continue,
                        };
                        if !weekdays.contains(&wd) {
                            weekdays.push(wd);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(Self {
            frequency: frequency.unwrap_or(RecurrenceFrequency::Daily),
            interval,
            weekdays,
            end_date,
        })
    }
}

fn iso_weekday(date: chrono::NaiveDate) -> u8 {
    date.weekday().number_from_monday() as u8
}

fn weekday_from_iso(value: u8) -> Option<Weekday> {
    match value {
        1 => Some(Weekday::Mon),
        2 => Some(Weekday::Tue),
        3 => Some(Weekday::Wed),
        4 => Some(Weekday::Thu),
        5 => Some(Weekday::Fri),
        6 => Some(Weekday::Sat),
        7 => Some(Weekday::Sun),
        _ => None,
    }
}

fn start_of_week(date: chrono::NaiveDate) -> chrono::NaiveDate {
    date - Duration::days(date.weekday().num_days_from_monday() as i64)
}

fn adjust_date(base: DateTime<Utc>, date: chrono::NaiveDate) -> DateTime<Utc> {
    let time = base.time();
    DateTime::<Utc>::from_naive_utc_and_offset(date.and_time(time), Utc)
}

fn is_valid_week(_week: i64, _interval: i64, _weekdays: usize) -> bool {
    // Candidate date already determines the calendar week; the first matching
    // week is always acceptable. Kept for clarity if week offsets are extended.
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub color: String,
    pub is_inbox: bool,
    pub is_favorite: bool,
    pub is_archived: bool,
    pub view_style: ProjectViewStyle,
    pub sort_order: i64,
    pub parent_id: Option<String>,
    pub collapsed: bool,
    pub description: String,
    pub due_date: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub emoji: String,
    #[serde(default)]
    pub show_completed: bool,
    #[serde(default)]
    pub sorted_by: ProjectSort,
}

#[derive(Debug, Clone, Default)]
pub struct NewProject {
    pub name: String,
    pub color: String,
    pub is_favorite: bool,
    pub view_style: ProjectViewStyle,
    pub parent_id: Option<String>,
    pub description: String,
    pub due_date: Option<DateTime<Utc>>,
    pub emoji: String,
    pub show_completed: bool,
    pub sorted_by: ProjectSort,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Section {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub color: String,
    pub section_order: i64,
    pub collapsed: bool,
    pub archived: bool,
    pub description: String,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Label {
    pub id: String,
    pub name: String,
    pub color: String,
    pub item_order: i64,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Task {
    pub id: String,
    pub content: String,
    pub description: String,
    pub project_id: String,
    pub section_id: Option<String>,
    pub parent_id: Option<String>,
    pub priority: Priority,
    pub due_date: Option<DateTime<Utc>>,
    pub deadline: Option<DateTime<Utc>>,
    pub completed: bool,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub child_order: i64,
    pub pinned: bool,
    pub collapsed: bool,
    pub labels: Vec<String>,
    pub recurrence: Option<Recurrence>,
    pub trashed: bool,
}

#[derive(Debug, Clone, Default)]
pub struct NewTask {
    pub content: String,
    pub description: String,
    pub project_id: Option<String>,
    pub section_id: Option<String>,
    pub parent_id: Option<String>,
    pub priority: Priority,
    pub due_date: Option<DateTime<Utc>>,
    pub deadline: Option<DateTime<Utc>>,
    pub pinned: bool,
    pub labels: Vec<String>,
    pub recurrence: Option<Recurrence>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Reminder {
    pub id: String,
    pub task_id: String,
    pub remind_at: Option<DateTime<Utc>>,
    pub offset_minutes: Option<i64>,
    pub fired_at: Option<DateTime<Utc>>,
}

impl Reminder {
    pub fn effective_at(&self, task: &Task) -> Option<DateTime<Utc>> {
        if let Some(at) = self.remind_at {
            return Some(at);
        }
        let offset = self.offset_minutes?;
        let due = task.due_date?;
        Some(due + Duration::minutes(offset))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Attachment {
    pub id: String,
    pub task_id: String,
    pub file_name: String,
    pub file_path: String,
    pub file_type: String,
    pub file_size: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TaskView {
    #[default]
    All,
    Inbox,
    Today,
    Upcoming,
    Completed,
    Project,
    Label,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TaskSort {
    #[default]
    Manual,
    DueDate,
    Priority,
    Created,
    Alphabetical,
}

#[derive(Debug, Clone, Default)]
pub struct TaskFilter {
    pub view: TaskView,
    pub project_id: Option<String>,
    pub section_id: Option<String>,
    pub label_id: Option<String>,
    pub search: Option<String>,
    pub include_completed: bool,
    pub sort_by: TaskSort,
    pub parent_id: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TaskCounts {
    pub inbox: usize,
    pub today: usize,
    pub scheduled: usize,
    pub completed: usize,
    pub by_project: std::collections::BTreeMap<String, usize>,
}
