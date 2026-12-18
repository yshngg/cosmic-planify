use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

use crate::error::{Error, Result};
use crate::models::INBOX_PROJECT_ID;

pub struct Database {
    pub(crate) conn: Connection,
}

impl Database {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let db = Self { conn };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        self.conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let version: i64 = self.conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version < 1 {
            self.conn.execute_batch(MIGRATION_1)?;
            self.conn.pragma_update(None, "user_version", 1)?;
            self.seed_inbox()?;
        }
        if version < 2 {
            // Reserved for future migrations; keeps the migration path exercised.
            self.conn.execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_tasks_parent ON tasks(parent_id);",
            )?;
            self.conn.pragma_update(None, "user_version", 2)?;
        }
        if version < 3 {
            self.conn.execute_batch(
                "ALTER TABLE projects ADD COLUMN emoji TEXT NOT NULL DEFAULT '';
                 ALTER TABLE projects ADD COLUMN show_completed INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE projects ADD COLUMN sorted_by TEXT NOT NULL DEFAULT 'manual';",
            )?;
            self.conn.pragma_update(None, "user_version", 3)?;
        }
        Ok(())
    }

    fn seed_inbox(&self) -> Result<()> {
        let now = dt_to_db(&Utc::now());
        self.conn.execute(
            "INSERT OR IGNORE INTO projects
             (id, name, color, is_inbox, is_favorite, is_archived, view_style, sort_order,
              collapsed, description, created_at, updated_at)
             VALUES (?1, 'Inbox', '#3584e4', 1, 1, 0, 'list', 0, 0, '', ?2, ?2)",
            params![INBOX_PROJECT_ID, now],
        )?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    pub fn inbox_project_id(&self) -> Result<String> {
        let id: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM projects WHERE is_inbox = 1 ORDER BY created_at LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        id.ok_or_else(|| Error::NotFound("inbox project".into()))
    }
}

pub(crate) fn dt_to_db(dt: &DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub(crate) fn db_to_dt(value: &str) -> Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| Error::Parse(format!("invalid datetime '{value}': {err}")))
}

pub(crate) fn opt_dt_to_db(dt: Option<&DateTime<Utc>>) -> Option<String> {
    dt.map(dt_to_db)
}

pub(crate) fn opt_db_to_dt(value: Option<String>) -> Result<Option<DateTime<Utc>>> {
    value.as_deref().map(db_to_dt).transpose()
}

const MIGRATION_1: &str = r#"
CREATE TABLE IF NOT EXISTS projects (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    color           TEXT NOT NULL DEFAULT '#3584e4',
    is_inbox        INTEGER NOT NULL DEFAULT 0,
    is_favorite     INTEGER NOT NULL DEFAULT 0,
    is_archived     INTEGER NOT NULL DEFAULT 0,
    view_style      TEXT NOT NULL DEFAULT 'list',
    sort_order      INTEGER NOT NULL DEFAULT 0,
    parent_id       TEXT REFERENCES projects(id) ON DELETE SET NULL,
    collapsed       INTEGER NOT NULL DEFAULT 0,
    description     TEXT NOT NULL DEFAULT '',
    due_date        TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sections (
    id              TEXT PRIMARY KEY,
    project_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name            TEXT NOT NULL,
    color           TEXT NOT NULL DEFAULT '',
    section_order   INTEGER NOT NULL DEFAULT 0,
    collapsed       INTEGER NOT NULL DEFAULT 0,
    archived        INTEGER NOT NULL DEFAULT 0,
    description     TEXT NOT NULL DEFAULT '',
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tasks (
    id              TEXT PRIMARY KEY,
    content         TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    project_id      TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    section_id      TEXT REFERENCES sections(id) ON DELETE SET NULL,
    parent_id       TEXT REFERENCES tasks(id) ON DELETE CASCADE,
    priority        INTEGER NOT NULL DEFAULT 0,
    due_date        TEXT,
    deadline        TEXT,
    completed       INTEGER NOT NULL DEFAULT 0,
    completed_at    TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    child_order     INTEGER NOT NULL DEFAULT 0,
    pinned          INTEGER NOT NULL DEFAULT 0,
    collapsed       INTEGER NOT NULL DEFAULT 0,
    recurrence      TEXT,
    trashed         INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS labels (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE,
    color           TEXT NOT NULL DEFAULT '#3584e4',
    item_order      INTEGER NOT NULL DEFAULT 0,
    is_favorite     INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS task_labels (
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    label_id        TEXT NOT NULL REFERENCES labels(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, label_id)
);

CREATE TABLE IF NOT EXISTS reminders (
    id              TEXT PRIMARY KEY,
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    remind_at       TEXT,
    offset_minutes  INTEGER,
    fired_at        TEXT
);

CREATE TABLE IF NOT EXISTS attachments (
    id              TEXT PRIMARY KEY,
    task_id         TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    file_name       TEXT NOT NULL,
    file_path       TEXT NOT NULL,
    file_type       TEXT NOT NULL DEFAULT '',
    file_size       INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS settings (
    key             TEXT PRIMARY KEY,
    value           TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_tasks_project ON tasks(project_id);
CREATE INDEX IF NOT EXISTS idx_tasks_section ON tasks(section_id);
CREATE INDEX IF NOT EXISTS idx_tasks_due ON tasks(due_date);
CREATE INDEX IF NOT EXISTS idx_tasks_completed ON tasks(completed);
CREATE INDEX IF NOT EXISTS idx_sections_project ON sections(project_id);
CREATE INDEX IF NOT EXISTS idx_reminders_task ON reminders(task_id);
CREATE INDEX IF NOT EXISTS idx_attachments_task ON attachments(task_id);
CREATE INDEX IF NOT EXISTS idx_task_labels_label ON task_labels(label_id);
"#;
