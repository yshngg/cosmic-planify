use std::fs;
use std::path::PathBuf;

use chrono::{Duration, Utc};
use cosmic_planify_core::i18n::Translator;
use cosmic_planify_core::{NewTask, Priority, ProjectSort, ProjectViewStyle, Store};
use cosmic_planify_ui::notifications::{Notifier, process_due_reminders};
use cosmic_planify_ui::state::{AppState, ScheduleGroup, TransferFormat, View};
use tempfile::TempDir;

fn new_app() -> AppState {
    let store = Store::open_in_memory().unwrap();
    AppState::new(store, Translator::empty()).unwrap()
}

#[test]
fn subtasks_and_attachments_in_editor() {
    let tmp = TempDir::new().unwrap();
    let mut app = new_app();
    let parent = app.add_task("Parent task").unwrap().unwrap();
    app.open_editor(&parent.id).unwrap();

    let child = app.add_subtask("Child task").unwrap().unwrap();
    assert_eq!(child.parent_id.as_deref(), Some(parent.id.as_str()));
    assert_eq!(child.project_id, parent.project_id);
    assert_eq!(app.subtasks.len(), 1);
    assert_eq!(app.subtasks[0].content, "Child task");

    let toggled = app.toggle_subtask(&child.id).unwrap();
    assert!(toggled.is_some());
    assert!(app.subtasks[0].completed);
    app.toggle_subtask(&child.id).unwrap();
    assert!(!app.subtasks[0].completed);

    let file_path = tmp.path().join("notes.md");
    fs::write(&file_path, "# Notes\nline two\n").unwrap();
    let attachment = app.add_attachment(file_path.to_str().unwrap()).unwrap().unwrap();
    assert_eq!(attachment.file_name, "notes.md");
    assert_eq!(attachment.file_type, "text/markdown");
    assert_eq!(attachment.file_size, 17);
    assert_eq!(app.attachments.len(), 1);

    // Missing files and empty subtasks are rejected cleanly.
    assert!(app.add_subtask("  ").unwrap().is_none());
    assert!(app.add_attachment("").unwrap().is_none());
    assert!(app.add_attachment("/definitely/missing/file.pdf").is_err());

    app.delete_attachment(&attachment.id).unwrap();
    assert!(app.attachments.is_empty());
    app.delete_subtask(&child.id).unwrap();
    assert!(app.subtasks.is_empty());

    app.close_editor();
    assert!(app.subtasks.is_empty());
    assert!(app.attachments.is_empty());
}

#[test]
fn multiselect_complete_delete_and_clear() {
    let mut app = new_app();
    let a = app.add_task("First").unwrap().unwrap();
    let b = app.add_task("Second").unwrap().unwrap();
    let c = app.add_task("Third").unwrap().unwrap();

    app.toggle_selected(&a.id);
    app.toggle_selected(&c.id);
    assert_eq!(app.selected_count(), 2);
    assert!(app.is_selected(&a.id));
    assert!(!app.is_selected(&b.id));
    app.toggle_selected(&c.id);
    assert_eq!(app.selected_count(), 1);

    let completed = app.complete_selected(true).unwrap();
    assert_eq!(completed, 1);
    assert_eq!(app.selected_count(), 0);
    assert_eq!(app.tasks.len(), 2);
    app.set_view(View::Completed).unwrap();
    assert_eq!(app.tasks.len(), 1);
    assert_eq!(app.tasks[0].id, a.id);

    app.set_view(View::Inbox).unwrap();
    app.toggle_selected(&b.id);
    app.toggle_selected(&c.id);
    let deleted = app.delete_selected().unwrap();
    assert_eq!(deleted, 2);
    assert!(app.tasks.is_empty());
    assert_eq!(app.selected_count(), 0);
}

