use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::error::{Error, Result};
use crate::models::{Attachment, Label, Project, Reminder, Section, Task};
use crate::store::{ImportReport, Store};

pub const BACKUP_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Backup {
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub sections: Vec<Section>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub reminders: Vec<Reminder>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
}

impl Store {
    pub fn export_backup_json(&self) -> Result<String> {
        let mut settings = BTreeMap::new();
        let mut stmt = self.db.conn.prepare("SELECT key, value FROM settings ORDER BY key")?;
        let rows =
            stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        for row in rows {
            let (key, value) = row?;
            settings.insert(key, value);
        }
        let backup = Backup {
            version: BACKUP_VERSION,
            exported_at: Utc::now(),
            projects: self.list_projects()?,
            sections: self.list_all_sections()?,
            labels: self.list_labels()?,
            tasks: self.list_all_tasks()?,
            reminders: self.list_all_reminders()?,
            attachments: self.list_all_attachments()?,
            settings,
        };
        Ok(serde_json::to_string_pretty(&backup)?)
    }

    pub fn import_backup_json(&mut self, json: &str) -> Result<ImportReport> {
        let backup: Backup = serde_json::from_str(json)
            .map_err(|err| Error::InvalidBackup(format!("cannot parse JSON backup: {err}")))?;
        if backup.version != BACKUP_VERSION {
            return Err(Error::InvalidBackup(format!(
                "unsupported backup version {} (expected {})",
                backup.version, BACKUP_VERSION
            )));
        }

        self.clear_all_data()?;

        // Projects may reference parent projects; insert parents before children.
        let projects = parents_first_projects(&backup.projects);
        for project in &projects {
            self.insert_project_raw(project)?;
        }
        for section in &backup.sections {
            self.insert_section_raw(section)?;
        }
        for label in &backup.labels {
            self.insert_label_raw(label)?;
        }
        let tasks = parents_first_tasks(&backup.tasks);
        for task in &tasks {
            self.insert_task_raw(task)?;
        }
        for reminder in &backup.reminders {
            self.insert_reminder_raw(reminder)?;
        }
        for attachment in &backup.attachments {
            self.insert_attachment_raw(attachment)?;
        }
        for (key, value) in &backup.settings {
            self.set_setting(key, value)?;
        }
        self.seed_inbox_migration()?;

        Ok(ImportReport {
            created: projects.len()
                + backup.sections.len()
                + backup.labels.len()
                + tasks.len()
                + backup.reminders.len()
                + backup.attachments.len(),
            updated: 0,
            skipped: 0,
        })
    }
}

fn parents_first_projects(projects: &[Project]) -> Vec<Project> {
    let mut remaining: Vec<Project> = projects.to_vec();
    let mut result = Vec::with_capacity(remaining.len());
    let mut inserted_ids = std::collections::HashSet::new();
    while !remaining.is_empty() {
        let before = remaining.len();
        let mut next = Vec::new();
        for project in remaining {
            let ready = project.parent_id.as_ref().is_none_or(|parent| {
                inserted_ids.contains(parent) || !projects.iter().any(|p| &p.id == parent)
            });
            if ready {
                inserted_ids.insert(project.id.clone());
                result.push(project);
            } else {
                next.push(project);
            }
        }
        remaining = next;
        if remaining.len() == before {
            // Break cycles in malformed data by inserting the rest as roots.
            for mut project in remaining {
                project.parent_id = None;
                result.push(project);
            }
            break;
        }
    }
    result
}

fn parents_first_tasks(tasks: &[Task]) -> Vec<Task> {
    let mut remaining: Vec<Task> = tasks.to_vec();
    let mut result = Vec::with_capacity(remaining.len());
    let mut inserted_ids = std::collections::HashSet::new();
    while !remaining.is_empty() {
        let before = remaining.len();
        let mut next = Vec::new();
        for task in remaining {
            let ready = task.parent_id.as_ref().is_none_or(|parent| {
                inserted_ids.contains(parent) || !tasks.iter().any(|t| &t.id == parent)
            });
            if ready {
                inserted_ids.insert(task.id.clone());
                result.push(task);
            } else {
                next.push(task);
            }
        }
        remaining = next;
        if remaining.len() == before {
            for mut task in remaining {
                task.parent_id = None;
                result.push(task);
            }
            break;
        }
    }
    result
}
