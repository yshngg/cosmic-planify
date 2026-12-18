use chrono::{Datelike, Duration, TimeZone, Utc, Weekday};
use cosmic_planify_core::i18n::Translator;
use cosmic_planify_core::{
    INBOX_PROJECT_ID, NewProject, NewTask, Priority, ProjectViewStyle, Recurrence,
    RecurrenceFrequency, Store, TaskFilter, TaskSort, TaskView,
};

fn dt(y: i32, m: u32, d: u32, h: u32, min: u32) -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap()
}

#[test]
fn inbox_exists_and_projects_crud() {
    let mut store = Store::open_in_memory().unwrap();
    let inbox = store.inbox_project().unwrap();
    assert_eq!(inbox.id, INBOX_PROJECT_ID);
    assert!(inbox.is_inbox);

    let mut work = store
        .create_project(NewProject {
            name: "Work".into(),
            color: "#3584e4".into(),
            ..Default::default()
        })
        .unwrap();
    work.view_style = ProjectViewStyle::Board;
    work.is_favorite = true;
    store.save_project(&work).unwrap();

    let projects = store.list_projects().unwrap();
    assert_eq!(projects.len(), 2);
    let saved = store.get_project(&work.id).unwrap().unwrap();
    assert_eq!(saved.name, "Work");
    assert_eq!(saved.view_style, ProjectViewStyle::Board);
    assert!(saved.is_favorite);

    let section = store.create_section(&work.id, "Backlog").unwrap();
    assert_eq!(store.list_sections(&work.id).unwrap().len(), 1);
    let task = store
        .create_task(NewTask {
            content: "Task in section".into(),
            project_id: Some(work.id.clone()),
            section_id: Some(section.id.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(task.section_id.as_deref(), Some(section.id.as_str()));

    store.delete_section(&section.id).unwrap();
    let task = store.get_task(&task.id).unwrap().unwrap();
    assert!(task.section_id.is_none());

    store.delete_project(&work.id).unwrap();
    assert!(store.get_task(&task.id).unwrap().is_none());
    assert!(store.get_project(&work.id).unwrap().is_none());
}

#[test]
fn task_crud_filters_and_sorting() {
    let mut store = Store::open_in_memory().unwrap();
    let inbox = store.inbox_project().unwrap();
    let today = Utc::now();
    let yesterday = today - Duration::days(1);
    let tomorrow = today + Duration::days(1);

    let mut a = store
        .create_task(NewTask {
            content: "Buy milk".into(),
            description: "2 liters".into(),
            priority: Priority::Low,
            due_date: Some(tomorrow),
            pinned: true,
            ..Default::default()
        })
        .unwrap();
    let b = store
        .create_task(NewTask {
            content: "Write report".into(),
            priority: Priority::Urgent,
            due_date: Some(yesterday),
            ..Default::default()
        })
        .unwrap();
    let c = store
        .create_task(NewTask { content: "Completed item".into(), ..Default::default() })
        .unwrap();
    store.set_completed(&c.id, true).unwrap();

    assert_eq!(a.project_id, inbox.id);
    assert!(a.pinned);
    assert_eq!(store.get_task(&a.id).unwrap().unwrap().description, "2 liters");

    let all =
        store.list_tasks(&TaskFilter { include_completed: true, ..Default::default() }).unwrap();
    assert_eq!(all.len(), 3);

    let active = store.list_tasks(&TaskFilter::default()).unwrap();
    assert_eq!(active.len(), 2);
    assert!(active.iter().all(|t| !t.completed));

    let by_priority = store
        .list_tasks(&TaskFilter { sort_by: TaskSort::Priority, ..Default::default() })
        .unwrap();
    assert_eq!(by_priority[0].id, b.id);

    let by_due =
        store.list_tasks(&TaskFilter { sort_by: TaskSort::DueDate, ..Default::default() }).unwrap();
    assert_eq!(by_due[0].id, b.id);

    let today_tasks =
        store.list_tasks(&TaskFilter { view: TaskView::Today, ..Default::default() }).unwrap();
    assert_eq!(today_tasks.len(), 1);
    assert_eq!(today_tasks[0].id, b.id);

    let scheduled =
        store.list_tasks(&TaskFilter { view: TaskView::Upcoming, ..Default::default() }).unwrap();
    assert_eq!(scheduled.len(), 2);

    let found = store
        .list_tasks(&TaskFilter { search: Some("milk".into()), ..Default::default() })
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, a.id);

    let completed =
        store.list_tasks(&TaskFilter { view: TaskView::Completed, ..Default::default() }).unwrap();
    assert_eq!(completed.len(), 1);
    assert_eq!(completed[0].id, c.id);

    a.content = "Buy oat milk".into();
    store.save_task(&a).unwrap();
    assert_eq!(store.get_task(&a.id).unwrap().unwrap().content, "Buy oat milk");

    store.set_completed(&a.id, true).unwrap();
    assert!(store.get_task(&a.id).unwrap().unwrap().completed);
    store.set_completed(&a.id, false).unwrap();
    assert!(!store.get_task(&a.id).unwrap().unwrap().completed);

    store.delete_task(&b.id).unwrap();
    assert!(store.get_task(&b.id).unwrap().is_none());
}

#[test]
fn labels_attachment_and_subtasks() {
    let mut store = Store::open_in_memory().unwrap();
    let mut label = store.create_label("Errands", "#e01b24").unwrap();
    assert_eq!(store.list_labels().unwrap().len(), 1);
    // Duplicate names are resolved to the existing label.
    let duplicate = store.create_label("Errands", "#ffffff").unwrap();
    assert_eq!(duplicate.id, label.id);
    label.color = "#00ff00".into();
    store.save_label(&label).unwrap();
    assert_eq!(store.list_labels().unwrap()[0].color, "#00ff00");

    let parent = store
        .create_task(NewTask {
            content: "Plan trip".into(),
            labels: vec![label.id.clone()],
            ..Default::default()
        })
        .unwrap();
    let child = store
        .create_task(NewTask {
            content: "Book hotel".into(),
            parent_id: Some(parent.id.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(child.parent_id.as_deref(), Some(parent.id.as_str()));
    assert_eq!(store.list_subtasks(&parent.id).unwrap().len(), 1);

    let parents = store.list_tasks(&TaskFilter::default()).unwrap();
    assert!(parents.iter().all(|t| t.parent_id.is_none()));

    let by_label = store
        .list_tasks(&TaskFilter { label_id: Some(label.id.clone()), ..Default::default() })
        .unwrap();
    assert_eq!(by_label.len(), 1);
    assert_eq!(by_label[0].id, parent.id);
    assert_eq!(by_label[0].labels, vec![label.id.clone()]);

    let attachment = store
        .add_attachment(&parent.id, "ticket.pdf", "/tmp/ticket.pdf", "application/pdf", 1234)
        .unwrap();
    assert_eq!(store.list_attachments(&parent.id).unwrap().len(), 1);
    store.delete_attachment(&attachment.id).unwrap();
    assert!(store.list_attachments(&parent.id).unwrap().is_empty());

    store.delete_label(&label.id).unwrap();
    assert!(store.list_labels().unwrap().is_empty());
    assert!(store.get_task(&parent.id).unwrap().unwrap().labels.is_empty());
}

#[test]
fn recurring_task_completion_creates_next_occurrence() {
    let mut store = Store::open_in_memory().unwrap();
    let due = dt(2026, 1, 5, 9, 0);
    let task = store
        .create_task(NewTask {
            content: "Daily standup".into(),
            due_date: Some(due),
            recurrence: Some(Recurrence {
                frequency: RecurrenceFrequency::Daily,
                interval: 1,
                weekdays: vec![],
                end_date: None,
            }),
            ..Default::default()
        })
        .unwrap();

    let next = store.set_completed(&task.id, true).unwrap().unwrap();
    assert_eq!(next.content, "Daily standup");
    assert!(!next.completed);
    assert_eq!(next.due_date, Some(due + Duration::days(1)));
    assert_ne!(next.id, task.id);
    assert!(store.get_task(&task.id).unwrap().unwrap().completed);

    // Weekly on Monday/Wednesday/Friday.
    let mut weekly = Recurrence {
        frequency: RecurrenceFrequency::Weekly,
        interval: 1,
        weekdays: vec![1, 3, 5],
        end_date: None,
    };
    let monday = dt(2026, 1, 5, 10, 0); // Monday
    assert_eq!(monday.weekday(), Weekday::Mon);
    assert_eq!(
        weekly.next_after(monday),
        Some(dt(2026, 1, 7, 10, 0)) // Wednesday
    );
    weekly.end_date = Some(dt(2026, 1, 6, 0, 0));
    assert_eq!(weekly.next_after(monday), None);

    let monthly = Recurrence {
        frequency: RecurrenceFrequency::Monthly,
        interval: 1,
        weekdays: vec![],
        end_date: None,
    };
    assert_eq!(monthly.next_after(dt(2026, 1, 31, 8, 0)), Some(dt(2026, 2, 28, 8, 0)));
}

#[test]
fn reminders_are_due_and_can_be_marked_fired() {
    let mut store = Store::open_in_memory().unwrap();
    let due = dt(2026, 2, 1, 12, 0);
    let task = store
        .create_task(NewTask {
            content: "Call dentist".into(),
            due_date: Some(due),
            ..Default::default()
        })
        .unwrap();
    let absolute = store.add_reminder(&task.id, Some(dt(2026, 2, 1, 11, 30)), None).unwrap();
    let relative = store.add_reminder(&task.id, None, Some(-15)).unwrap();
    assert_eq!(relative.effective_at(&task), Some(dt(2026, 2, 1, 11, 45)));

    let now = dt(2026, 2, 1, 11, 40);
    let mut due_reminders = store.due_reminders(now).unwrap();
    assert_eq!(due_reminders.len(), 1);
    assert_eq!(due_reminders[0].0.id, absolute.id);
    assert_eq!(due_reminders[0].1.id, task.id);

    store.mark_reminder_fired(&absolute.id, now).unwrap();
    due_reminders = store.due_reminders(now).unwrap();
    assert!(due_reminders.is_empty());

    store.delete_reminder(&relative.id).unwrap();
    assert!(store.list_reminders(&task.id).unwrap().is_empty());
}

#[test]
fn counts_and_settings() {
    let mut store = Store::open_in_memory().unwrap();
    let project =
        store.create_project(NewProject { name: "Home".into(), ..Default::default() }).unwrap();
    let now = Utc::now();
    store
        .create_task(NewTask {
            content: "Due today".into(),
            due_date: Some(now),
            ..Default::default()
        })
        .unwrap();
    store
        .create_task(NewTask {
            content: "Project task".into(),
            project_id: Some(project.id.clone()),
            ..Default::default()
        })
        .unwrap();
    let counts = store.task_counts(now).unwrap();
    assert_eq!(counts.inbox, 1);
    assert_eq!(counts.today, 1);
    assert_eq!(counts.scheduled, 1);
    assert_eq!(counts.completed, 0);
    assert_eq!(counts.by_project.get(&project.id), Some(&1));

    assert_eq!(store.get_setting("theme").unwrap(), None);
    store.set_setting("theme", "dark").unwrap();
    assert_eq!(store.get_setting("theme").unwrap().as_deref(), Some("dark"));
}

#[test]
fn json_backup_roundtrip_and_replace() {
    let mut store = Store::open_in_memory().unwrap();
    let project = store
        .create_project(NewProject { name: "Backup Project".into(), ..Default::default() })
        .unwrap();
    let section = store.create_section(&project.id, "Phase 1").unwrap();
    let label = store.create_label("Important", "#f6d32d").unwrap();
    let task = store
        .create_task(NewTask {
            content: "Backup task".into(),
            description: "Some **markdown**".into(),
            project_id: Some(project.id.clone()),
            section_id: Some(section.id.clone()),
            priority: Priority::High,
            due_date: Some(dt(2026, 3, 1, 10, 0)),
            pinned: true,
            labels: vec![label.id.clone()],
            recurrence: Some(Recurrence {
                frequency: RecurrenceFrequency::Monthly,
                interval: 2,
                weekdays: vec![],
                end_date: Some(dt(2026, 12, 31, 0, 0)),
            }),
            ..Default::default()
        })
        .unwrap();
    store.add_reminder(&task.id, Some(dt(2026, 3, 1, 9, 30)), None).unwrap();
    store.add_attachment(&task.id, "notes.txt", "/tmp/notes.txt", "text/plain", 42).unwrap();

    let backup = store.export_backup_json().unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&backup).unwrap();
    assert_eq!(parsed["version"], 1);

    let mut restored = Store::open_in_memory().unwrap();
    let report = restored.import_backup_json(&backup).unwrap();
    assert!(report.created >= 4);
    let tasks = restored.list_tasks(&TaskFilter::default()).unwrap();
    assert_eq!(tasks.len(), 1);
    let restored_task = &tasks[0];
    assert_eq!(restored_task.content, "Backup task");
    assert_eq!(restored_task.priority, Priority::High);
    assert_eq!(restored_task.labels.len(), 1);
    assert_eq!(restored_task.recurrence.as_ref().unwrap().interval, 2);
    assert_eq!(restored.list_reminders(&restored_task.id).unwrap().len(), 1);
    assert_eq!(restored.list_attachments(&restored_task.id).unwrap().len(), 1);
    assert_eq!(restored.list_sections(&project.id).unwrap().len(), 1);
}

#[test]
fn csv_roundtrip() {
    let mut store = Store::open_in_memory().unwrap();
    let project = store
        .create_project(NewProject { name: "CSV Project".into(), ..Default::default() })
        .unwrap();
    let label = store.create_label("Tag", "#9141ac").unwrap();
    store
        .create_task(NewTask {
            content: "First, with comma".into(),
            description: "Line 1\nLine 2".into(),
            project_id: Some(project.id.clone()),
            priority: Priority::Medium,
            due_date: Some(dt(2026, 4, 1, 8, 0)),
            labels: vec![label.id.clone()],
            ..Default::default()
        })
        .unwrap();
    let csv = store.export_csv().unwrap();
    assert!(csv.contains("First, with comma"));

    let mut restored = Store::open_in_memory().unwrap();
    let report = restored.import_csv(&csv).unwrap();
    assert_eq!(report.created, 1);
    let tasks = restored.list_tasks(&TaskFilter::default()).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].content, "First, with comma");
    assert_eq!(tasks[0].description, "Line 1\nLine 2");
    let projects = restored.list_projects().unwrap();
    assert!(projects.iter().any(|p| p.name == "CSV Project"));
    assert_eq!(restored.list_labels().unwrap().len(), 1);
}

#[test]
fn ics_roundtrip_and_external_import() {
    let mut store = Store::open_in_memory().unwrap();
    let project = store
        .create_project(NewProject { name: "ICS Project".into(), ..Default::default() })
        .unwrap();
    let label = store.create_label("ICS Label", "#26a269").unwrap();
    store
        .create_task(NewTask {
            content: "Prepare slides".into(),
            description: "Cover agenda".into(),
            project_id: Some(project.id.clone()),
            priority: Priority::High,
            due_date: Some(dt(2026, 5, 10, 14, 0)),
            labels: vec![label.id.clone()],
            ..Default::default()
        })
        .unwrap();
    let ics = store.export_ics().unwrap();
    assert!(ics.contains("BEGIN:VCALENDAR"));
    assert!(ics.contains("BEGIN:VTODO"));
    assert!(ics.contains("SUMMARY:Prepare slides"));

    let mut restored = Store::open_in_memory().unwrap();
    let report = restored.import_ics(&ics).unwrap();
    assert_eq!(report.created, 1);
    let tasks = restored.list_tasks(&TaskFilter::default()).unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].content, "Prepare slides");
    assert_eq!(tasks[0].priority, Priority::High);
    assert_eq!(tasks[0].due_date, Some(dt(2026, 5, 10, 14, 0)));
    assert_eq!(tasks[0].description, "Cover agenda");
    assert_eq!(tasks[0].labels.len(), 1);

    let external = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//EN\r\nBEGIN:VTODO\r\nUID:ext-1@example\r\nSUMMARY:External task\r\nDUE:20260601T090000Z\r\nPRIORITY:1\r\nSTATUS:NEEDS-ACTION\r\nCATEGORIES:Work,Home\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
    let report = restored.import_ics(external).unwrap();
    assert_eq!(report.created, 1);
    let external_task = restored
        .list_tasks(&TaskFilter { search: Some("External task".into()), ..Default::default() })
        .unwrap();
    assert_eq!(external_task.len(), 1);
    assert_eq!(external_task[0].priority, Priority::Urgent);
    assert_eq!(external_task[0].labels.len(), 2);
}