#[test]
fn manual_reorder_move_and_drop_before() {
    let mut app = new_app();
    let a = app.add_task("A").unwrap().unwrap();
    let b = app.add_task("B").unwrap().unwrap();
    let c = app.add_task("C").unwrap().unwrap();
    let order = |app: &AppState| app.tasks.iter().map(|t| t.content.clone()).collect::<Vec<_>>();
    assert_eq!(order(&app), vec!["A", "B", "C"]);

    assert!(app.move_task(&c.id, -1).unwrap());
    assert_eq!(order(&app), vec!["A", "C", "B"]);
    // Moving past the boundary is a no-op.
    assert!(!app.move_task(&a.id, -1).unwrap());
    assert_eq!(order(&app), vec!["A", "C", "B"]);

    // Simulate dropping B before A.
    assert!(app.move_task_before(&b.id, &a.id).unwrap());
    assert_eq!(order(&app), vec!["B", "A", "C"]);
    // Dropping onto itself is a no-op.
    assert!(!app.move_task_before(&a.id, &a.id).unwrap());
    // Order survives reload.
    app.refresh().unwrap();
    assert_eq!(order(&app), vec!["B", "A", "C"]);
}

#[test]
fn markdown_multiline_editor_content_persists() {
    let mut app = new_app();
    app.open_new_editor();
    let editor = app.editor.as_mut().unwrap();
    editor.content = "Write docs".into();
    editor.description = "# Heading\n\n- one\n- two\n\n**bold** and `code`".into();
    editor.priority = Priority::High;
    let task = app.save_editor().unwrap().unwrap();
    assert_eq!(task.description, "# Heading\n\n- one\n- two\n\n**bold** and `code`");

    app.open_editor(&task.id).unwrap();
    assert_eq!(
        app.editor.as_ref().unwrap().description,
        "# Heading\n\n- one\n- two\n\n**bold** and `code`"
    );
    assert_eq!(app.editor.as_ref().unwrap().priority, Priority::High);
}

#[test]
fn import_export_form_roundtrip_all_formats() {
    let tmp = TempDir::new().unwrap();
    let mut app = new_app();
    app.add_task("Transfer task").unwrap();
    assert_eq!(TransferFormat::from_path("backup.JSON"), Some(TransferFormat::Json));
    assert_eq!(TransferFormat::from_path("data.csv"), Some(TransferFormat::Csv));
    assert_eq!(TransferFormat::from_path("calendar.ics"), Some(TransferFormat::Ics));
    assert_eq!(TransferFormat::from_path("unknown.txt"), None);

    for (format, name) in [
        (TransferFormat::Json, "backup.json"),
        (TransferFormat::Csv, "tasks.csv"),
        (TransferFormat::Ics, "tasks.ics"),
    ] {
        let path: PathBuf = tmp.path().join(name);
        app.transfer_path = path.to_string_lossy().to_string();
        app.transfer_format = format;
        app.export_from_form().unwrap();

        let mut target = new_app();
        target.transfer_path = path.to_string_lossy().to_string();
        target.transfer_format = format;
        let report = target.import_from_form().unwrap();
        assert!(report.created >= 1, "format {format:?}");
        let tasks = target.store.list_tasks(&Default::default()).unwrap();
        assert_eq!(tasks.len(), 1, "format {format:?}");
        assert_eq!(tasks[0].content, "Transfer task", "format {format:?}");
    }

    let mut empty = new_app();
    empty.transfer_path = "   ".into();
    assert!(empty.export_from_form().is_err());
    empty.transfer_path = tmp.path().join("missing.json").to_string_lossy().to_string();
    assert!(empty.import_from_form().is_err());
}

