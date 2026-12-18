use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::db::{Database, dt_to_db, opt_db_to_dt, opt_dt_to_db};
use crate::error::{Error, Result};
use crate::models::{
    Attachment, INBOX_PROJECT_ID, Label, NewProject, NewTask, Priority, Project, ProjectSort,
    ProjectViewStyle, Recurrence, Reminder, Section, Task, TaskCounts, TaskFilter, TaskSort,
    TaskView,
};

pub const APP_ID: &str = "io.github.yshngg.cosmic-planify";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub created: usize,
    pub updated: usize,
    pub skipped: usize,
}

pub struct Store {
    pub(crate) db: Database,
}

impl Store {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self { db: Database::open(path)? })
    }

    pub fn open_in_memory() -> Result<Self> {
        Ok(Self { db: Database::open_in_memory()? })
    }

    pub fn default_data_dir() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join(APP_ID);
            }
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".local/share").join(APP_ID)
    }

    pub fn default_config_dir() -> PathBuf {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join(APP_ID);
            }
        }
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        PathBuf::from(home).join(".config").join(APP_ID)
    }

    pub fn default_db_path() -> PathBuf {
        Self::default_data_dir().join("database.db")
    }

    pub fn open_default() -> Result<Self> {
        Self::open(Self::default_db_path())
    }

    pub fn schema_version(&self) -> Result<i64> {
        self.db.schema_version()
    }

    // ----- Projects -----

    pub fn create_project(&mut self, new: NewProject) -> Result<Project> {
        let name = new.name.trim();
        if name.is_empty() {
            return Err(Error::InvalidValue("project name cannot be empty".into()));
        }
        let now = Utc::now();
        let id = Uuid::new_v4().to_string();
        let color = if new.color.trim().is_empty() { "#3584e4" } else { new.color.trim() };
        let max_order: i64 = self.db.conn.query_row(
            "SELECT COALESCE(MAX(sort_order), -1) FROM projects",
            [],
            |row| row.get(0),
        )?;
        self.db.conn.execute(
            "INSERT INTO projects
             (id, name, color, is_inbox, is_favorite, is_archived, view_style, sort_order,
              parent_id, collapsed, description, due_date, created_at, updated_at,
              emoji, show_completed, sorted_by)
             VALUES (?1, ?2, ?3, 0, ?4, 0, ?5, ?6, ?7, 0, ?8, ?9, ?10, ?10, ?11, ?12, ?13)",
            params![
                id,
                name,
                color,
                new.is_favorite as i64,
                new.view_style.as_str(),
                max_order + 1,
                new.parent_id,
                new.description,
                opt_dt_to_db(new.due_date.as_ref()),
                dt_to_db(&now),
                new.emoji,
                new.show_completed as i64,
                new.sorted_by.as_str(),
            ],
        )?;
        self.get_project(&id)?.ok_or_else(|| Error::NotFound(format!("project {id}")))
    }

    pub fn get_project(&self, id: &str) -> Result<Option<Project>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, name, color, is_inbox, is_favorite, is_archived, view_style, sort_order,
                    parent_id, collapsed, description, due_date, created_at, updated_at,
                    emoji, show_completed, sorted_by
             FROM projects WHERE id = ?1",
        )?;
        let project = stmt.query_row(params![id], row_to_project).optional()?.transpose()?;
        Ok(project)
    }

    pub fn resolve_project(&self, id_or_name: &str) -> Result<Option<Project>> {
        if let Some(project) = self.get_project(id_or_name)? {
            return Ok(Some(project));
        }
        let mut stmt = self.db.conn.prepare(
            "SELECT id FROM projects WHERE lower(name) = lower(?1) ORDER BY sort_order LIMIT 1",
        )?;
        let id: Option<String> =
            stmt.query_row(params![id_or_name.trim()], |row| row.get(0)).optional()?;
        match id {
            Some(id) => self.get_project(&id),
            None => Ok(None),
        }
    }

    pub fn list_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, name, color, is_inbox, is_favorite, is_archived, view_style, sort_order,
                    parent_id, collapsed, description, due_date, created_at, updated_at,
                    emoji, show_completed, sorted_by
             FROM projects ORDER BY is_inbox DESC, sort_order ASC, name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], row_to_project)?;
        let mut projects = Vec::new();
        for row in rows {
            projects.push(row??);
        }
        Ok(projects)
    }

    pub fn save_project(&mut self, project: &Project) -> Result<()> {
        if project.name.trim().is_empty() {
            return Err(Error::InvalidValue("project name cannot be empty".into()));
        }
        let now = dt_to_db(&Utc::now());
        let changed = self.db.conn.execute(
            "UPDATE projects SET name = ?2, color = ?3, is_favorite = ?4, is_archived = ?5,
                    view_style = ?6, sort_order = ?7, parent_id = ?8, collapsed = ?9,
                    description = ?10, due_date = ?11, updated_at = ?12, emoji = ?13,
                    show_completed = ?14, sorted_by = ?15
             WHERE id = ?1",
            params![
                project.id,
                project.name.trim(),
                project.color,
                project.is_favorite as i64,
                project.is_archived as i64,
                project.view_style.as_str(),
                project.sort_order,
                project.parent_id,
                project.collapsed as i64,
                project.description,
                opt_dt_to_db(project.due_date.as_ref()),
                now,
                project.emoji,
                project.show_completed as i64,
                project.sorted_by.as_str(),
            ],
        )?;
        if changed == 0 {
            return Err(Error::NotFound(format!("project {}", project.id)));
        }
        Ok(())
    }

    pub fn delete_project(&mut self, id: &str) -> Result<()> {
        if id == INBOX_PROJECT_ID || self.get_project(id)?.is_some_and(|p| p.is_inbox) {
            return Err(Error::InvalidValue("the inbox project cannot be deleted".into()));
        }
        self.db.conn.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn inbox_project(&self) -> Result<Project> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, name, color, is_inbox, is_favorite, is_archived, view_style, sort_order,
                    parent_id, collapsed, description, due_date, created_at, updated_at,
                    emoji, show_completed, sorted_by
             FROM projects WHERE is_inbox = 1 ORDER BY created_at LIMIT 1",
        )?;
        let project = stmt.query_row([], row_to_project).optional()?.transpose()?;
        project.ok_or_else(|| Error::NotFound("inbox project".into()))
    }

    // ----- Sections -----

    pub fn create_section(&mut self, project_id: &str, name: &str) -> Result<Section> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidValue("section name cannot be empty".into()));
        }
        self.get_project(project_id)?
            .ok_or_else(|| Error::NotFound(format!("project {project_id}")))?;
        let now = Utc::now();
        let id = Uuid::new_v4().to_string();
        let order: i64 = self.db.conn.query_row(
            "SELECT COALESCE(MAX(section_order), -1) FROM sections WHERE project_id = ?1",
            params![project_id],
            |row| row.get(0),
        )?;
        self.db.conn.execute(
            "INSERT INTO sections
             (id, project_id, name, color, section_order, collapsed, archived, description,
              created_at, updated_at)
             VALUES (?1, ?2, ?3, '', ?4, 0, 0, '', ?5, ?5)",
            params![id, project_id, name, order + 1, dt_to_db(&now)],
        )?;
        self.get_section(&id)?.ok_or_else(|| Error::NotFound(format!("section {id}")))
    }

    pub fn get_section(&self, id: &str) -> Result<Option<Section>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, project_id, name, color, section_order, collapsed, archived, description,
                    created_at, updated_at FROM sections WHERE id = ?1",
        )?;
        stmt.query_row(params![id], row_to_section).optional()?.transpose()
    }

    pub fn list_sections(&self, project_id: &str) -> Result<Vec<Section>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, project_id, name, color, section_order, collapsed, archived, description,
                    created_at, updated_at
             FROM sections WHERE project_id = ?1 ORDER BY section_order ASC, created_at ASC",
        )?;
        let rows = stmt.query_map(params![project_id], row_to_section)?;
        let mut sections = Vec::new();
        for row in rows {
            sections.push(row??);
        }
        Ok(sections)
    }

    pub fn list_all_sections(&self) -> Result<Vec<Section>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, project_id, name, color, section_order, collapsed, archived, description,
                    created_at, updated_at FROM sections ORDER BY project_id, section_order",
        )?;
        let rows = stmt.query_map([], row_to_section)?;
        let mut sections = Vec::new();
        for row in rows {
            sections.push(row??);
        }
        Ok(sections)
    }

    pub fn save_section(&mut self, section: &Section) -> Result<()> {
        if section.name.trim().is_empty() {
            return Err(Error::InvalidValue("section name cannot be empty".into()));
        }
        let changed = self.db.conn.execute(
            "UPDATE sections SET project_id = ?2, name = ?3, color = ?4, section_order = ?5,
                    collapsed = ?6, archived = ?7, description = ?8, updated_at = ?9
             WHERE id = ?1",
            params![
                section.id,
                section.project_id,
                section.name.trim(),
                section.color,
                section.section_order,
                section.collapsed as i64,
                section.archived as i64,
                section.description,
                dt_to_db(&Utc::now()),
            ],
        )?;
        if changed == 0 {
            return Err(Error::NotFound(format!("section {}", section.id)));
        }
        Ok(())
    }

    pub fn delete_section(&mut self, id: &str) -> Result<()> {
        self.db.conn.execute("DELETE FROM sections WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ----- Labels -----

    pub fn create_label(&mut self, name: &str, color: &str) -> Result<Label> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidValue("label name cannot be empty".into()));
        }
        let existing: Option<String> = self
            .db
            .conn
            .query_row(
                "SELECT id FROM labels WHERE lower(name) = lower(?1)",
                params![name],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(id) = existing {
            return self.get_label(&id)?.ok_or_else(|| Error::NotFound(format!("label {id}")));
        }
        let id = Uuid::new_v4().to_string();
        let order: i64 = self.db.conn.query_row(
            "SELECT COALESCE(MAX(item_order), -1) FROM labels",
            [],
            |row| row.get(0),
        )?;
        let color = if color.trim().is_empty() { "#3584e4" } else { color.trim() };
        self.db.conn.execute(
            "INSERT INTO labels (id, name, color, item_order, is_favorite)
             VALUES (?1, ?2, ?3, ?4, 0)",
            params![id, name, color, order + 1],
        )?;
        self.get_label(&id)?.ok_or_else(|| Error::NotFound(format!("label {id}")))
    }

    pub fn get_label(&self, id: &str) -> Result<Option<Label>> {
        let mut stmt = self
            .db
            .conn
            .prepare("SELECT id, name, color, item_order, is_favorite FROM labels WHERE id = ?1")?;
        Ok(stmt.query_row(params![id], row_to_label).optional()?)
    }

    pub fn find_label_by_name(&self, name: &str) -> Result<Option<Label>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, name, color, item_order, is_favorite FROM labels
             WHERE lower(name) = lower(?1) LIMIT 1",
        )?;
        Ok(stmt.query_row(params![name.trim()], row_to_label).optional()?)
    }

    pub fn list_labels(&self) -> Result<Vec<Label>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, name, color, item_order, is_favorite FROM labels
             ORDER BY item_order ASC, name COLLATE NOCASE ASC",
        )?;
        let rows = stmt.query_map([], row_to_label)?;
        let mut labels = Vec::new();
        for row in rows {
            labels.push(row?);
        }
        Ok(labels)
    }

    pub fn save_label(&mut self, label: &Label) -> Result<()> {
        if label.name.trim().is_empty() {
            return Err(Error::InvalidValue("label name cannot be empty".into()));
        }
        let changed = self.db.conn.execute(
            "UPDATE labels SET name = ?2, color = ?3, item_order = ?4, is_favorite = ?5
             WHERE id = ?1",
            params![
                label.id,
                label.name.trim(),
                label.color,
                label.item_order,
                label.is_favorite as i64,
            ],
        )?;
        if changed == 0 {
            return Err(Error::NotFound(format!("label {}", label.id)));
        }
        Ok(())
    }

    pub fn delete_label(&mut self, id: &str) -> Result<()> {
        self.db.conn.execute("DELETE FROM labels WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn labels_for_task(&self, task_id: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .db
            .conn
            .prepare("SELECT label_id FROM task_labels WHERE task_id = ?1 ORDER BY label_id")?;
        let rows = stmt.query_map(params![task_id], |row| row.get(0))?;
        let mut labels = Vec::new();
        for row in rows {
            labels.push(row?);
        }
        Ok(labels)
    }

    // ----- Tasks -----

    pub fn create_task(&mut self, new: NewTask) -> Result<Task> {
        if new.content.trim().is_empty() {
            return Err(Error::InvalidValue("task content cannot be empty".into()));
        }
        let project_id = match new.project_id {
            Some(id) if !id.trim().is_empty() => id,
            _ => self.inbox_project()?.id,
        };
        self.get_project(&project_id)?
            .ok_or_else(|| Error::NotFound(format!("project {project_id}")))?;
        if let Some(parent_id) = &new.parent_id {
            self.get_task(parent_id)?
                .ok_or_else(|| Error::NotFound(format!("parent task {parent_id}")))?;
        }
        let now = Utc::now();
        let id = Uuid::new_v4().to_string();
        let child_order: i64 = self.db.conn.query_row(
            "SELECT COALESCE(MAX(child_order), -1) FROM tasks
             WHERE project_id = ?1 AND parent_id IS ?2",
            params![project_id, new.parent_id],
            |row| row.get(0),
        )?;
        let recurrence = new.recurrence.as_ref().map(serde_json::to_string).transpose()?;
        self.db.conn.execute(
            "INSERT INTO tasks
             (id, content, description, project_id, section_id, parent_id, priority, due_date,
              deadline, completed, completed_at, created_at, updated_at, child_order, pinned,
              collapsed, recurrence, trashed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, NULL, ?10, ?10, ?11, ?12, 0, ?13, 0)",
            params![
                id,
                new.content.trim(),
                new.description,
                project_id,
                new.section_id,
                new.parent_id,
                new.priority.as_i64(),
                opt_dt_to_db(new.due_date.as_ref()),
                opt_dt_to_db(new.deadline.as_ref()),
                dt_to_db(&now),
                child_order + 1,
                new.pinned as i64,
                recurrence,
            ],
        )?;
        self.set_task_labels(&id, &new.labels)?;
        self.get_task(&id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))
    }

    pub fn get_task(&self, id: &str) -> Result<Option<Task>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, content, description, project_id, section_id, parent_id, priority,
                    due_date, deadline, completed, completed_at, created_at, updated_at,
                    child_order, pinned, collapsed, recurrence, trashed
             FROM tasks WHERE id = ?1",
        )?;
        let task = stmt.query_row(params![id], row_to_task).optional()?.transpose()?;
        match task {
            Some(mut task) => {
                task.labels = self.labels_for_task(&task.id)?;
                Ok(Some(task))
            }
            None => Ok(None),
        }
    }

    pub fn find_task(&self, id_or_prefix: &str) -> Result<Option<Task>> {
        if let Some(task) = self.get_task(id_or_prefix)? {
            return Ok(Some(task));
        }
        if id_or_prefix.len() < 2 {
            return Ok(None);
        }
        let mut stmt = self.db.conn.prepare(
            "SELECT id FROM tasks WHERE trashed = 0 AND id LIKE ?1 ORDER BY created_at LIMIT 1",
        )?;
        let pattern = format!("{}%", id_or_prefix.replace(['%', '_'], ""));
        let id: Option<String> = stmt.query_row(params![pattern], |row| row.get(0)).optional()?;
        match id {
            Some(id) => self.get_task(&id),
            None => Ok(None),
        }
    }

    pub fn save_task(&mut self, task: &Task) -> Result<Task> {
        if task.content.trim().is_empty() {
            return Err(Error::InvalidValue("task content cannot be empty".into()));
        }
        self.get_project(&task.project_id)?
            .ok_or_else(|| Error::NotFound(format!("project {}", task.project_id)))?;
        let existing =
            self.get_task(&task.id)?.ok_or_else(|| Error::NotFound(format!("task {}", task.id)))?;
        let completed_at = if task.completed {
            task.completed_at.or(existing.completed_at).or_else(|| Some(Utc::now()))
        } else {
            None
        };
        let recurrence = task.recurrence.as_ref().map(serde_json::to_string).transpose()?;
        self.db.conn.execute(
            "UPDATE tasks SET content = ?2, description = ?3, project_id = ?4, section_id = ?5,
                    parent_id = ?6, priority = ?7, due_date = ?8, deadline = ?9,
                    completed = ?10, completed_at = ?11, updated_at = ?12, child_order = ?13,
                    pinned = ?14, collapsed = ?15, recurrence = ?16, trashed = ?17
             WHERE id = ?1",
            params![
                task.id,
                task.content.trim(),
                task.description,
                task.project_id,
                task.section_id,
                task.parent_id,
                task.priority.as_i64(),
                opt_dt_to_db(task.due_date.as_ref()),
                opt_dt_to_db(task.deadline.as_ref()),
                task.completed as i64,
                opt_dt_to_db(completed_at.as_ref()),
                dt_to_db(&Utc::now()),
                task.child_order,
                task.pinned as i64,
                task.collapsed as i64,
                recurrence,
                task.trashed as i64,
            ],
        )?;
        self.set_task_labels(&task.id, &task.labels)?;
        self.get_task(&task.id)?.ok_or_else(|| Error::NotFound(format!("task {}", task.id)))
    }

    pub fn delete_task(&mut self, id: &str) -> Result<()> {
        self.db.conn.execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_completed(&mut self, id: &str, completed: bool) -> Result<Option<Task>> {
        let task = self.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        let now = Utc::now();
        if completed {
            self.db.conn.execute(
                "UPDATE tasks SET completed = 1, completed_at = ?2, updated_at = ?2 WHERE id = ?1",
                params![id, dt_to_db(&now)],
            )?;
            if let (Some(rule), Some(due)) = (&task.recurrence, task.due_date) {
                if let Some(next_due) = rule.next_after(due) {
                    let next = self.create_task(NewTask {
                        content: task.content.clone(),
                        description: task.description.clone(),
                        project_id: Some(task.project_id.clone()),
                        section_id: task.section_id.clone(),
                        parent_id: task.parent_id.clone(),
                        priority: task.priority,
                        due_date: Some(next_due),
                        deadline: task.deadline.map(|d| d + (next_due - due)),
                        pinned: task.pinned,
                        labels: task.labels.clone(),
                        recurrence: Some(rule.clone()),
                    })?;
                    return Ok(Some(next));
                }
            }
            Ok(None)
        } else {
            self.db.conn.execute(
                "UPDATE tasks SET completed = 0, completed_at = NULL, updated_at = ?2 WHERE id = ?1",
                params![id, dt_to_db(&now)],
            )?;
            Ok(None)
        }
    }

    pub fn list_tasks(&self, filter: &TaskFilter) -> Result<Vec<Task>> {
        self.list_tasks_at(filter, Utc::now())
    }

    pub fn list_tasks_at(&self, filter: &TaskFilter, now: DateTime<Utc>) -> Result<Vec<Task>> {
        let mut sql = String::from(
            "SELECT id, content, description, project_id, section_id, parent_id, priority,
                    due_date, deadline, completed, completed_at, created_at, updated_at,
                    child_order, pinned, collapsed, recurrence, trashed
             FROM tasks WHERE trashed = 0",
        );
        let mut values: Vec<Value> = Vec::new();

        match &filter.parent_id {
            Some(parent) => {
                sql.push_str(" AND parent_id = ?");
                values.push(Value::Text(parent.clone()));
            }
            None => sql.push_str(" AND parent_id IS NULL"),
        }

        match filter.view {
            TaskView::Today => {
                let end =
                    now.date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc() + Duration::days(1);
                sql.push_str(" AND completed = 0 AND due_date IS NOT NULL AND due_date < ?");
                values.push(Value::Text(dt_to_db(&end)));
            }
            TaskView::Upcoming => {
                sql.push_str(" AND completed = 0 AND due_date IS NOT NULL");
            }
            TaskView::Completed => {
                sql.push_str(" AND completed = 1");
            }
            TaskView::Inbox => {
                sql.push_str(" AND completed = 0 AND project_id = ?");
                values.push(Value::Text(self.db.inbox_project_id()?));
            }
            TaskView::Project => {
                if let Some(project_id) = &filter.project_id {
                    sql.push_str(" AND project_id = ?");
                    values.push(Value::Text(project_id.clone()));
                }
                if !filter.include_completed {
                    sql.push_str(" AND completed = 0");
                }
            }
            TaskView::Label => {
                if !filter.include_completed {
                    sql.push_str(" AND completed = 0");
                }
            }
            TaskView::All => {
                if !filter.include_completed {
                    sql.push_str(" AND completed = 0");
                }
            }
        }

        if let Some(section_id) = &filter.section_id {
            sql.push_str(" AND section_id = ?");
            values.push(Value::Text(section_id.clone()));
        }
        if let Some(project_id) = &filter.project_id {
            if filter.view != TaskView::Project {
                sql.push_str(" AND project_id = ?");
                values.push(Value::Text(project_id.clone()));
            }
        }
        if let Some(label_id) = &filter.label_id {
            sql.push_str(" AND id IN (SELECT task_id FROM task_labels WHERE label_id = ?)");
            values.push(Value::Text(label_id.clone()));
        }
        if let Some(search) = &filter.search {
            let term = search.trim().to_lowercase();
            if !term.is_empty() {
                sql.push_str(" AND (lower(content) LIKE ? OR lower(description) LIKE ?)");
                let pattern = format!("%{}%", term.replace('%', "\\%").replace('_', "\\_"));
                values.push(Value::Text(pattern.clone()));
                values.push(Value::Text(pattern));
            }
        }

        let order = match filter.sort_by {
            TaskSort::Manual => {
                if filter.view == TaskView::Completed {
                    "completed_at DESC, id ASC"
                } else {
                    "pinned DESC, child_order ASC, created_at ASC, id ASC"
                }
            }
            TaskSort::DueDate => {
                "due_date IS NULL ASC, due_date ASC, priority DESC, created_at ASC"
            }
            TaskSort::Priority => "priority DESC, child_order ASC, created_at ASC",
            TaskSort::Created => "created_at DESC, id ASC",
            TaskSort::Alphabetical => "lower(content) ASC, id ASC",
        };
        sql.push_str(" ORDER BY ");
        sql.push_str(order);

        let mut stmt = self.db.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(values.iter()), row_to_task)?;
        let mut tasks = Vec::new();
        for row in rows {
            let mut task = row??;
            task.labels = self.labels_for_task(&task.id)?;
            tasks.push(task);
        }
        Ok(tasks)
    }

    pub fn reorder_projects(&mut self, ordered_ids: &[String]) -> Result<()> {
        let tx = self.db.conn.transaction()?;
        for (index, id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE projects SET sort_order = ?2 WHERE id = ?1 AND is_inbox = 0",
                params![id, (index as i64) + 1],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn reorder_sections(&mut self, project_id: &str, ordered_ids: &[String]) -> Result<()> {
        let tx = self.db.conn.transaction()?;
        for (index, id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE sections SET section_order = ?3 WHERE id = ?1 AND project_id = ?2",
                params![id, project_id, index as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn reorder_tasks(&mut self, ordered_ids: &[String]) -> Result<()> {
        let tx = self.db.conn.transaction()?;
        for (index, id) in ordered_ids.iter().enumerate() {
            tx.execute(
                "UPDATE tasks SET child_order = ?2 WHERE id = ?1",
                params![id, index as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn list_subtasks(&self, parent_id: &str) -> Result<Vec<Task>> {
        self.list_tasks(&TaskFilter {
            parent_id: Some(parent_id.to_string()),
            include_completed: true,
            ..Default::default()
        })
    }

    pub fn search_tasks(&self, query: &str) -> Result<Vec<Task>> {
        self.list_tasks(&TaskFilter {
            search: Some(query.to_string()),
            include_completed: true,
            ..Default::default()
        })
    }

    pub fn task_counts(&self, now: DateTime<Utc>) -> Result<TaskCounts> {
        let today_start = now.date_naive().and_hms_opt(0, 0, 0).unwrap().and_utc();
        let today_end = today_start + Duration::days(1);
        let inbox_id = self.db.inbox_project_id()?;
        let count = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> Result<usize> {
            let value: i64 = self.db.conn.query_row(sql, args, |row| row.get(0))?;
            Ok(value.max(0) as usize)
        };
        let inbox = count(
            "SELECT COUNT(*) FROM tasks WHERE trashed = 0 AND parent_id IS NULL AND completed = 0 AND project_id = ?1",
            &[&inbox_id],
        )?;
        let today = count(
            "SELECT COUNT(*) FROM tasks WHERE trashed = 0 AND parent_id IS NULL AND completed = 0
             AND due_date IS NOT NULL AND due_date >= ?1 AND due_date < ?2",
            &[&dt_to_db(&today_start), &dt_to_db(&today_end)],
        )?;
        let scheduled = count(
            "SELECT COUNT(*) FROM tasks WHERE trashed = 0 AND parent_id IS NULL AND completed = 0 AND due_date IS NOT NULL",
            &[],
        )?;
        let completed = count(
            "SELECT COUNT(*) FROM tasks WHERE trashed = 0 AND parent_id IS NULL AND completed = 1",
            &[],
        )?;
        let mut by_project = BTreeMap::new();
        let mut stmt = self.db.conn.prepare(
            "SELECT project_id, COUNT(*) FROM tasks
             WHERE trashed = 0 AND parent_id IS NULL AND completed = 0
             GROUP BY project_id",
        )?;
        let rows =
            stmt.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)))?;
        for row in rows {
            let (project_id, value) = row?;
            by_project.insert(project_id, value.max(0) as usize);
        }
        Ok(TaskCounts { inbox, today, scheduled, completed, by_project })
    }

    pub fn set_task_labels(&mut self, task_id: &str, labels: &[String]) -> Result<()> {
        self.db.conn.execute("DELETE FROM task_labels WHERE task_id = ?1", params![task_id])?;
        for label_id in labels {
            if self.get_label(label_id)?.is_some() {
                self.db.conn.execute(
                    "INSERT OR IGNORE INTO task_labels (task_id, label_id) VALUES (?1, ?2)",
                    params![task_id, label_id],
                )?;
            }
        }
        Ok(())
    }

    pub fn add_label_to_task(&mut self, task_id: &str, label_id: &str) -> Result<()> {
        self.get_task(task_id)?.ok_or_else(|| Error::NotFound(format!("task {task_id}")))?;
        self.get_label(label_id)?.ok_or_else(|| Error::NotFound(format!("label {label_id}")))?;
        self.db.conn.execute(
            "INSERT OR IGNORE INTO task_labels (task_id, label_id) VALUES (?1, ?2)",
            params![task_id, label_id],
        )?;
        Ok(())
    }

    pub fn remove_label_from_task(&mut self, task_id: &str, label_id: &str) -> Result<()> {
        self.db.conn.execute(
            "DELETE FROM task_labels WHERE task_id = ?1 AND label_id = ?2",
            params![task_id, label_id],
        )?;
        Ok(())
    }

    // ----- Reminders -----

    pub fn add_reminder(
        &mut self,
        task_id: &str,
        remind_at: Option<DateTime<Utc>>,
        offset_minutes: Option<i64>,
    ) -> Result<Reminder> {
        if remind_at.is_none() && offset_minutes.is_none() {
            return Err(Error::InvalidValue(
                "a reminder needs an absolute time or an offset".into(),
            ));
        }
        self.get_task(task_id)?.ok_or_else(|| Error::NotFound(format!("task {task_id}")))?;
        let id = Uuid::new_v4().to_string();
        self.db.conn.execute(
            "INSERT INTO reminders (id, task_id, remind_at, offset_minutes, fired_at)
             VALUES (?1, ?2, ?3, ?4, NULL)",
            params![id, task_id, opt_dt_to_db(remind_at.as_ref()), offset_minutes,],
        )?;
        self.get_reminder(&id)?.ok_or_else(|| Error::NotFound(format!("reminder {id}")))
    }

    pub fn get_reminder(&self, id: &str) -> Result<Option<Reminder>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, task_id, remind_at, offset_minutes, fired_at FROM reminders WHERE id = ?1",
        )?;
        stmt.query_row(params![id], row_to_reminder).optional()?.transpose()
    }

    pub fn list_reminders(&self, task_id: &str) -> Result<Vec<Reminder>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, task_id, remind_at, offset_minutes, fired_at FROM reminders
             WHERE task_id = ?1 AND fired_at IS NULL ORDER BY remind_at ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![task_id], row_to_reminder)?;
        let mut reminders = Vec::new();
        for row in rows {
            reminders.push(row??);
        }
        Ok(reminders)
    }

    pub fn list_all_reminders(&self) -> Result<Vec<Reminder>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, task_id, remind_at, offset_minutes, fired_at FROM reminders
             ORDER BY task_id, remind_at ASC, id ASC",
        )?;
        let rows = stmt.query_map([], row_to_reminder)?;
        let mut reminders = Vec::new();
        for row in rows {
            reminders.push(row??);
        }
        Ok(reminders)
    }

    pub fn delete_reminder(&mut self, id: &str) -> Result<()> {
        self.db.conn.execute("DELETE FROM reminders WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn due_reminders(&self, now: DateTime<Utc>) -> Result<Vec<(Reminder, Task)>> {
        let mut result = Vec::new();
        for reminder in self.list_all_reminders()? {
            if reminder.fired_at.is_some() {
                continue;
            }
            let Some(task) = self.get_task(&reminder.task_id)? else {
                continue;
            };
            if task.completed || task.trashed {
                continue;
            }
            if let Some(effective) = reminder.effective_at(&task) {
                if effective <= now {
                    result.push((reminder, task));
                }
            }
        }
        result.sort_by_key(|(reminder, task)| reminder.effective_at(task));
        Ok(result)
    }

    pub fn mark_reminder_fired(&mut self, id: &str, at: DateTime<Utc>) -> Result<()> {
        self.db.conn.execute(
            "UPDATE reminders SET fired_at = ?2 WHERE id = ?1",
            params![id, dt_to_db(&at)],
        )?;
        Ok(())
    }

    // ----- Attachments -----

    pub fn add_attachment(
        &mut self,
        task_id: &str,
        file_name: &str,
        file_path: &str,
        file_type: &str,
        file_size: i64,
    ) -> Result<Attachment> {
        self.get_task(task_id)?.ok_or_else(|| Error::NotFound(format!("task {task_id}")))?;
        let id = Uuid::new_v4().to_string();
        self.db.conn.execute(
            "INSERT INTO attachments (id, task_id, file_name, file_path, file_type, file_size)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, task_id, file_name, file_path, file_type, file_size],
        )?;
        Ok(Attachment {
            id,
            task_id: task_id.to_string(),
            file_name: file_name.to_string(),
            file_path: file_path.to_string(),
            file_type: file_type.to_string(),
            file_size,
        })
    }

    pub fn list_attachments(&self, task_id: &str) -> Result<Vec<Attachment>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, task_id, file_name, file_path, file_type, file_size
             FROM attachments WHERE task_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![task_id], |row| {
            Ok(Attachment {
                id: row.get(0)?,
                task_id: row.get(1)?,
                file_name: row.get(2)?,
                file_path: row.get(3)?,
                file_type: row.get(4)?,
                file_size: row.get(5)?,
            })
        })?;
        let mut attachments = Vec::new();
        for row in rows {
            attachments.push(row?);
        }
        Ok(attachments)
    }

    pub fn list_all_attachments(&self) -> Result<Vec<Attachment>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, task_id, file_name, file_path, file_type, file_size
             FROM attachments ORDER BY task_id, id",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Attachment {
                id: row.get(0)?,
                task_id: row.get(1)?,
                file_name: row.get(2)?,
                file_path: row.get(3)?,
                file_type: row.get(4)?,
                file_size: row.get(5)?,
            })
        })?;
        let mut attachments = Vec::new();
        for row in rows {
            attachments.push(row?);
        }
        Ok(attachments)
    }

    pub fn delete_attachment(&mut self, id: &str) -> Result<()> {
        self.db.conn.execute("DELETE FROM attachments WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ----- Settings -----

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let value = self
            .db
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", params![key], |row| row.get(0))
            .optional()?;
        Ok(value)
    }

    pub fn set_setting(&mut self, key: &str, value: &str) -> Result<()> {
        self.db.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    // ----- Low-level helpers used by importers -----

    pub(crate) fn insert_project_raw(&mut self, project: &Project) -> Result<()> {
        let now = Utc::now();
        self.db.conn.execute(
            "INSERT OR REPLACE INTO projects
             (id, name, color, is_inbox, is_favorite, is_archived, view_style, sort_order,
              parent_id, collapsed, description, due_date, created_at, updated_at,
              emoji, show_completed, sorted_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            params![
                project.id,
                project.name,
                project.color,
                project.is_inbox as i64,
                project.is_favorite as i64,
                project.is_archived as i64,
                project.view_style.as_str(),
                project.sort_order,
                project.parent_id,
                project.collapsed as i64,
                project.description,
                opt_dt_to_db(project.due_date.as_ref()),
                project.created_at.as_ref().map(dt_to_db).unwrap_or_else(|| dt_to_db(&now)),
                project.updated_at.as_ref().map(dt_to_db).unwrap_or_else(|| dt_to_db(&now)),
                project.emoji,
                project.show_completed as i64,
                project.sorted_by.as_str(),
            ],
        )?;
        Ok(())
    }

    pub(crate) fn insert_section_raw(&mut self, section: &Section) -> Result<()> {
        let now = Utc::now();
        self.db.conn.execute(
            "INSERT OR REPLACE INTO sections
             (id, project_id, name, color, section_order, collapsed, archived, description,
              created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                section.id,
                section.project_id,
                section.name,
                section.color,
                section.section_order,
                section.collapsed as i64,
                section.archived as i64,
                section.description,
                section.created_at.as_ref().map(dt_to_db).unwrap_or_else(|| dt_to_db(&now)),
                section.updated_at.as_ref().map(dt_to_db).unwrap_or_else(|| dt_to_db(&now)),
            ],
        )?;
        Ok(())
    }

    pub(crate) fn insert_label_raw(&mut self, label: &Label) -> Result<()> {
        self.db.conn.execute(
            "INSERT OR REPLACE INTO labels (id, name, color, item_order, is_favorite)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![label.id, label.name, label.color, label.item_order, label.is_favorite as i64,],
        )?;
        Ok(())
    }

    pub(crate) fn insert_task_raw(&mut self, task: &Task) -> Result<()> {
        let now = Utc::now();
        let recurrence = task.recurrence.as_ref().map(serde_json::to_string).transpose()?;
        self.db.conn.execute(
            "INSERT OR REPLACE INTO tasks
             (id, content, description, project_id, section_id, parent_id, priority, due_date,
              deadline, completed, completed_at, created_at, updated_at, child_order, pinned,
              collapsed, recurrence, trashed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            params![
                task.id,
                task.content,
                task.description,
                task.project_id,
                task.section_id,
                task.parent_id,
                task.priority.as_i64(),
                opt_dt_to_db(task.due_date.as_ref()),
                opt_dt_to_db(task.deadline.as_ref()),
                task.completed as i64,
                opt_dt_to_db(task.completed_at.as_ref()),
                task.created_at.as_ref().map(dt_to_db).unwrap_or_else(|| dt_to_db(&now)),
                task.updated_at.as_ref().map(dt_to_db).unwrap_or_else(|| dt_to_db(&now)),
                task.child_order,
                task.pinned as i64,
                task.collapsed as i64,
                recurrence,
                task.trashed as i64,
            ],
        )?;
        self.set_task_labels(&task.id, &task.labels)?;
        Ok(())
    }

    pub(crate) fn insert_reminder_raw(&mut self, reminder: &Reminder) -> Result<()> {
        self.db.conn.execute(
            "INSERT OR REPLACE INTO reminders (id, task_id, remind_at, offset_minutes, fired_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                reminder.id,
                reminder.task_id,
                opt_dt_to_db(reminder.remind_at.as_ref()),
                reminder.offset_minutes,
                opt_dt_to_db(reminder.fired_at.as_ref()),
            ],
        )?;
        Ok(())
    }

    pub(crate) fn insert_attachment_raw(&mut self, attachment: &Attachment) -> Result<()> {
        self.db.conn.execute(
            "INSERT OR REPLACE INTO attachments (id, task_id, file_name, file_path, file_type, file_size)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                attachment.id,
                attachment.task_id,
                attachment.file_name,
                attachment.file_path,
                attachment.file_type,
                attachment.file_size,
            ],
        )?;
        Ok(())
    }

    pub(crate) fn list_all_tasks(&self) -> Result<Vec<Task>> {
        let mut stmt = self.db.conn.prepare(
            "SELECT id, content, description, project_id, section_id, parent_id, priority,
                    due_date, deadline, completed, completed_at, created_at, updated_at,
                    child_order, pinned, collapsed, recurrence, trashed
             FROM tasks ORDER BY project_id, child_order, created_at",
        )?;
        let rows = stmt.query_map([], row_to_task)?;
        let mut tasks = Vec::new();
        for row in rows {
            let mut task = row??;
            task.labels = self.labels_for_task(&task.id)?;
            tasks.push(task);
        }
        Ok(tasks)
    }

    pub(crate) fn clear_all_data(&mut self) -> Result<()> {
        let tx = self.db.conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM attachments;
             DELETE FROM reminders;
             DELETE FROM task_labels;
             DELETE FROM tasks;
             DELETE FROM sections;
             DELETE FROM labels;
             DELETE FROM projects;
             DELETE FROM settings;",
        )?;
        tx.commit()?;
        self.seed_inbox_migration()?;
        Ok(())
    }

    pub(crate) fn seed_inbox_migration(&self) -> Result<()> {
        let now = dt_to_db(&Utc::now());
        self.db.conn.execute(
            "INSERT OR IGNORE INTO projects
             (id, name, color, is_inbox, is_favorite, is_archived, view_style, sort_order,
              collapsed, description, created_at, updated_at)
             VALUES (?1, 'Inbox', '#3584e4', 1, 1, 0, 'list', 0, 0, '', ?2, ?2)",
            params![INBOX_PROJECT_ID, now],
        )?;
        Ok(())
    }

    pub fn find_or_create_project_by_name(&mut self, name: &str) -> Result<Project> {
        if let Some(project) = self.resolve_project(name)? {
            return Ok(project);
        }
        self.create_project(NewProject { name: name.to_string(), ..Default::default() })
    }

    pub fn find_or_create_label_by_name(&mut self, name: &str) -> Result<Label> {
        if let Some(label) = self.find_label_by_name(name)? {
            return Ok(label);
        }
        self.create_label(name, "#3584e4")
    }
}