#[test]
fn manual_task_order_and_recurring_subtask_parent() {
    let mut store = Store::open_in_memory().unwrap();
    let a = store.create_task(NewTask { content: "A".into(), ..Default::default() }).unwrap();
    let b = store.create_task(NewTask { content: "B".into(), ..Default::default() }).unwrap();
    let c = store.create_task(NewTask { content: "C".into(), ..Default::default() }).unwrap();
    store.reorder_tasks(&[c.id.clone(), a.id.clone(), b.id.clone()]).unwrap();
    let tasks = store.list_tasks(&TaskFilter::default()).unwrap();
    assert_eq!(tasks.iter().map(|t| t.content.as_str()).collect::<Vec<_>>(), vec!["C", "A", "B"]);

    let due = dt(2026, 1, 5, 9, 0);
    let parent =
        store.create_task(NewTask { content: "Parent".into(), ..Default::default() }).unwrap();
    let subtask = store
        .create_task(NewTask {
            content: "Repeat subtask".into(),
            parent_id: Some(parent.id.clone()),
            due_date: Some(due),
            recurrence: Some(Recurrence {
                frequency: RecurrenceFrequency::Daily,
                interval: 1,
                weekdays: vec![],
                end_date: None,
            }),
            ..Default::default()
        })
        .unwrap();
    let next = store.set_completed(&subtask.id, true).unwrap().unwrap();
    assert_eq!(next.parent_id.as_deref(), Some(parent.id.as_str()));
    assert_eq!(store.list_subtasks(&parent.id).unwrap().len(), 2);
}