#[test]
fn due_reminders_are_notified_once() {
    let mut app = new_app();
    let now = Utc::now();
    let due_task = app
        .store
        .create_task(NewTask {
            content: "Call dentist".into(),
            due_date: Some(now + Duration::hours(1)),
            ..Default::default()
        })
        .unwrap();
    app.store.add_reminder(&due_task.id, Some(now - Duration::minutes(1)), None).unwrap();
    // Relative reminder also due.
    app.store.add_reminder(&due_task.id, None, Some(-120)).unwrap();
    let completed = app
        .store
        .create_task(NewTask { content: "Already done".into(), ..Default::default() })
        .unwrap();
    app.store.set_completed(&completed.id, true).unwrap();
    app.store.add_reminder(&completed.id, Some(now - Duration::minutes(5)), None).unwrap();
    app.refresh().unwrap();

    #[derive(Default)]
    struct FakeNotifier {
        messages: Vec<String>,
    }
    impl Notifier for FakeNotifier {
        fn notify(&mut self, content: &str) {
            self.messages.push(content.to_string());
        }
    }

    let mut notifier = FakeNotifier::default();
    let count = process_due_reminders(&mut app, now, &mut notifier).unwrap();
    assert_eq!(count, 2);
    assert_eq!(notifier.messages.len(), 2);
    assert!(notifier.messages.iter().all(|m| m == "Call dentist"));

    // Fired reminders are not delivered again, and completed tasks are skipped.
    let count = process_due_reminders(&mut app, now, &mut notifier).unwrap();
    assert_eq!(count, 0);
    assert_eq!(notifier.messages.len(), 2);
    assert!(app.store.due_reminders(now).unwrap().is_empty());
}

#[test]
fn quick_add_creates_task_with_parsed_metadata() {
    let mut app = new_app();
    let task = app
        .add_task_quick("Write report #Work @Urgent !high 2030-01-02 14:30 daily")
        .unwrap()
        .unwrap();
    assert_eq!(task.content, "Write report");
    assert_eq!(task.priority, Priority::High);
    assert_eq!(task.labels.len(), 1);
    assert_eq!(task.due_date.unwrap().format("%Y-%m-%d %H:%M").to_string(), "2030-01-02 14:30");
    assert_eq!(
        task.recurrence.as_ref().unwrap().frequency,
        cosmic_planify_core::RecurrenceFrequency::Daily
    );
    let project = app.store.get_project(&task.project_id).unwrap().unwrap();
    assert_eq!(project.name, "Work");
    let label = app.store.get_label(&task.labels[0]).unwrap().unwrap();
    assert_eq!(label.name, "Urgent");
    assert!(app.add_task_quick("   ").unwrap().is_none());
}

#[test]
fn scheduled_tasks_are_grouped_by_urgency() {
    use chrono::TimeZone;
    let mut app = new_app();
    let now = Utc.with_ymd_and_hms(2026, 12, 18, 10, 0, 0).unwrap();
    let make = |app: &mut AppState, content: &str, day: u32| {
        app.store
            .create_task(NewTask {
                content: content.into(),
                due_date: Some(Utc.with_ymd_and_hms(2026, 12, day, 9, 0, 0).unwrap()),
                ..Default::default()
            })
            .unwrap();
    };
    make(&mut app, "Overdue", 17);
    make(&mut app, "Today", 18);
    make(&mut app, "Tomorrow", 19);
    make(&mut app, "This week", 23);
    make(&mut app, "Later", 30);
    app.store.create_task(NewTask { content: "No date".into(), ..Default::default() }).unwrap();
    app.set_view(View::Upcoming).unwrap();
    let groups = app.scheduled_groups(now);
    let names: Vec<ScheduleGroup> = groups.iter().map(|(group, _)| *group).collect();
    assert_eq!(
        names,
        vec![
            ScheduleGroup::Overdue,
            ScheduleGroup::Today,
            ScheduleGroup::Tomorrow,
            ScheduleGroup::ThisWeek,
            ScheduleGroup::Later
        ]
    );
    assert_eq!(groups[0].1[0].content, "Overdue");
    assert_eq!(groups[1].1[0].content, "Today");
    assert_eq!(groups[2].1[0].content, "Tomorrow");
    assert_eq!(groups[3].1[0].content, "This week");
    assert_eq!(groups[4].1[0].content, "Later");
    assert!(app.tasks.iter().all(|t| t.content != "No date"));
}

