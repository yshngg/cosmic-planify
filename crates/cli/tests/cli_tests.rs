use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn cli(db: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cosmic-planify-cli"))
        .arg("--db")
        .arg(db)
        .args(args)
        .output()
        .expect("run cli")
}

fn run_ok(db: &std::path::Path, args: &[&str]) -> String {
    let out = cli(db, args);
    assert!(
        out.status.success(),
        "command {:?} failed: stdout={} stderr={}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn cli_task_lifecycle_and_views() {
    let tmp = TempDir::new().unwrap();
    let db = tmp.path().join("test.db");

    let added = run_ok(
        &db,
        &[
            "task",
            "add",
            "Buy milk",
            "--due",
            "2026-06-01T10:00:00Z",
            "--priority",
            "high",
            "--label",
            "Errands",
            "--note",
            "two liters",
            "--pinned",
            "--json",
        ],
    );
    let task: serde_json::Value = serde_json::from_str(&added).unwrap();
    let id = task["id"].as_str().unwrap().to_string();
    assert_eq!(task["content"], "Buy milk");
    assert_eq!(task["priority"], "high");

    let listed = run_ok(&db, &["task", "list", "--json"]);
    let tasks: Vec<serde_json::Value> = serde_json::from_str(&listed).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0]["id"], id);
    assert_eq!(tasks[0]["description"], "two liters");

    let human = run_ok(&db, &["task", "list"]);
    assert!(human.contains("Buy milk"));
    assert!(human.contains("high"));

    let search = run_ok(&db, &["task", "list", "--search", "milk", "--json"]);
    let found: Vec<serde_json::Value> = serde_json::from_str(&search).unwrap();
    assert_eq!(found.len(), 1);

    let short_id = &id[..8];
    run_ok(&db, &["task", "done", short_id]);
    let completed = run_ok(&db, &["task", "list", "--view", "completed", "--json"]);
    let completed: Vec<serde_json::Value> = serde_json::from_str(&completed).unwrap();
    assert_eq!(completed.len(), 1);

    run_ok(&db, &["task", "done", short_id, "--undo"]);
    let active = run_ok(&db, &["task", "list", "--json"]);
    let active: Vec<serde_json::Value> = serde_json::from_str(&active).unwrap();
    assert_eq!(active.len(), 1);

    run_ok(&db, &["task", "edit", short_id, "--content", "Buy oat milk", "--priority", "urgent"]);
    let shown = run_ok(&db, &["task", "show", short_id, "--json"]);
    let shown: serde_json::Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(shown["content"], "Buy oat milk");
    assert_eq!(shown["priority"], "urgent");

    run_ok(&db, &["task", "delete", short_id]);
    let empty = run_ok(&db, &["task", "list", "--json"]);
    let empty: Vec<serde_json::Value> = serde_json::from_str(&empty).unwrap();
    assert!(empty.is_empty());
}

#[test]
fn cli_projects_sections_labels_and_reminders() {
    let tmp = TempDir::new().unwrap();
    let db = tmp.path().join("test.db");

    let project_json = run_ok(
        &db,
        &[
            "project",
            "add",
            "Work",
            "--color",
            "#ff0000",
            "--view-style",
            "board",
            "--favorite",
            "--json",
        ],
    );
    let project: serde_json::Value = serde_json::from_str(&project_json).unwrap();
    assert_eq!(project["name"], "Work");
    assert_eq!(project["view_style"], "board");

    let projects = run_ok(&db, &["project", "list", "--json"]);
    let projects: Vec<serde_json::Value> = serde_json::from_str(&projects).unwrap();
    assert_eq!(projects.len(), 2);

    run_ok(&db, &["section", "add", "Work", "Backlog"]);
    let sections = run_ok(&db, &["section", "list", "Work", "--json"]);
    let sections: Vec<serde_json::Value> = serde_json::from_str(&sections).unwrap();
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0]["name"], "Backlog");

    run_ok(&db, &["label", "add", "Home", "--color", "#00ff00"]);
    let labels = run_ok(&db, &["label", "list", "--json"]);
    let labels: Vec<serde_json::Value> = serde_json::from_str(&labels).unwrap();
    assert!(labels.iter().any(|l| l["name"] == "Home"));

    let task_json = run_ok(
        &db,
        &[
            "task",
            "add",
            "Write docs",
            "--project",
            "Work",
            "--due",
            "2026-07-01T12:00:00Z",
            "--json",
        ],
    );
    let task: serde_json::Value = serde_json::from_str(&task_json).unwrap();
    let task_id = task["id"].as_str().unwrap();

    let reminder_json =
        run_ok(&db, &["reminder", "add", task_id, "--offset-minutes", "-15", "--json"]);
    let reminder: serde_json::Value = serde_json::from_str(&reminder_json).unwrap();
    let reminder_id = reminder["id"].as_str().unwrap();
    assert_eq!(reminder["offset_minutes"], -15);

    let due = run_ok(&db, &["reminder", "due", "--now", "2026-07-01T11:50:00Z", "--json"]);
    let due: Vec<serde_json::Value> = serde_json::from_str(&due).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0]["task"]["id"], task_id);

    run_ok(&db, &["reminder", "delete", reminder_id]);
    let list = run_ok(&db, &["reminder", "list", task_id, "--json"]);
    let list: Vec<serde_json::Value> = serde_json::from_str(&list).unwrap();
    assert!(list.is_empty());

    let attachment_file = tmp.path().join("spec.txt");
    fs::write(&attachment_file, "hello").unwrap();
    let attachment_json =
        run_ok(&db, &["attachment", "add", task_id, attachment_file.to_str().unwrap(), "--json"]);
    let attachment: serde_json::Value = serde_json::from_str(&attachment_json).unwrap();
    assert_eq!(attachment["file_name"], "spec.txt");
    assert_eq!(attachment["file_type"], "text/plain");
    assert_eq!(attachment["file_size"], 5);
    let attachment_id = attachment["id"].as_str().unwrap();

    let attachments = run_ok(&db, &["attachment", "list", task_id, "--json"]);
    let attachments: Vec<serde_json::Value> = serde_json::from_str(&attachments).unwrap();
    assert_eq!(attachments.len(), 1);
    run_ok(&db, &["attachment", "delete", attachment_id]);
    let attachments = run_ok(&db, &["attachment", "list", task_id, "--json"]);
    let attachments: Vec<serde_json::Value> = serde_json::from_str(&attachments).unwrap();
    assert!(attachments.is_empty());

    let project_tasks = run_ok(&db, &["task", "list", "--project", "Work", "--json"]);
    let project_tasks: Vec<serde_json::Value> = serde_json::from_str(&project_tasks).unwrap();
    assert_eq!(project_tasks.len(), 1);

    let project_id = project["id"].as_str().unwrap();
    run_ok(&db, &["project", "delete", project_id]);
    let project_tasks = run_ok(&db, &["task", "list", "--json"]);
    let project_tasks: Vec<serde_json::Value> = serde_json::from_str(&project_tasks).unwrap();
    assert!(project_tasks.is_empty());
}