#[test]
fn backup_import_defaults_new_project_fields() {
    let mut store = Store::open_in_memory().unwrap();
    let project = store
        .create_project(NewProject { name: "Legacy Backup".into(), ..Default::default() })
        .unwrap();
    let backup = store.export_backup_json().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&backup).unwrap();
    if let Some(projects) = value["projects"].as_array_mut() {
        for project_value in projects {
            if let Some(object) = project_value.as_object_mut() {
                object.remove("emoji");
                object.remove("show_completed");
                object.remove("sorted_by");
            }
        }
    }
    let legacy_json = serde_json::to_string(&value).unwrap();
    let mut restored = Store::open_in_memory().unwrap();
    restored.import_backup_json(&legacy_json).unwrap();
    let restored_project = restored.get_project(&project.id).unwrap().unwrap();
    assert_eq!(restored_project.name, "Legacy Backup");
    assert_eq!(restored_project.emoji, "");
    assert!(!restored_project.show_completed);
    assert_eq!(restored_project.sorted_by, cosmic_planify_core::ProjectSort::Manual);
}

#[test]
fn po_translations_load() {
    let po_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../po");
    let translator = Translator::from_po_dir(po_dir, "es").unwrap();
    assert_eq!(translator.tr("Inbox"), "Bandeja de entrada");
    assert_eq!(translator.tr("Today"), "Hoy");
    assert_eq!(translator.tr("Missing string"), "Missing string");
}