#[test]
fn settings_persist_and_notifications_can_be_disabled() {
    let mut app = new_app();
    assert!(app.notifications_enabled());
    app.set_view(View::Settings).unwrap();
    assert!(app.tasks.is_empty());
    app.set_notifications_enabled(false).unwrap();
    assert!(!app.notifications_enabled());
    assert_eq!(app.store.get_setting("notifications-enabled").unwrap().as_deref(), Some("false"));

    let now = Utc::now();
    let task = app
        .store
        .create_task(NewTask { content: "Silent reminder".into(), ..Default::default() })
        .unwrap();
    let reminder =
        app.store.add_reminder(&task.id, Some(now - Duration::minutes(1)), None).unwrap();
    #[derive(Default)]
    struct FakeNotifier {
        messages: Vec<String>,
    }
    impl Notifier for FakeNotifier {
        fn notify(&mut self, content: &str) {
            self.messages.push(content.to_string());
        }
    }
    let mut notifier = FakeNotifier::default();
    let count = process_due_reminders(&mut app, now, &mut notifier).unwrap();
    assert_eq!(count, 0);
    assert!(notifier.messages.is_empty());
    assert!(app.store.due_reminders(now).unwrap().is_empty());
    assert!(app.store.get_reminder(&reminder.id).unwrap().unwrap().fired_at.is_some());
}

#[test]
fn project_editor_supports_fields_subprojects_and_sorting() {
    let mut app = new_app();
    app.open_new_project_editor().unwrap();
    app.new_project_name = "Work".into();
    app.new_project_color = "#123456".into();
    app.new_project_emoji = "💼".into();
    app.new_project_description = "Work projects".into();
    app.new_project_favorite = true;
    app.new_project_board = true;
    app.new_project_show_completed = true;
    app.new_project_sorted_by = ProjectSort::Priority;
    let project = app.save_project_editor().unwrap().unwrap();
    assert_eq!(project.name, "Work");
    assert_eq!(project.color, "#123456");
    assert_eq!(project.emoji, "💼");
    assert_eq!(project.description, "Work projects");
    assert!(project.is_favorite);
    assert_eq!(project.view_style, ProjectViewStyle::Board);
    assert!(project.show_completed);
    assert_eq!(project.sorted_by, ProjectSort::Priority);

    // Child project gets a parent link resolved by name.
    app.open_new_project_editor().unwrap();
    app.new_project_name = "Subproject".into();
    app.new_project_parent = "Work".into();
    let child = app.save_project_editor().unwrap().unwrap();
    assert_eq!(child.parent_id.as_deref(), Some(project.id.as_str()));

    // Show completed + project sort order are applied to the task list.
    let low = app
        .store
        .create_task(NewTask {
            content: "Low priority".into(),
            project_id: Some(project.id.clone()),
            priority: Priority::Low,
            ..Default::default()
        })
        .unwrap();
    app.store.set_completed(&low.id, true).unwrap();
    app.store
        .create_task(NewTask {
            content: "High priority".into(),
            project_id: Some(project.id.clone()),
            priority: Priority::High,
            ..Default::default()
        })
        .unwrap();
    app.set_view(View::Project(project.id.clone())).unwrap();
    assert_eq!(app.tasks.len(), 2);
    assert_eq!(app.tasks[0].content, "High priority");
    assert!(app.tasks.iter().any(|t| t.completed));

    // Editing existing project persists archive/favorite/show-completed changes.
    app.open_project_editor(&project.id).unwrap();
    assert_eq!(app.new_project_emoji, "💼");
    app.new_project_name = "Work Updated".into();
    app.new_project_show_completed = false;
    app.new_project_archived = true;
    let updated = app.save_project_editor().unwrap().unwrap();
    assert_eq!(updated.name, "Work Updated");
    assert!(!updated.show_completed);
    assert!(updated.is_archived);
    assert_eq!(app.tasks.len(), 1);

    app.toggle_project_favorite(&project.id).unwrap();
    assert!(!app.store.get_project(&project.id).unwrap().unwrap().is_favorite);
}

