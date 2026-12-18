use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::models::{Attachment, Label, Priority, Project, Recurrence, Reminder, Section, Task};
use crate::store::{ImportReport, Store};

fn escape_text(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\r', "")
        .replace('\n', "\\n")
}

fn unescape_text(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') | Some('N') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn fold_line(line: &str) -> Vec<String> {
    const LIMIT: usize = 75;
    if line.len() <= LIMIT {
        return vec![line.to_string()];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in line.chars() {
        if current.len() + ch.len_utf8() > LIMIT && !current.is_empty() {
            out.push(current);
            current = String::from(" ");
        }
        current.push(ch);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn dt_to_ics(dt: &DateTime<Utc>) -> String {
    dt.format("%Y%m%dT%H%M%SZ").to_string()
}

fn parse_ics_datetime(value: &str) -> Option<DateTime<Utc>> {
    let value = value.trim();
    for fmt in ["%Y%m%dT%H%M%SZ", "%Y%m%dT%H%M%S"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(value, fmt) {
            return Some(Utc.from_utc_datetime(&naive));
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(value, "%Y%m%d") {
        return Some(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?));
    }
    DateTime::parse_from_rfc3339(value).map(|dt| dt.with_timezone(&Utc)).ok()
}

impl Store {
    pub fn export_ics(&self) -> Result<String> {
        let projects: HashMap<String, Project> = self
            .list_projects()?
            .into_iter()
            .map(|project| (project.id.clone(), project))
            .collect();
        let labels: HashMap<String, Label> =
            self.list_labels()?.into_iter().map(|label| (label.id.clone(), label)).collect();
        let sections: HashMap<String, Section> = self
            .list_all_sections()?
            .into_iter()
            .map(|section| (section.id.clone(), section))
            .collect();
        let now = Utc::now();
        let mut lines = vec![
            "BEGIN:VCALENDAR".to_string(),
            "VERSION:2.0".to_string(),
            "PRODID:-//Cosmic Planify//Cosmic Planify//EN".to_string(),
            "CALSCALE:GREGORIAN".to_string(),
        ];
        let mut tasks = self.list_all_tasks()?;
        tasks.sort_by(|a, b| {
            (a.parent_id.is_some(), &a.created_at, &a.id).cmp(&(
                b.parent_id.is_some(),
                &b.created_at,
                &b.id,
            ))
        });
        for task in tasks {
            let project_name =
                projects.get(&task.project_id).map(|p| p.name.as_str()).unwrap_or("Inbox");
            lines.push("BEGIN:VTODO".to_string());
            lines.push(format!("UID:{}", escape_text(&task.id)));
            lines.push(format!("DTSTAMP:{}", dt_to_ics(&now)));
            if let Some(created) = task.created_at {
                lines.push(format!("CREATED:{}", dt_to_ics(&created)));
            }
            if let Some(updated) = task.updated_at {
                lines.push(format!("LAST-MODIFIED:{}", dt_to_ics(&updated)));
            }
            lines.push(format!("SUMMARY:{}", escape_text(&task.content)));
            if !task.description.is_empty() {
                lines.push(format!("DESCRIPTION:{}", escape_text(&task.description)));
            }
            if let Some(due) = task.due_date {
                lines.push(format!("DUE:{}", dt_to_ics(&due)));
            }
            if task.priority != Priority::None {
                lines.push(format!("PRIORITY:{}", task.priority.to_ics()));
            }
            if task.completed {
                lines.push("STATUS:COMPLETED".to_string());
                if let Some(completed_at) = task.completed_at {
                    lines.push(format!("COMPLETED:{}", dt_to_ics(&completed_at)));
                }
            } else {
                lines.push("STATUS:NEEDS-ACTION".to_string());
            }
            let label_names: Vec<String> = task
                .labels
                .iter()
                .filter_map(|id| labels.get(id).map(|l| escape_text(&l.name)))
                .collect();
            if !label_names.is_empty() {
                lines.push(format!("CATEGORIES:{}", label_names.join(",")));
            }
            lines.push(format!("X-COSMIC-PROJECT:{}", escape_text(project_name)));
            if let Some(section_id) = &task.section_id {
                if let Some(section) = sections.get(section_id) {
                    lines.push(format!("X-COSMIC-SECTION:{}", escape_text(&section.name)));
                }
            }
            if let Some(parent_id) = &task.parent_id {
                lines.push(format!("RELATED-TO:{}", escape_text(parent_id)));
            }
            if let Some(recurrence) = &task.recurrence {
                lines.push(format!("X-COSMIC-RECURRENCE:{}", recurrence.to_rule_string()));
                if let Some(end) = recurrence.end_date {
                    lines.push(format!("X-COSMIC-RECURRENCE-END:{}", dt_to_ics(&end)));
                }
            }
            if task.pinned {
                lines.push("X-COSMIC-PINNED:TRUE".to_string());
            }
            if task.completed {
                lines.push(format!("X-COSMIC-DONE:{}", task.completed as u8));
            }
            lines.push("END:VTODO".to_string());
        }
        lines.push("END:VCALENDAR".to_string());
        let mut out = String::new();
        for line in lines {
            for folded in fold_line(&line) {
                out.push_str(&folded);
                out.push_str("\r\n");
            }
        }
        Ok(out)
    }

    pub fn import_ics(&mut self, input: &str) -> Result<ImportReport> {
        let unfolded = unfold_lines(input);
        let blocks = component_blocks(&unfolded, &["VTODO", "VEVENT"]);
        let mut report = ImportReport::default();
        let mut pending_parents: Vec<(String, String)> = Vec::new();

        for block in blocks {
            let mut props: HashMap<String, String> = HashMap::new();
            for (key, value) in block {
                props.insert(key, value);
            }
            let summary =
                props.get("SUMMARY").map(|v| unescape_text(v)).filter(|v| !v.trim().is_empty());
            let Some(content) = summary else {
                report.skipped += 1;
                continue;
            };
            let description =
                props.get("DESCRIPTION").map(|v| unescape_text(v)).unwrap_or_default();
            let due_date = props
                .get("DUE")
                .or_else(|| props.get("DTSTART"))
                .and_then(|v| parse_ics_datetime(v));
            let deadline = props.get("X-COSMIC-DEADLINE").and_then(|v| parse_ics_datetime(v));
            let priority = props
                .get("PRIORITY")
                .and_then(|v| v.trim().parse::<u8>().ok())
                .map(Priority::from_ics)
                .unwrap_or_default();
            let completed =
                props.get("STATUS").is_some_and(|v| v.trim().eq_ignore_ascii_case("COMPLETED"));
            let completed_at = props
                .get("COMPLETED")
                .and_then(|v| parse_ics_datetime(v))
                .or_else(|| if completed { Some(Utc::now()) } else { None });
            let created_at = props.get("CREATED").and_then(|v| parse_ics_datetime(v));
            let updated_at = props.get("LAST-MODIFIED").and_then(|v| parse_ics_datetime(v));
            let project_name = props
                .get("X-COSMIC-PROJECT")
                .map(|v| unescape_text(v))
                .unwrap_or_else(|| "Inbox".to_string());
            let project = self.find_or_create_project_by_name(&project_name)?;
            let section_id = match props.get("X-COSMIC-SECTION").map(|v| unescape_text(v)) {
                Some(name) if !name.trim().is_empty() => {
                    let existing = self
                        .list_sections(&project.id)?
                        .into_iter()
                        .find(|s| s.name.eq_ignore_ascii_case(name.trim()));
                    Some(match existing {
                        Some(section) => section.id,
                        None => self.create_section(&project.id, name.trim())?.id,
                    })
                }
                _ => None,
            };
            let mut labels = Vec::new();
            if let Some(categories) = props.get("CATEGORIES") {
                for category in split_categories(categories) {
                    let name = unescape_text(category.trim());
                    if name.is_empty() {
                        continue;
                    }
                    let label = self.find_or_create_label_by_name(&name)?;
                    labels.push(label.id);
                }
            }
            let recurrence = props.get("X-COSMIC-RECURRENCE").and_then(|rule| {
                let end_date =
                    props.get("X-COSMIC-RECURRENCE-END").and_then(|v| parse_ics_datetime(v));
                Recurrence::from_rule_string(rule, end_date).ok()
            });
            let pinned = props.get("X-COSMIC-PINNED").is_some_and(|v| {
                matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes")
            });
            let uid = props
                .get("UID")
                .map(|v| unescape_text(v))
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

            let existing = self.get_task(&uid)?;
            let mut task = if let Some(mut existing) = existing {
                existing.content = content;
                existing.description = description;
                existing.project_id = project.id.clone();
                existing.section_id = section_id;
                existing.priority = priority;
                existing.due_date = due_date;
                existing.deadline = deadline;
                existing.completed = completed;
                existing.completed_at = completed_at;
                existing.updated_at = updated_at.or(Some(Utc::now()));
                existing.pinned = pinned;
                existing.labels = labels;
                existing.recurrence = recurrence;
                existing
            } else {
                Task {
                    id: uid.clone(),
                    content,
                    description,
                    project_id: project.id.clone(),
                    section_id,
                    parent_id: None,
                    priority,
                    due_date,
                    deadline,
                    completed,
                    completed_at,
                    created_at: created_at.or(Some(Utc::now())),
                    updated_at: updated_at.or(Some(Utc::now())),
                    child_order: 0,
                    pinned,
                    collapsed: false,
                    labels,
                    recurrence,
                    trashed: false,
                }
            };
            if let Some(parent) = props.get("RELATED-TO").map(|v| unescape_text(v)) {
                if self.get_task(&parent)?.is_some() {
                    task.parent_id = Some(parent);
                } else {
                    pending_parents.push((uid.clone(), parent));
                }
            }
            self.insert_task_raw(&task)?;
            report.created += 1;
        }
        for (task_id, parent_id) in pending_parents {
            if let Some(mut task) = self.get_task(&task_id)? {
                if self.get_task(&parent_id)?.is_some() {
                    task.parent_id = Some(parent_id);
                    self.save_task(&task)?;
                }
            }
        }
        Ok(report)
    }
}

fn unfold_lines(input: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in input.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        if raw.is_empty() {
            continue;
        }
        if let Some(rest) = raw.strip_prefix(' ').or_else(|| raw.strip_prefix('\t')) {
            if let Some(last) = lines.last_mut() {
                last.push_str(rest);
                continue;
            }
        }
        lines.push(raw.to_string());
    }
    lines
}

fn split_property(line: &str) -> Option<(String, String)> {
    let (name_part, value) = line.split_once(':')?;
    let name = name_part.split(';').next()?.trim().to_ascii_uppercase();
    Some((name, value.to_string()))
}

fn component_blocks(lines: &[String], components: &[&str]) -> Vec<Vec<(String, String)>> {
    let mut blocks = Vec::new();
    let mut current: Option<Vec<(String, String)>> = None;
    let mut depth = 0usize;
    for line in lines {
        let upper = line.trim().to_ascii_uppercase();
        if let Some(component) =
            components.iter().find(|component| upper == format!("BEGIN:{component}"))
        {
            let _ = component;
            current = Some(Vec::new());
            depth = 1;
            continue;
        }
        if current.is_none() {
            continue;
        }
        if upper.starts_with("BEGIN:") {
            depth += 1;
        }
        if upper.starts_with("END:") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                if let Some(block) = current.take() {
                    blocks.push(block);
                }
                continue;
            }
        }
        if let Some(block) = current.as_mut() {
            if let Some(pair) = split_property(line) {
                block.push(pair);
            }
        }
    }
    blocks
}

fn split_categories(value: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0usize;
    let mut escaped = false;
    for (index, ch) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            ',' => {
                result.push(&value[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    result.push(&value[start..]);
    result
}

#[allow(dead_code)]
fn _unused_types(_: Option<(Attachment, Reminder, Project)>) -> Result<()> {
    Err(Error::InvalidValue(String::new()))
}