fn row_to_project(row: &Row<'_>) -> rusqlite::Result<Result<Project>> {
    let due_date: Option<String> = row.get(11)?;
    let created_at: Option<String> = row.get(12)?;
    let updated_at: Option<String> = row.get(13)?;
    let result = (|| -> Result<Project> {
        Ok(Project {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?,
            is_inbox: row.get::<_, i64>(3)? != 0,
            is_favorite: row.get::<_, i64>(4)? != 0,
            is_archived: row.get::<_, i64>(5)? != 0,
            view_style: ProjectViewStyle::parse(&row.get::<_, String>(6)?),
            sort_order: row.get(7)?,
            parent_id: row.get(8)?,
            collapsed: row.get::<_, i64>(9)? != 0,
            description: row.get(10)?,
            due_date: opt_db_to_dt(due_date)?,
            created_at: opt_db_to_dt(created_at)?,
            updated_at: opt_db_to_dt(updated_at)?,
            emoji: row.get(14)?,
            show_completed: row.get::<_, i64>(15)? != 0,
            sorted_by: ProjectSort::parse(&row.get::<_, String>(16)?),
        })
    })();
    Ok(result)
}

fn row_to_section(row: &Row<'_>) -> rusqlite::Result<Result<Section>> {
    let created_at: Option<String> = row.get(8)?;
    let updated_at: Option<String> = row.get(9)?;
    let result = (|| -> Result<Section> {
        Ok(Section {
            id: row.get(0)?,
            project_id: row.get(1)?,
            name: row.get(2)?,
            color: row.get(3)?,
            section_order: row.get(4)?,
            collapsed: row.get::<_, i64>(5)? != 0,
            archived: row.get::<_, i64>(6)? != 0,
            description: row.get(7)?,
            created_at: opt_db_to_dt(created_at)?,
            updated_at: opt_db_to_dt(updated_at)?,
        })
    })();
    Ok(result)
}