#[test]
fn section_management_reorders_renames_archives_and_deletes() {
    let mut app = new_app();
    app.open_new_project_editor().unwrap();
    app.new_project_name = "Project".into();
    let project = app.save_project_editor().unwrap().unwrap();
    app.set_view(View::Project(project.id.clone())).unwrap();

    assert!(app.add_section("  ").unwrap().is_none());
    let first = app.add_section("Backlog").unwrap().unwrap();
    let second = app.add_section("Done").unwrap().unwrap();
    assert_eq!(app.sections.len(), 2);

    assert!(app.move_section(&second.id, -1).unwrap());
    assert_eq!(
        app.sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        vec!["Done", "Backlog"]
    );
    assert!(!app.move_section(&first.id, 1).unwrap());

    app.rename_section(&first.id, "To Do").unwrap();
    assert_eq!(app.sections[1].name, "To Do");
    app.toggle_section_collapsed(&first.id).unwrap();
    assert!(app.store.get_section(&first.id).unwrap().unwrap().collapsed);
    app.toggle_section_archived(&first.id).unwrap();
    assert!(app.store.get_section(&first.id).unwrap().unwrap().archived);

    app.delete_section(&first.id).unwrap();
    assert_eq!(app.sections.len(), 1);
    assert_eq!(app.sections[0].id, second.id);
}

#[test]
fn label_management_supports_favorites_order_and_editing() {
    let mut app = new_app();
    app.new_label_name = "Home".into();
    app.new_label_color = "#00aa55".into();
    app.new_label_favorite = true;
    let home = app.create_label().unwrap().unwrap();
    assert!(home.is_favorite);
    assert_eq!(home.color, "#00aa55");

    app.new_label_name = "Work".into();
    app.new_label_favorite = false;
    let work = app.create_label().unwrap().unwrap();
    assert!(!work.is_favorite);
    let order_before: Vec<String> =
        app.store.list_labels().unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(order_before, vec!["Home", "Work"]);

    assert!(app.move_label(&work.id, -1).unwrap());
    let order_after: Vec<String> =
        app.store.list_labels().unwrap().into_iter().map(|l| l.name).collect();
    assert_eq!(order_after, vec!["Work", "Home"]);

    app.toggle_label_favorite(&work.id).unwrap();
    assert!(app.store.get_label(&work.id).unwrap().unwrap().is_favorite);
    app.update_label(&home.id, "House", "#ff0000", false).unwrap();
    let updated = app.store.get_label(&home.id).unwrap().unwrap();
    assert_eq!(updated.name, "House");
    assert_eq!(updated.color, "#ff0000");
    assert!(!updated.is_favorite);

    // Duplicate name/update and empty names are rejected.
    assert!(app.update_label(&home.id, "  ", "#000000", false).is_err());
    assert!(app.update_label(&home.id, "Work", "#000000", false).is_err());

    // Label editor dialog flow for editing an existing label.
    app.open_label_editor(&work.id).unwrap();
    assert_eq!(app.new_label_name, "Work");
    app.new_label_name = "Office".into();
    app.new_label_color = "#336699".into();
    app.new_label_favorite = false;
    let edited = app.save_label_editor().unwrap().unwrap();
    assert_eq!(edited.name, "Office");
    assert_eq!(edited.color, "#336699");
    assert!(!edited.is_favorite);
}