#[test]
fn cli_project_edit_updates_fields() {
    let tmp = TempDir::new().unwrap();
    let db = tmp.path().join("test.db");
    let added = run_ok(&db, &["project", "add", "Before", "--json"]);
    let project: serde_json::Value = serde_json::from_str(&added).unwrap();
    let id = project["id"].as_str().unwrap();
    let edited = run_ok(
        &db,
        &[
            "project",
            "edit",
            id,
            "--name",
            "After",
            "--color",
            "#112233",
            "--emoji",
            "🚀",
            "--description",
            "Updated description",
            "--board",
            "--favorite",
            "--archived",
            "--show-completed",
            "--sort-by",
            "priority",
            "--json",
        ],
    );
    let project: serde_json::Value = serde_json::from_str(&edited).unwrap();
    assert_eq!(project["name"], "After");
    assert_eq!(project["color"], "#112233");
    assert_eq!(project["emoji"], "🚀");
    assert_eq!(project["description"], "Updated description");
    assert_eq!(project["view_style"], "board");
    assert_eq!(project["is_favorite"], true);
    assert_eq!(project["is_archived"], true);
    assert_eq!(project["show_completed"], true);
    assert_eq!(project["sorted_by"], "priority");
}

#[test]
fn cli_import_export_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let db1 = tmp.path().join("one.db");
    run_ok(&db1, &["project", "add", "Import Project"]);
    run_ok(&db1, &["label", "add", "Tag"]);
    run_ok(
        &db1,
        &[
            "task",
            "add",
            "Export me",
            "--project",
            "Import Project",
            "--label",
            "Tag",
            "--due",
            "2026-08-01T09:00:00Z",
            "--priority",
            "medium",
        ],
    );

    for (ext, format) in [("json", "json"), ("csv", "csv"), ("ics", "ics")] {
        let export_path = tmp.path().join(format!("export.{ext}"));
        run_ok(&db1, &["export", export_path.to_str().unwrap(), "--format", format]);
        let contents = fs::read_to_string(&export_path).unwrap();
        assert!(!contents.is_empty());

        let target = tmp.path().join(format!("target-{ext}.db"));
        run_ok(&target, &["import", export_path.to_str().unwrap(), "--format", format]);
        let listed = run_ok(&target, &["task", "list", "--json"]);
        let tasks: Vec<serde_json::Value> = serde_json::from_str(&listed).unwrap();
        assert_eq!(tasks.len(), 1, "format {format}");
        assert_eq!(tasks[0]["content"], "Export me", "format {format}");
        assert_eq!(tasks[0]["priority"], "medium", "format {format}");
    }
}

#[test]
fn cli_quick_add_parses_metadata() {
    let tmp = TempDir::new().unwrap();
    let db = tmp.path().join("test.db");
    let out = run_ok(
        &db,
        &["task", "quick-add", "Write report #Work @Urgent !high 2030-01-02 14:30 daily", "--json"],
    );
    let task: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(task["content"], "Write report");
    assert_eq!(task["priority"], "high");
    assert_eq!(task["due_date"], "2030-01-02T14:30:00Z");
    assert_eq!(task["recurrence"]["frequency"], "daily");
    assert_eq!(task["labels"].as_array().unwrap().len(), 1);

    let projects = run_ok(&db, &["project", "list", "--json"]);
    let projects: Vec<serde_json::Value> = serde_json::from_str(&projects).unwrap();
    assert!(projects.iter().any(|p| p["name"] == "Work"));
    let work_id = projects.iter().find(|p| p["name"] == "Work").unwrap()["id"].as_str().unwrap();
    let listed = run_ok(&db, &["task", "list", "--project", work_id, "--json"]);
    let listed: Vec<serde_json::Value> = serde_json::from_str(&listed).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["content"], "Write report");
}

#[test]
fn cli_handles_errors_cleanly() {
    let tmp = TempDir::new().unwrap();
    let db = tmp.path().join("test.db");
    let out = cli(&db, &["task", "add", ""]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("error:"));

    let out = cli(&db, &["task", "show", "does-not-exist"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("error:"));
}