fn row_to_label(row: &Row<'_>) -> rusqlite::Result<Label> {
    Ok(Label {
        id: row.get(0)?,
        name: row.get(1)?,
        color: row.get(2)?,
        item_order: row.get(3)?,
        is_favorite: row.get::<_, i64>(4)? != 0,
    })
}

fn row_to_task(row: &Row<'_>) -> rusqlite::Result<Result<Task>> {
    let due_date: Option<String> = row.get(7)?;
    let deadline: Option<String> = row.get(8)?;
    let completed_at: Option<String> = row.get(10)?;
    let created_at: Option<String> = row.get(11)?;
    let updated_at: Option<String> = row.get(12)?;
    let recurrence: Option<String> = row.get(16)?;
    let result = (|| -> Result<Task> {
        let recurrence = recurrence
            .as_deref()
            .map(serde_json::from_str::<Recurrence>)
            .transpose()
            .map_err(|err| Error::InvalidValue(format!("invalid recurrence JSON: {err}")))?;
        Ok(Task {
            id: row.get(0)?,
            content: row.get(1)?,
            description: row.get(2)?,
            project_id: row.get(3)?,
            section_id: row.get(4)?,
            parent_id: row.get(5)?,
            priority: Priority::from_i64(row.get::<_, i64>(6)?),
            due_date: opt_db_to_dt(due_date)?,
            deadline: opt_db_to_dt(deadline)?,
            completed: row.get::<_, i64>(9)? != 0,
            completed_at: opt_db_to_dt(completed_at)?,
            created_at: opt_db_to_dt(created_at)?,
            updated_at: opt_db_to_dt(updated_at)?,
            child_order: row.get(13)?,
            pinned: row.get::<_, i64>(14)? != 0,
            collapsed: row.get::<_, i64>(15)? != 0,
            labels: Vec::new(),
            recurrence,
            trashed: row.get::<_, i64>(17)? != 0,
        })
    })();
    Ok(result)
}

fn row_to_reminder(row: &Row<'_>) -> rusqlite::Result<Result<Reminder>> {
    let remind_at: Option<String> = row.get(2)?;
    let fired_at: Option<String> = row.get(4)?;
    let result = (|| -> Result<Reminder> {
        Ok(Reminder {
            id: row.get(0)?,
            task_id: row.get(1)?,
            remind_at: opt_db_to_dt(remind_at)?,
            offset_minutes: row.get(3)?,
            fired_at: opt_db_to_dt(fired_at)?,
        })
    })();
    Ok(result)
}

// Keep Connection import used in helper signatures for future extensions.
#[allow(dead_code)]
fn _connection_type_hint(_: &Connection) {}