#[test]
fn label_editor_creates_new_label() {
    let mut app = new_app();
    app.open_new_label_editor().unwrap();
    app.new_label_name = "Errands".into();
    app.new_label_color = "#ffaa00".into();
    app.new_label_favorite = true;
    let label = app.save_label_editor().unwrap().unwrap();
    assert_eq!(label.name, "Errands");
    assert!(label.is_favorite);
    assert!(app.labels.iter().any(|l| l.id == label.id));
    assert!(!app.show_label_form);
}

#[test]
fn reminder_editor_adds_lists_and_deletes_reminders() {
    let mut app = new_app();
    let task = app.add_task("Call dentist").unwrap().unwrap();
    app.open_editor(&task.id).unwrap();
    assert!(app.reminders.is_empty());

    app.reminder_at_input = "2030-01-01T09:00:00Z".into();
    let absolute = app.add_reminder_from_inputs().unwrap().unwrap();
    assert_eq!(absolute.remind_at.unwrap().to_rfc3339(), "2030-01-01T09:00:00+00:00");
    assert_eq!(app.reminders.len(), 1);
    assert!(app.reminder_at_input.is_empty());

    app.reminder_offset_input = "-15".into();
    let relative = app.add_reminder_from_inputs().unwrap().unwrap();
    assert_eq!(relative.offset_minutes, Some(-15));
    assert_eq!(app.reminders.len(), 2);
    assert!(app.reminder_offset_input.is_empty());

    assert!(app.add_reminder_from_inputs().unwrap().is_none());
    app.reminder_at_input = "not-a-date".into();
    assert!(app.add_reminder_from_inputs().is_err());
    app.reminder_at_input.clear();

    app.delete_reminder(&absolute.id).unwrap();
    assert_eq!(app.reminders.len(), 1);
    assert_eq!(app.reminders[0].id, relative.id);

    app.close_editor();
    assert!(app.reminders.is_empty());
}

#[test]
fn recurrence_editor_supports_weekdays_and_end_date() {
    let mut app = new_app();
    app.open_new_editor();
    let editor = app.editor.as_mut().unwrap();
    editor.content = "Standup".into();
    editor.recurrence = Some(cosmic_planify_core::RecurrenceFrequency::Weekly);
    editor.recurrence_interval = 2;
    editor.recurrence_weekdays_input = "mo, we, fr".into();
    editor.recurrence_until_input = "2030-12-31".into();
    let task = app.save_editor().unwrap().unwrap();
    let recurrence = task.recurrence.as_ref().unwrap();
    assert_eq!(recurrence.frequency, cosmic_planify_core::RecurrenceFrequency::Weekly);
    assert_eq!(recurrence.interval, 2);
    assert_eq!(recurrence.weekdays, vec![1, 3, 5]);
    assert_eq!(recurrence.end_date.unwrap().to_rfc3339(), "2030-12-31T09:00:00+00:00");

    app.open_editor(&task.id).unwrap();
    let editor = app.editor.as_ref().unwrap();
    assert_eq!(editor.recurrence_weekdays_input, "1,3,5");
    assert!(editor.recurrence_until_input.starts_with("2030-12-31T09:00:00"));
}

#[test]
fn calendar_date_filter_and_subtask_expansion() {
    use chrono::TimeZone;
    let mut app = new_app();
    let parent = app.add_task("Parent").unwrap().unwrap();
    app.open_editor(&parent.id).unwrap();
    app.add_subtask("Child").unwrap();
    app.close_editor();
    app.toggle_expanded(&parent.id);
    assert!(app.is_expanded(&parent.id));
    app.toggle_expanded(&parent.id);
    assert!(!app.is_expanded(&parent.id));

    let first = Utc.with_ymd_and_hms(2026, 12, 18, 9, 0, 0).unwrap();
    let second = Utc.with_ymd_and_hms(2026, 12, 19, 9, 0, 0).unwrap();
    app.store
        .create_task(NewTask {
            content: "Day one".into(),
            due_date: Some(first),
            ..Default::default()
        })
        .unwrap();
    app.store
        .create_task(NewTask {
            content: "Day two".into(),
            due_date: Some(second),
            ..Default::default()
        })
        .unwrap();
    app.set_view(View::Upcoming).unwrap();
    assert_eq!(app.tasks.len(), 2);
    app.set_scheduled_date(Some(first.date_naive())).unwrap();
    assert_eq!(app.tasks.len(), 1);
    assert_eq!(app.tasks[0].content, "Day one");
    app.set_scheduled_date(None).unwrap();
    assert_eq!(app.tasks.len(), 2);
}

