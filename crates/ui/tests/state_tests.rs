use chrono::{Duration, Utc};
use cosmic_planify_core::i18n::Translator;
use cosmic_planify_core::{NewTask, Priority, RecurrenceFrequency, Store};
use cosmic_planify_ui::state::{AppState, TaskEditor, View, next_priority, next_recurrence};

fn app() -> AppState {
    let store = Store::open_in_memory().unwrap();
    AppState::new(store, Translator::empty()).unwrap()
}

#[test]
fn add_tasks_in_inbox_and_navigate_views() {
    let mut app = app();
    assert_eq!(app.view, View::Inbox);
    assert!(app.add_task("  ").unwrap().is_none());
    let task = app.add_task("Buy milk").unwrap().unwrap();
    assert_eq!(task.content, "Buy milk");
    assert_eq!(app.tasks.len(), 1);
    assert_eq!(app.counts.inbox, 1);

    app.add_task("Due today").unwrap();
    // Move a task to Today by adding while viewing Today.
    app.set_view(View::Today).unwrap();
    let today_task = app.add_task("Today task").unwrap().unwrap();
    assert!(today_task.due_date.is_some());
    assert!(app.tasks.iter().any(|t| t.content == "Today task"));

    app.set_view(View::Upcoming).unwrap();
    assert!(app.tasks.iter().any(|t| t.content == "Today task"));

    app.set_view(View::Inbox).unwrap();
    assert!(app.tasks.iter().any(|t| t.content == "Today task"));

    app.toggle_task(&task.id).unwrap();
    assert_eq!(app.tasks.len(), 2);
    app.set_view(View::Completed).unwrap();
    assert_eq!(app.tasks.len(), 1);
    assert_eq!(app.tasks[0].content, "Buy milk");
}

#[test]
fn search_pin_and_delete() {
    let mut app = app();
    let a = app.add_task("Alpha task").unwrap().unwrap();
    app.add_task("Beta task").unwrap();
    app.set_search("alpha".into()).unwrap();
    assert_eq!(app.tasks.len(), 1);
    assert_eq!(app.tasks[0].id, a.id);
    app.set_search(String::new()).unwrap();
    assert_eq!(app.tasks.len(), 2);

    app.toggle_pin(&a.id).unwrap();
    let pinned = app.task_by_id(&a.id).unwrap().unwrap();
    assert!(pinned.pinned);

    app.delete_task(&a.id).unwrap();
    assert_eq!(app.tasks.len(), 1);
}

#[test]
fn editor_creates_and_edits_tasks_with_project_section_labels_and_recurrence() {
    let mut app = app();
    app.open_new_editor();
    assert!(app.editor.is_some());
    let mut editor = app.editor.clone().unwrap();
    editor.content = "Draft report".into();
    editor.description = "notes".into();
    editor.priority = Priority::High;
    editor.due_input = "2026-09-01T10:00:00Z".into();
    editor.project_name = "Work".into();
    editor.section_name = "Q3".into();
    editor.labels_input = "Urgent, Docs".into();
    editor.pinned = true;
    editor.recurrence = Some(RecurrenceFrequency::Weekly);
    editor.recurrence_interval = 2;
    app.editor = Some(editor);

    let task = app.save_editor().unwrap().unwrap();
    assert_eq!(task.content, "Draft report");
    assert_eq!(task.priority, Priority::High);
    assert!(task.pinned);
    assert_eq!(task.labels.len(), 2);
    assert_eq!(task.recurrence.as_ref().unwrap().interval, 2);
    assert!(app.projects.iter().any(|p| p.name == "Work"));
    assert!(app.labels.iter().any(|l| l.name == "Docs"));
    let work = app.projects.iter().find(|p| p.name == "Work").unwrap().clone();
    app.set_view(View::Project(work.id.clone())).unwrap();
    assert_eq!(app.tasks.len(), 1);

    app.open_editor(&task.id).unwrap();
    let mut editor = app.editor.clone().unwrap();
    assert_eq!(editor.content, "Draft report");
    assert_eq!(editor.project_name, "Work");
    editor.content = "Final report".into();
    editor.due_input.clear();
    editor.priority = Priority::Low;
    app.editor = Some(editor);
    let edited = app.save_editor().unwrap().unwrap();
    assert_eq!(edited.content, "Final report");
    assert!(edited.due_date.is_none());
    assert_eq!(edited.priority, Priority::Low);

    app.open_new_editor();
    app.editor.as_mut().unwrap().content = "x".into();
    app.editor.as_mut().unwrap().due_input = "not a date".into();
    assert!(app.save_editor().is_err());
}

