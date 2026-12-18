use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::error::{Error, Result};
use crate::models::{Priority, Task};
use crate::store::{ImportReport, Store};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CsvRow {
    #[serde(default)]
    id: String,
    content: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    project_id: String,
    #[serde(default)]
    project: String,
    #[serde(default)]
    section: String,
    #[serde(default)]
    priority: String,
    #[serde(default)]
    due_date: String,
    #[serde(default)]
    deadline: String,
    #[serde(default)]
    completed: String,
    #[serde(default)]
    completed_at: String,
    #[serde(default)]
    pinned: String,
    #[serde(default)]
    labels: String,
    #[serde(default)]
    parent_id: String,
    #[serde(default)]
    created_at: String,
    #[serde(default)]
    updated_at: String,
}

impl Store {
    pub fn export_csv(&self) -> Result<String> {
        let projects: HashMap<String, String> =
            self.list_projects()?.into_iter().map(|project| (project.id, project.name)).collect();
        let labels: HashMap<String, String> =
            self.list_labels()?.into_iter().map(|label| (label.id, label.name)).collect();
        let sections: HashMap<String, String> = self
            .list_all_sections()?
            .into_iter()
            .map(|section| (section.id, section.name))
            .collect();
        let mut writer = csv::Writer::from_writer(Vec::new());
        for task in self.list_all_tasks()? {
            let row = CsvRow {
                id: task.id,
                content: task.content,
                description: task.description,
                project_id: task.project_id.clone(),
                project: projects.get(&task.project_id).cloned().unwrap_or_default(),
                section: task
                    .section_id
                    .as_ref()
                    .and_then(|id| sections.get(id).cloned())
                    .unwrap_or_default(),
                priority: task.priority.as_str().to_string(),
                due_date: task.due_date.map(|dt| dt.to_rfc3339()).unwrap_or_default(),
                deadline: task.deadline.map(|dt| dt.to_rfc3339()).unwrap_or_default(),
                completed: task.completed.to_string(),
                completed_at: task.completed_at.map(|dt| dt.to_rfc3339()).unwrap_or_default(),
                pinned: task.pinned.to_string(),
                labels: task
                    .labels
                    .iter()
                    .filter_map(|id| labels.get(id).cloned())
                    .collect::<Vec<_>>()
                    .join(";"),
                parent_id: task.parent_id.unwrap_or_default(),
                created_at: task.created_at.map(|dt| dt.to_rfc3339()).unwrap_or_default(),
                updated_at: task.updated_at.map(|dt| dt.to_rfc3339()).unwrap_or_default(),
            };
            writer.serialize(row)?;
        }
        let bytes = writer.into_inner().map_err(|err| Error::Io(std::io::Error::other(err)))?;
        String::from_utf8(bytes).map_err(|err| Error::Parse(err.to_string()))
    }

    pub fn import_csv(&mut self, input: &str) -> Result<ImportReport> {
        let mut reader = csv::Reader::from_reader(input.as_bytes());
        let mut report = ImportReport::default();
        let mut pending_parents: Vec<(String, String)> = Vec::new();
        for record in reader.deserialize::<CsvRow>() {
            let row = match record {
                Ok(row) => row,
                Err(err) => {
                    report.skipped += 1;
                    let _ = err;
                    continue;
                }
            };
            let content = row.content.trim();
            if content.is_empty() {
                report.skipped += 1;
                continue;
            }
            let project_name = if row.project.trim().is_empty() {
                if row.project_id.trim().is_empty() {
                    "Inbox".to_string()
                } else {
                    self.get_project(row.project_id.trim())?
                        .map(|p| p.name)
                        .unwrap_or_else(|| "Inbox".to_string())
                }
            } else {
                row.project.trim().to_string()
            };
            let project = self.find_or_create_project_by_name(&project_name)?;
            let section_id = if row.section.trim().is_empty() {
                None
            } else {
                let name = row.section.trim();
                let existing = self
                    .list_sections(&project.id)?
                    .into_iter()
                    .find(|s| s.name.eq_ignore_ascii_case(name));
                Some(match existing {
                    Some(section) => section.id,
                    None => self.create_section(&project.id, name)?.id,
                })
            };
            let priority = Priority::parse(&row.priority).unwrap_or_default();
            let due_date = parse_csv_dt(&row.due_date);
            let deadline = parse_csv_dt(&row.deadline);
            let completed = parse_bool(&row.completed);
            let completed_at = parse_csv_dt(&row.completed_at);
            let pinned = parse_bool(&row.pinned);
            let created_at = parse_csv_dt(&row.created_at);
            let updated_at = parse_csv_dt(&row.updated_at);
            let mut labels = Vec::new();
            for label_name in row.labels.split(';') {
                let name = label_name.trim();
                if name.is_empty() {
                    continue;
                }
                let label = self.find_or_create_label_by_name(name)?;
                labels.push(label.id);
            }
            let id = if row.id.trim().is_empty() {
                Uuid::new_v4().to_string()
            } else {
                row.id.trim().to_string()
            };
            let existing = self.get_task(&id)?;
            let task = if let Some(mut existing) = existing {
                existing.content = content.to_string();
                existing.description = row.description;
                existing.project_id = project.id.clone();
                existing.section_id = section_id;
                existing.priority = priority;
                existing.due_date = due_date;
                existing.deadline = deadline;
                existing.completed = completed;
                existing.completed_at = completed_at;
                existing.pinned = pinned;
                existing.labels = labels;
                existing.updated_at = updated_at.or(Some(Utc::now()));
                existing
            } else {
                Task {
                    id: id.clone(),
                    content: content.to_string(),
                    description: row.description,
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
                    recurrence: None,
                    trashed: false,
                }
            };
            if !row.parent_id.trim().is_empty() {
                let parent_id = row.parent_id.trim().to_string();
                if self.get_task(&parent_id)?.is_some() {
                    let mut task = task;
                    task.parent_id = Some(parent_id);
                    self.insert_task_raw(&task)?;
                } else {
                    self.insert_task_raw(&task)?;
                    pending_parents.push((id.clone(), parent_id));
                }
            } else {
                self.insert_task_raw(&task)?;
            }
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

fn parse_bool(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "y")
}

fn parse_csv_dt(value: &str) -> Option<DateTime<Utc>> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    DateTime::parse_from_rfc3339(value).map(|dt| dt.with_timezone(&Utc)).ok()
}