#[test]
fn project_manager_reorders_archives_and_favorites() {
    let mut app = new_app();
    for name in ["A", "B", "C"] {
        app.open_new_project_editor().unwrap();
        app.new_project_name = name.into();
        app.save_project_editor().unwrap();
    }
    let names = |app: &AppState| {
        app.projects.iter().filter(|p| !p.is_inbox).map(|p| p.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&app), vec!["A", "B", "C"]);
    let c_id = app.projects.iter().find(|p| p.name == "C").unwrap().id.clone();
    let b_id = app.projects.iter().find(|p| p.name == "B").unwrap().id.clone();
    assert!(app.move_project(&c_id, -1).unwrap());
    assert_eq!(names(&app), vec!["A", "C", "B"]);
    assert!(!app.move_project(&c_id, -10).unwrap());

    app.toggle_project_archived(&b_id).unwrap();
    assert!(app.store.get_project(&b_id).unwrap().unwrap().is_archived);
    app.toggle_project_favorite(&b_id).unwrap();
    assert!(app.store.get_project(&b_id).unwrap().unwrap().is_favorite);
    app.refresh().unwrap();
    assert_eq!(names(&app), vec!["A", "C", "B"]);
}

#[test]
fn start_view_setting_persists_across_restart() {
    let tmp = TempDir::new().unwrap();
    let db_path = tmp.path().join("start-view.db");
    let mut app = AppState::new(Store::open(&db_path).unwrap(), Translator::empty()).unwrap();
    assert_eq!(app.view, View::Inbox);
    app.cycle_start_view().unwrap();
    assert_eq!(app.view, View::Today);
    assert_eq!(app.start_view_key(), "today");
    app.cycle_start_view().unwrap();
    assert_eq!(app.view, View::Upcoming);
    app.cycle_start_view().unwrap();
    assert_eq!(app.view, View::Completed);
    app.cycle_start_view().unwrap();
    assert_eq!(app.view, View::Inbox);
    app.cycle_start_view().unwrap();
    app.cycle_start_view().unwrap();
    assert_eq!(app.view, View::Upcoming);
    drop(app);

    let reopened = AppState::new(Store::open(&db_path).unwrap(), Translator::empty()).unwrap();
    assert_eq!(reopened.view, View::Upcoming);
}

#[test]
fn editor_quick_due_buttons_set_and_clear_due_dates() {
    let mut app = new_app();
    app.open_new_editor();
    let today = Utc::now().date_naive();
    app.set_editor_due_days(0).unwrap();
    let due = app.editor.as_ref().unwrap().due_input.clone();
    assert!(due.starts_with(&today.format("%Y-%m-%d").to_string()));
    assert!(due.ends_with("T09:00:00Z"));
    app.set_editor_due_days(1).unwrap();
    let tomorrow = (today + Duration::days(1)).format("%Y-%m-%d").to_string();
    assert!(app.editor.as_ref().unwrap().due_input.starts_with(&tomorrow));
    app.clear_editor_due().unwrap();
    assert!(app.editor.as_ref().unwrap().due_input.is_empty());
}