#[test]
fn project_and_label_management_and_filters() {
    let mut app = app();
    app.new_project_name = "Home".into();
    app.new_project_board = true;
    let project = app.create_project().unwrap().unwrap();
    assert!(project.view_style == cosmic_planify_core::ProjectViewStyle::Board);
    app.set_view(View::Project(project.id.clone())).unwrap();
    assert!(app.current_project_is_board());
    app.store.create_section(&project.id, "Todo").unwrap();
    app.refresh().unwrap();
    assert_eq!(app.sections.len(), 1);
    app.add_task("Clean kitchen").unwrap();
    assert_eq!(app.tasks.len(), 1);

    app.new_label_name = "Chore".into();
    app.new_label_color = "#ff0000".into();
    let label = app.create_label().unwrap().unwrap();
    let task_id = app.tasks[0].id.clone();
    let mut edited = app.store.get_task(&task_id).unwrap().unwrap();
    edited.labels.push(label.id.clone());
    app.store.save_task(&edited).unwrap();
    app.refresh().unwrap();

    app.set_view(View::Label(label.id.clone())).unwrap();
    assert_eq!(app.tasks.len(), 1);

    app.set_view(View::Project(project.id.clone())).unwrap();
    app.delete_project(&project.id).unwrap();
    assert_eq!(app.view, View::Inbox);
    assert!(app.store.get_task(&task_id).unwrap().is_none());

    app.delete_label(&label.id).unwrap();
    assert!(app.labels.is_empty());
}

#[test]
fn recurring_task_and_reminders() {
    let mut app = app();
    let due =
        chrono::DateTime::parse_from_rfc3339("2027-01-01T10:00:00Z").unwrap().with_timezone(&Utc);
    let task = app
        .store
        .create_task(NewTask {
            content: "Recurring".into(),
            due_date: Some(due),
            recurrence: Some(cosmic_planify_core::Recurrence {
                frequency: RecurrenceFrequency::Daily,
                interval: 1,
                weekdays: vec![],
                end_date: None,
            }),
            ..Default::default()
        })
        .unwrap();
    app.refresh().unwrap();
    let next = app.toggle_task(&task.id).unwrap().unwrap();
    assert_eq!(next.due_date, Some(due + Duration::days(1)));
    assert_eq!(app.tasks.len(), 1);

    let reminder =
        app.store.add_reminder(&next.id, Some(Utc::now() - Duration::minutes(1)), None).unwrap();
    let due_now = app.due_reminders(Utc::now()).unwrap();
    assert_eq!(due_now.len(), 1);
    assert_eq!(due_now[0].0.id, reminder.id);
    app.fire_reminder(&reminder.id, Utc::now()).unwrap();
    assert!(app.due_reminders(Utc::now()).unwrap().is_empty());
}

#[test]
fn translation_and_helpers() {
    let po_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../po");
    let translator = Translator::from_po_dir(po_dir, "es").unwrap();
    let app = AppState::new(Store::open_in_memory().unwrap(), translator).unwrap();
    assert_eq!(app.tr("Inbox"), "Bandeja de entrada");
    assert_eq!(app.tr("Today"), "Hoy");

    assert_eq!(next_priority(Priority::None), Priority::Low);
    assert_eq!(next_priority(Priority::Urgent), Priority::None);
    assert_eq!(next_recurrence(None), Some(RecurrenceFrequency::Daily));
    assert_eq!(next_recurrence(Some(RecurrenceFrequency::Yearly)), None);
    let _ = TaskEditor::new("Inbox".into());
}