#[test]
fn move_task_between_sections_and_projects() {
    let mut app = new_app();
    app.open_new_project_editor().unwrap();
    app.new_project_name = "P1".into();
    let p1 = app.save_project_editor().unwrap().unwrap();
    app.open_new_project_editor().unwrap();
    app.new_project_name = "P2".into();
    let p2 = app.save_project_editor().unwrap().unwrap();
    let s1 = app.store.create_section(&p1.id, "S1").unwrap();
    let s2 = app.store.create_section(&p1.id, "S2").unwrap();
    let task = app
        .store
        .create_task(NewTask {
            content: "Movable".into(),
            project_id: Some(p1.id.clone()),
            ..Default::default()
        })
        .unwrap();

    app.move_task_to_section(&task.id, Some(&s2.id)).unwrap();
    let moved = app.store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(moved.section_id.as_deref(), Some(s2.id.as_str()));
    app.move_task_to_section(&task.id, None).unwrap();
    assert!(app.store.get_task(&task.id).unwrap().unwrap().section_id.is_none());

    app.move_task_to_project(&task.id, &p2.id).unwrap();
    let moved = app.store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(moved.project_id, p2.id);
    assert!(moved.section_id.is_none());
    let _ = (s1, s2);
}

#[test]
fn markdown_preview_toggle_and_section_task_grouping() {
    let mut app = new_app();
    app.open_new_editor();
    assert!(!app.markdown_preview);
    app.toggle_markdown_preview();
    assert!(app.markdown_preview);
    app.close_editor();
    assert!(!app.markdown_preview);

    app.open_new_project_editor().unwrap();
    app.new_project_name = "Grouped".into();
    let project = app.save_project_editor().unwrap().unwrap();
    let section = app.store.create_section(&project.id, "Section A").unwrap();
    app.store
        .create_task(NewTask {
            content: "In section".into(),
            project_id: Some(project.id.clone()),
            section_id: Some(section.id.clone()),
            ..Default::default()
        })
        .unwrap();
    app.store
        .create_task(NewTask {
            content: "Loose task".into(),
            project_id: Some(project.id.clone()),
            ..Default::default()
        })
        .unwrap();
    app.set_view(View::Project(project.id.clone())).unwrap();
    let section_tasks = app.tasks_in_section(Some(&section.id));
    assert_eq!(section_tasks.len(), 1);
    assert_eq!(section_tasks[0].content, "In section");
    let loose_tasks = app.tasks_in_section(None);
    assert_eq!(loose_tasks.len(), 1);
    assert_eq!(loose_tasks[0].content, "Loose task");
}

#[test]
fn completed_tasks_manager_restores_deletes_and_clears() {
    let mut app = new_app();
    let a = app.add_task("Done A").unwrap().unwrap();
    let b = app.add_task("Done B").unwrap().unwrap();
    let c = app.add_task("Done C").unwrap().unwrap();
    app.store.set_completed(&a.id, true).unwrap();
    app.store.set_completed(&b.id, true).unwrap();
    app.store.set_completed(&c.id, true).unwrap();
    app.refresh().unwrap();
    assert_eq!(app.completed_tasks().unwrap().len(), 3);

    app.restore_task(&a.id).unwrap();
    assert!(!app.store.get_task(&a.id).unwrap().unwrap().completed);
    assert_eq!(app.completed_tasks().unwrap().len(), 2);

    app.delete_completed_task(&b.id).unwrap();
    assert!(app.store.get_task(&b.id).unwrap().is_none());
    assert_eq!(app.completed_tasks().unwrap().len(), 1);

    let cleared = app.clear_completed_tasks().unwrap();
    assert_eq!(cleared, 1);
    assert!(app.completed_tasks().unwrap().is_empty());
}

#[test]
fn clearing_view_resets_selection() {
    let mut app = new_app();
    let a = app.add_task("A").unwrap().unwrap();
    app.toggle_selected(&a.id);
    assert_eq!(app.selected_count(), 1);
    app.set_view(View::Today).unwrap();
    assert_eq!(app.selected_count(), 0);
    app.set_view(View::Inbox).unwrap();
    app.toggle_selected(&a.id);
    app.set_search("zzz".into()).unwrap();
    assert_eq!(app.selected_count(), 0);
}
