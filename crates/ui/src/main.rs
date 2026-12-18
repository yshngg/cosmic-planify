use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::{NaiveDate, Utc};
use cosmic::app::{Core, Settings, Task};
use cosmic::iced::clipboard::mime::{AllowedMimeTypes, AsMimeTypes};
use cosmic::iced::{Alignment, Length, Size, Subscription, keyboard};
use cosmic::prelude::*;
use cosmic::widget::{self, menu, nav_bar};
use cosmic_planify_core::i18n::{Translator, load_system_translator};
use cosmic_planify_core::markdown::{MarkdownBlock, parse_markdown};
use cosmic_planify_core::{Priority, Result, Store};
use cosmic_planify_ui::notifications::{DbusNotifier, process_due_reminders};
use cosmic_planify_ui::state::{AppState, TransferIntent, View, next_priority, next_recurrence};

const TASK_MIME: &str = "application/x-cosmic-planify-task";

static MENU_ID: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("cosmic-planify-menu"));

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AppMenuAction {
    NewTask,
    NewProject,
    NewLabel,
    Import,
    Export,
    Settings,
    Inbox,
    Today,
    Scheduled,
    Completed,
    Quit,
}

impl menu::Action for AppMenuAction {
    type Message = Message;

    fn message(&self) -> Self::Message {
        match self {
            Self::NewTask => Message::NewTask,
            Self::NewProject => Message::ToggleProjectForm,
            Self::NewLabel => Message::ToggleLabelForm,
            Self::Import => Message::OpenImport,
            Self::Export => Message::OpenExport,
            Self::Settings => Message::Shortcut(Shortcut::OpenSettings),
            Self::Inbox => Message::Navigate(View::Inbox),
            Self::Today => Message::Navigate(View::Today),
            Self::Scheduled => Message::Navigate(View::Upcoming),
            Self::Completed => Message::Navigate(View::Completed),
            Self::Quit => Message::Shortcut(Shortcut::Quit),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct TaskDragData(String);

impl AllowedMimeTypes for TaskDragData {
    fn allowed() -> Cow<'static, [String]> {
        Cow::Owned(vec![TASK_MIME.to_string()])
    }
}

impl From<(Vec<u8>, String)> for TaskDragData {
    fn from(value: (Vec<u8>, String)) -> Self {
        Self(String::from_utf8_lossy(&value.0).to_string())
    }
}

impl AsMimeTypes for TaskDragData {
    fn available(&self) -> Cow<'static, [String]> {
        Cow::Owned(vec![TASK_MIME.to_string()])
    }

    fn as_bytes(&self, _mime_type: &str) -> Option<Cow<'static, [u8]>> {
        Some(Cow::Owned(self.0.clone().into_bytes()))
    }
}

#[derive(Clone, Debug)]
enum NavTarget {
    Inbox,
    Today,
    Upcoming,
    Project(String),
    Label(String),
}

impl NavTarget {
    fn matches(&self, view: &View) -> bool {
        match (self, view) {
            (NavTarget::Inbox, View::Inbox)
            | (NavTarget::Today, View::Today)
            | (NavTarget::Upcoming, View::Upcoming) => true,
            (NavTarget::Project(a), View::Project(b)) => a == b,
            (NavTarget::Label(a), View::Label(b)) => a == b,
            _ => false,
        }
    }

    fn to_view(&self) -> View {
        match self {
            NavTarget::Inbox => View::Inbox,
            NavTarget::Today => View::Today,
            NavTarget::Upcoming => View::Upcoming,
            NavTarget::Project(id) => View::Project(id.clone()),
            NavTarget::Label(id) => View::Label(id.clone()),
        }
    }
}

struct App {
    core: Core,
    state: AppState,
    nav_model: nav_bar::Model,
    description_content: widget::text_editor::Content<cosmic::Renderer>,
    calendar_model: widget::calendar::CalendarModel,
    search_open: bool,
}

#[derive(Debug, Clone, Copy)]
enum Shortcut {
    NewTask,
    FocusSearch,
    OpenSettings,
    Quit,
}

#[derive(Debug, Clone)]
enum Message {
    Search(String),
    NewTask,
    EditTask(String),
    ToggleTask(String),
    TogglePin(String),
    DeleteTask(String),
    ToggleSelected(String),
    CompleteSelected,
    DeleteSelected,
    ClearSelection,
    MoveTask(String, i64),
    DropTask { dragged: String, target: String },
    DropTaskToSection { dragged: String, section_id: Option<String> },
    EditorContent(String),
    EditorDescriptionAction(widget::text_editor::Action),
    ToggleMarkdownPreview,
    EditorPriority,
    EditorDue(String),
    EditorDueDays(i64),
    EditorClearDue,
    EditorDeadline(String),
    EditorProject(String),
    EditorSection(String),
    EditorLabels(String),
    EditorPinned(bool),
    EditorRecurrence,
    EditorIntervalDelta(i32),
    EditorRecurrenceWeekdays(String),
    EditorRecurrenceUntil(String),
    SaveEditor,
    CancelEditor,
    ReminderAt(String),
    ReminderOffset(String),
    AddReminder,
    DeleteReminder(String),
    ToggleExpanded(String),
    CalendarSelect(jiff::civil::Date),
    CalendarPrev,
    CalendarNext,
    ClearCalendarDate,
    ToggleProjectForm,
    ToggleProjectManager,
    ToggleProjectFavorite(String),
    ToggleProjectArchived(String),
    MoveProject(String, i64),
    EditProject(String),
    NewProjectName(String),
    NewProjectColor(String),
    NewProjectEmoji(String),
    NewProjectDescription(String),
    NewProjectParent(String),
    NewProjectBoard(bool),
    NewProjectFavorite(bool),
    NewProjectArchived(bool),
    NewProjectShowCompleted(bool),
    NewProjectSortedCycle,
    SaveProject,
    CancelProject,
    ToggleSectionForm,
    NewSectionName(String),
    AddSection,
    DeleteSection(String),
    MoveSection(String, i64),
    ToggleSectionCollapsed(String),
    ToggleSectionArchived(String),
    ToggleLabelForm,
    ToggleLabelManager,
    ToggleLabelFavorite(String),
    MoveLabel(String, i64),
    EditLabel(String),
    NewLabelName(String),
    NewLabelColor(String),
    NewLabelFavorite(bool),
    SaveLabel,
    CancelLabel,
    DeleteProject(String),
    DeleteLabel(String),
    SubtaskInput(String),
    AddSubtask,
    ToggleSubtask(String),
    DeleteSubtask(String),
    AttachmentInput(String),
    AddAttachment,
    DeleteAttachment(String),
    ToggleCompletedManager,
    RestoreTask(String),
    DeleteCompletedTask(String),
    ClearCompletedTasks,
    PickAttachment,
    AttachmentPicked(String),
    AttachmentError(String),
    OpenAttachment(String),
    ToggleTransferForm,
    OpenImport,
    OpenExport,
    TransferPath(String),
    TransferFormatCycle,
    RunExport,
    RunImport,
    ToggleNotifications(bool),
    CycleStartView,
    ToggleSearch,
    CloseSearch,
    Shortcut(Shortcut),
    Navigate(View),
    Surface(cosmic::surface::Action<Message>),
    Noop,
    Tick,
}

fn menu_button(label: String, message: Message) -> Element<'static, Message> {
    widget::button::text(label)
        .on_press(message)
        .width(Length::Fill)
        .class(cosmic::theme::Button::MenuItem)
        .into()
}

impl App {
    fn sync_nav(&mut self) {
        let mut model = nav_bar::Model::builder().text_ellipsize_middle().build();
        let mut active = None;
        let targets = vec![
            (self.state.tr("Inbox"), "mail-folder-inbox-symbolic", NavTarget::Inbox),
            (self.state.tr("Today"), "task-due-symbolic", NavTarget::Today),
            (self.state.tr("Scheduled"), "office-calendar-symbolic", NavTarget::Upcoming),
        ];
        for (label, icon, target) in targets {
            let entity =
                model.insert().text(label).icon(widget::icon::from_name(icon)).data(target.clone());
            if target.matches(&self.state.view) {
                active = Some(entity.id());
            }
        }
        let mut custom_divider_pending = true;
        for project in &self.state.projects {
            let is_current = matches!(&self.state.view, View::Project(id) if id == &project.id);
            if project.is_inbox || (project.is_archived && !is_current) {
                continue;
            }
            let count = self.state.counts.by_project.get(&project.id).copied().unwrap_or(0);
            let text = if count > 0 {
                format!("{} ({count})", project.name)
            } else {
                project.name.clone()
            };
            let target = NavTarget::Project(project.id.clone());
            let mut entity = model
                .insert()
                .text(text)
                .icon(widget::icon::from_name("folder-symbolic"))
                .data(target.clone());
            if custom_divider_pending {
                entity = entity.divider_above(true);
                custom_divider_pending = false;
            }
            if target.matches(&self.state.view) {
                active = Some(entity.id());
            }
        }
        for label in &self.state.labels {
            let target = NavTarget::Label(label.id.clone());
            let mut entity = model
                .insert()
                .text(label.name.clone())
                .icon(widget::icon::from_name("insert-star-symbolic"))
                .data(target.clone());
            if custom_divider_pending {
                entity = entity.divider_above(true);
                custom_divider_pending = false;
            }
            if target.matches(&self.state.view) {
                active = Some(entity.id());
            }
        }
        if let Some(id) = active {
            model.activate(id);
        } else if !matches!(self.state.view, View::Settings) {
            model.activate_position(0);
        }
        self.nav_model = model;
    }

    fn apply<T>(&mut self, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => {
                self.state.error = None;
                Some(value)
            }
            Err(err) => {
                self.state.error = Some(err.to_string());
                None
            }
        }
    }

    fn active_title(&self) -> String {
        match &self.state.view {
            View::Project(id) => self
                .state
                .projects
                .iter()
                .find(|p| &p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| self.state.tr("Project")),
            View::Label(id) => self
                .state
                .labels
                .iter()
                .find(|l| &l.id == id)
                .map(|l| l.name.clone())
                .unwrap_or_else(|| self.state.tr("Labels")),
            other => self.state.tr(other.title_key()),
        }
    }

    fn update_title(&mut self) -> Task<Message> {
        let title = self.active_title();
        self.set_header_title(title.clone());
        let window_title = format!("{title} — Cosmic Planify");
        if let Some(id) = self.core.main_window_id() {
            self.set_window_title(window_title, id)
        } else {
            Task::none()
        }
    }
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = "io.github.yshngg.cosmic-planify";

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, _flags: Self::Flags) -> (Self, Task<Self::Message>) {
        let locale = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LC_MESSAGES"))
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_default();
        let locale = locale.split(['.', '@']).next().unwrap_or("").to_string();
        let translator = load_system_translator(&locale).unwrap_or_else(|_| Translator::empty());
        let db_path = std::env::var("COSMIC_PLANIFY_DB")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| Store::default_db_path());
        let state = match Store::open(db_path) {
            Ok(store) => match AppState::new(store, translator) {
                Ok(state) => state,
                Err(err) => {
                    eprintln!("failed to initialize state: {err}");
                    std::process::exit(1);
                }
            },
            Err(err) => {
                eprintln!("failed to open database: {err}");
                std::process::exit(1);
            }
        };
        let mut app = Self {
            core,
            state,
            nav_model: nav_bar::Model::builder().build(),
            description_content: widget::text_editor::Content::new(),
            calendar_model: widget::calendar::CalendarModel::now(),
            search_open: false,
        };
        app.sync_nav();
        let task = app.update_title();
        (app, task)
    }

    fn nav_model(&self) -> Option<&nav_bar::Model> {
        Some(&self.nav_model)
    }

    fn header_start(&self) -> Vec<Element<'_, Self::Message>> {
        let key_binds: HashMap<menu::KeyBind, AppMenuAction> = HashMap::new();
        let menus = vec![
            (
                self.state.tr("File"),
                vec![
                    menu::Item::Button(self.state.tr("New Task"), None, AppMenuAction::NewTask),
                    menu::Item::Button(
                        self.state.tr("New Project"),
                        None,
                        AppMenuAction::NewProject,
                    ),
                    menu::Item::Button(self.state.tr("New Label"), None, AppMenuAction::NewLabel),
                    menu::Item::Divider,
                    menu::Item::Button(self.state.tr("Import"), None, AppMenuAction::Import),
                    menu::Item::Button(self.state.tr("Export"), None, AppMenuAction::Export),
                    menu::Item::Divider,
                    menu::Item::Button(self.state.tr("Quit"), None, AppMenuAction::Quit),
                ],
            ),
            (
                self.state.tr("View"),
                vec![
                    menu::Item::Button(self.state.tr("Inbox"), None, AppMenuAction::Inbox),
                    menu::Item::Button(self.state.tr("Today"), None, AppMenuAction::Today),
                    menu::Item::Button(self.state.tr("Scheduled"), None, AppMenuAction::Scheduled),
                    menu::Item::Button(
                        self.state.tr("Completed Tasks"),
                        None,
                        AppMenuAction::Completed,
                    ),
                    menu::Item::Divider,
                    menu::Item::Button(self.state.tr("Settings"), None, AppMenuAction::Settings),
                ],
            ),
        ];
        vec![
            widget::responsive_menu_bar()
                .item_width(menu::ItemWidth::Uniform(220))
                .item_height(menu::ItemHeight::Dynamic(36))
                .into_element(&self.core, &key_binds, MENU_ID.clone(), Message::Surface, menus),
        ]
    }

    fn header_end(&self) -> Vec<Element<'_, Self::Message>> {
        let mut elements: Vec<Element<'_, Self::Message>> = Vec::new();
        if self.search_open {
            elements.push(
                widget::text_input::search_input(self.state.tr("Search"), &self.state.search)
                    .id(widget::Id::new("search"))
                    .on_input(Message::Search)
                    .on_clear(Message::CloseSearch)
                    .on_unfocus(Message::CloseSearch)
                    .width(Length::Fixed(220.0))
                    .into(),
            );
        } else {
            elements.push(
                widget::button::icon(widget::icon::from_name("system-search-symbolic"))
                    .tooltip(self.state.tr("Search"))
                    .on_press(Message::ToggleSearch)
                    .into(),
            );
        }
        elements.push(
            widget::button::icon(widget::icon::from_name("list-add-symbolic"))
                .tooltip(self.state.tr("Add Task"))
                .on_press(Message::NewTask)
                .into(),
        );
        elements
    }

    fn context_drawer(&self) -> widget::ContextDrawer<'_, Self::Message> {
        if self.state.editor.is_some() {
            let title = self
                .state
                .editor
                .as_ref()
                .and_then(|editor| editor.id.as_ref())
                .map(|_| self.state.tr("Task Details"))
                .unwrap_or_else(|| self.state.tr("New Task"));
            widget::context_drawer(self.editor_panel(), Message::CancelEditor).title(title)
        } else {
            widget::context_drawer_disabled()
        }
    }

    fn dialog(&self) -> Option<Element<'_, Self::Message>> {
        if self.state.show_completed_manager {
            return Some(self.completed_manager_dialog());
        }
        if self.state.show_project_manager {
            return Some(self.project_manager_dialog());
        }
        if self.state.show_label_manager {
            return Some(self.label_manager_dialog());
        }
        if self.state.show_project_form {
            return Some(self.project_dialog());
        }
        if self.state.show_section_form {
            return Some(self.section_dialog());
        }
        if self.state.show_label_form {
            return Some(self.label_dialog());
        }
        if self.state.show_transfer_form {
            return Some(self.transfer_dialog());
        }
        None
    }

    fn on_escape(&mut self) -> Task<Self::Message> {
        if self.state.editor.is_some() {
            self.state.close_editor();
            self.description_content = widget::text_editor::Content::new();
            self.set_show_context(false);
            return Task::none();
        }
        if self.state.show_project_form
            || self.state.show_section_form
            || self.state.show_label_form
            || self.state.show_transfer_form
            || self.state.show_project_manager
            || self.state.show_label_manager
            || self.state.show_completed_manager
        {
            self.state.show_project_form = false;
            self.state.show_section_form = false;
            self.state.show_label_form = false;
            self.state.show_transfer_form = false;
            self.state.show_project_manager = false;
            self.state.show_label_manager = false;
            self.state.show_completed_manager = false;
            self.state.editing_project_id = None;
            self.state.editing_label_id = None;
            return Task::none();
        }
        if self.search_open {
            self.search_open = false;
            let result = self.state.set_search(String::new());
            if let Err(err) = result {
                self.state.error = Some(err.to_string());
            }
        }
        Task::none()
    }

    fn on_nav_select(&mut self, id: nav_bar::Id) -> Task<Self::Message> {
        if let Some(target) = self.nav_model.data::<NavTarget>(id).cloned() {
            let view = target.to_view();
            if !matches!(view, View::Upcoming) {
                self.state.calendar_date = None;
            }
            if self.state.set_view(view).is_ok() {
                self.state.error = None;
            } else {
                self.state.error = Some("failed to switch view".into());
            }
            self.state.close_editor();
            self.description_content = widget::text_editor::Content::new();
            self.set_show_context(false);
            self.sync_nav();
            self.update_title()
        } else {
            Task::none()
        }
    }

    fn update(&mut self, message: Self::Message) -> Task<Self::Message> {
        match message {
            Message::Search(value) => {
                let result = self.state.set_search(value);
                self.apply(result);
            }
            Message::NewTask => {
                self.state.open_new_editor();
                self.description_content = widget::text_editor::Content::new();
                self.set_show_context(true);
            }
            Message::EditTask(id) => {
                let result = self.state.open_editor(&id);
                if self.apply(result).is_some() {
                    if let Some(editor) = &self.state.editor {
                        self.description_content =
                            widget::text_editor::Content::with_text(&editor.description);
                    }
                    self.set_show_context(true);
                }
            }
            Message::ToggleTask(id) => {
                let result = self.state.toggle_task(&id);
                if self.apply(result).is_some() {
                    self.sync_nav();
                }
            }
            Message::TogglePin(id) => {
                let result = self.state.toggle_pin(&id);
                self.apply(result);
            }
            Message::DeleteTask(id) => {
                let result = self.state.delete_task(&id);
                self.apply(result);
                self.sync_nav();
            }
            Message::ToggleSelected(id) => {
                self.state.toggle_selected(&id);
            }
            Message::CompleteSelected => {
                let result = self.state.complete_selected(true);
                if self.apply(result).is_some() {
                    self.sync_nav();
                }
            }
            Message::DeleteSelected => {
                let result = self.state.delete_selected();
                if self.apply(result).is_some() {
                    self.sync_nav();
                }
            }
            Message::ClearSelection => {
                self.state.clear_selection();
            }
            Message::MoveTask(id, delta) => {
                let result = self.state.move_task(&id, delta);
                self.apply(result);
            }
            Message::DropTask { dragged, target } => {
                let result = self.state.move_task_before(&dragged, &target);
                self.apply(result);
            }
            Message::DropTaskToSection { dragged, section_id } => {
                let result = self.state.move_task_to_section(&dragged, section_id.as_deref());
                self.apply(result);
            }
            Message::EditorContent(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.content = value;
                }
            }
            Message::EditorDescriptionAction(action) => {
                self.description_content.perform(action);
                let text = self.description_content.text();
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.description = text;
                }
            }
            Message::ToggleMarkdownPreview => {
                self.state.toggle_markdown_preview();
            }
            Message::EditorPriority => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.priority = next_priority(editor.priority);
                }
            }
            Message::EditorDue(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.due_input = value;
                }
            }
            Message::EditorDueDays(days) => {
                let result = self.state.set_editor_due_days(days);
                self.apply(result);
            }
            Message::EditorClearDue => {
                let result = self.state.clear_editor_due();
                self.apply(result);
            }
            Message::EditorDeadline(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.deadline_input = value;
                }
            }
            Message::EditorProject(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.project_name = value;
                }
            }
            Message::EditorSection(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.section_name = value;
                }
            }
            Message::EditorLabels(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.labels_input = value;
                }
            }
            Message::EditorPinned(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.pinned = value;
                }
            }
            Message::EditorRecurrence => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.recurrence = next_recurrence(editor.recurrence);
                }
            }
            Message::EditorIntervalDelta(delta) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    let next = editor.recurrence_interval as i32 + delta;
                    editor.recurrence_interval = next.clamp(1, 365) as u32;
                }
            }
            Message::EditorRecurrenceWeekdays(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.recurrence_weekdays_input = value;
                }
            }
            Message::EditorRecurrenceUntil(value) => {
                if let Some(editor) = self.state.editor.as_mut() {
                    editor.recurrence_until_input = value;
                }
            }
            Message::ReminderAt(value) => {
                self.state.reminder_at_input = value;
            }
            Message::ReminderOffset(value) => {
                self.state.reminder_offset_input = value;
            }
            Message::AddReminder => {
                let result = self.state.add_reminder_from_inputs();
                self.apply(result);
            }
            Message::DeleteReminder(id) => {
                let result = self.state.delete_reminder(&id);
                self.apply(result);
            }
            Message::ToggleExpanded(id) => {
                self.state.toggle_expanded(&id);
            }
            Message::CalendarSelect(date) => {
                self.calendar_model.selected = date;
                let chrono_date = NaiveDate::from_ymd_opt(
                    date.year() as i32,
                    date.month() as u32,
                    date.day() as u32,
                );
                let result = self.state.set_scheduled_date(chrono_date);
                self.apply(result);
            }
            Message::CalendarPrev => {
                self.calendar_model.show_prev_month();
            }
            Message::CalendarNext => {
                self.calendar_model.show_next_month();
            }
            Message::ClearCalendarDate => {
                let result = self.state.set_scheduled_date(None);
                self.apply(result);
            }
            Message::SaveEditor => {
                let result = self.state.save_editor();
                if self.apply(result).is_some() {
                    self.sync_nav();
                    self.description_content = widget::text_editor::Content::new();
                    self.set_show_context(false);
                }
            }
            Message::CancelEditor => {
                self.state.close_editor();
                self.description_content = widget::text_editor::Content::new();
                self.set_show_context(false);
            }
            Message::ToggleProjectForm => {
                if self.state.show_project_form {
                    self.state.show_project_form = false;
                    self.state.editing_project_id = None;
                } else {
                    let result = self.state.open_new_project_editor();
                    self.apply(result);
                    self.state.show_section_form = false;
                    self.state.show_label_form = false;
                    self.state.show_transfer_form = false;
                    self.state.show_project_manager = false;
                    self.state.show_label_manager = false;
                }
            }
            Message::ToggleProjectManager => {
                self.state.show_project_manager = !self.state.show_project_manager;
                self.state.show_project_form = false;
                self.state.show_section_form = false;
                self.state.show_label_form = false;
                self.state.show_transfer_form = false;
                self.state.show_label_manager = false;
            }
            Message::ToggleProjectFavorite(id) => {
                let result = self.state.toggle_project_favorite(&id);
                self.apply(result);
            }
            Message::ToggleProjectArchived(id) => {
                let result = self.state.toggle_project_archived(&id);
                self.apply(result);
                self.sync_nav();
            }
            Message::MoveProject(id, delta) => {
                let result = self.state.move_project(&id, delta);
                self.apply(result);
                self.sync_nav();
            }
            Message::EditProject(id) => {
                let result = self.state.open_project_editor(&id);
                if self.apply(result).is_some() {
                    self.state.show_section_form = false;
                    self.state.show_label_form = false;
                    self.state.show_transfer_form = false;
                    self.state.show_project_manager = false;
                    self.state.show_label_manager = false;
                }
            }
            Message::NewProjectName(value) => {
                self.state.new_project_name = value;
            }
            Message::NewProjectColor(value) => {
                self.state.new_project_color = value;
            }
            Message::NewProjectEmoji(value) => {
                self.state.new_project_emoji = value;
            }
            Message::NewProjectDescription(value) => {
                self.state.new_project_description = value;
            }
            Message::NewProjectParent(value) => {
                self.state.new_project_parent = value;
            }
            Message::NewProjectBoard(value) => {
                self.state.new_project_board = value;
            }
            Message::NewProjectFavorite(value) => {
                self.state.new_project_favorite = value;
            }
            Message::NewProjectArchived(value) => {
                self.state.new_project_archived = value;
            }
            Message::NewProjectShowCompleted(value) => {
                self.state.new_project_show_completed = value;
            }
            Message::NewProjectSortedCycle => {
                self.state.new_project_sorted_by = self.state.new_project_sorted_by.next();
            }
            Message::SaveProject => {
                let result = self.state.save_project_editor();
                if self.apply(result).is_some() {
                    self.sync_nav();
                }
            }
            Message::CancelProject => {
                self.state.show_project_form = false;
                self.state.editing_project_id = None;
                self.state.new_project_name.clear();
            }
            Message::ToggleSectionForm => {
                self.state.show_section_form = !self.state.show_section_form;
                self.state.show_project_form = false;
                self.state.show_label_form = false;
                self.state.show_transfer_form = false;
                self.state.new_section_name.clear();
            }
            Message::NewSectionName(value) => {
                self.state.new_section_name = value;
            }
            Message::AddSection => {
                let name = self.state.new_section_name.trim().to_string();
                if !name.is_empty() {
                    let result = self.state.add_section(&name);
                    self.apply(result);
                }
            }
            Message::DeleteSection(id) => {
                let result = self.state.delete_section(&id);
                self.apply(result);
            }
            Message::MoveSection(id, delta) => {
                let result = self.state.move_section(&id, delta);
                self.apply(result);
            }
            Message::ToggleSectionCollapsed(id) => {
                let result = self.state.toggle_section_collapsed(&id);
                self.apply(result);
            }
            Message::ToggleSectionArchived(id) => {
                let result = self.state.toggle_section_archived(&id);
                self.apply(result);
            }
            Message::ToggleLabelForm => {
                if self.state.show_label_form {
                    self.state.show_label_form = false;
                    self.state.editing_label_id = None;
                } else {
                    let result = self.state.open_new_label_editor();
                    self.apply(result);
                    self.state.show_project_form = false;
                    self.state.show_section_form = false;
                    self.state.show_transfer_form = false;
                    self.state.show_project_manager = false;
                    self.state.show_label_manager = false;
                }
            }
            Message::ToggleLabelManager => {
                self.state.show_label_manager = !self.state.show_label_manager;
                self.state.show_project_form = false;
                self.state.show_section_form = false;
                self.state.show_label_form = false;
                self.state.show_transfer_form = false;
                self.state.show_project_manager = false;
            }
            Message::ToggleLabelFavorite(id) => {
                let result = self.state.toggle_label_favorite(&id);
                self.apply(result);
                self.sync_nav();
            }
            Message::MoveLabel(id, delta) => {
                let result = self.state.move_label(&id, delta);
                self.apply(result);
                self.sync_nav();
            }
            Message::EditLabel(id) => {
                let result = self.state.open_label_editor(&id);
                if self.apply(result).is_some() {
                    self.state.show_project_form = false;
                    self.state.show_section_form = false;
                    self.state.show_transfer_form = false;
                    self.state.show_project_manager = false;
                    self.state.show_label_manager = false;
                }
            }
            Message::NewLabelName(value) => {
                self.state.new_label_name = value;
            }
            Message::NewLabelColor(value) => {
                self.state.new_label_color = value;
            }
            Message::NewLabelFavorite(value) => {
                self.state.new_label_favorite = value;
            }
            Message::SaveLabel => {
                let result = self.state.save_label_editor();
                if self.apply(result).is_some() {
                    self.sync_nav();
                }
            }
            Message::CancelLabel => {
                self.state.show_label_form = false;
                self.state.editing_label_id = None;
                self.state.new_label_name.clear();
            }
            Message::DeleteProject(id) => {
                let result = self.state.delete_project(&id);
                self.apply(result);
                self.sync_nav();
            }
            Message::DeleteLabel(id) => {
                let result = self.state.delete_label(&id);
                self.apply(result);
                self.sync_nav();
            }
            Message::ToggleCompletedManager => {
                self.state.show_completed_manager = !self.state.show_completed_manager;
                self.state.show_project_form = false;
                self.state.show_section_form = false;
                self.state.show_label_form = false;
                self.state.show_transfer_form = false;
                self.state.show_project_manager = false;
                self.state.show_label_manager = false;
            }
            Message::RestoreTask(id) => {
                let result = self.state.restore_task(&id);
                self.apply(result);
                self.sync_nav();
            }
            Message::DeleteCompletedTask(id) => {
                let result = self.state.delete_completed_task(&id);
                self.apply(result);
                self.sync_nav();
            }
            Message::ClearCompletedTasks => {
                let result = self.state.clear_completed_tasks();
                self.apply(result);
                self.sync_nav();
            }
            Message::PickAttachment => {
                return cosmic::task::future(async move {
                    let dialog = cosmic::dialog::file_chooser::open::Dialog::new()
                        .title("Choose attachment")
                        .filter(
                            cosmic::dialog::file_chooser::FileFilter::new("All files").glob("*"),
                        );
                    match dialog.open_file().await {
                        Ok(response) => match response.url().to_file_path() {
                            Ok(path) => {
                                Message::AttachmentPicked(path.to_string_lossy().to_string())
                            }
                            Err(_) => {
                                Message::AttachmentError("selected file is not a local file".into())
                            }
                        },
                        Err(cosmic::dialog::file_chooser::Error::Cancelled) => Message::Noop,
                        Err(err) => Message::AttachmentError(err.to_string()),
                    }
                });
            }
            Message::AttachmentPicked(path) => {
                self.state.attachment_input = path.clone();
                let result = self.state.add_attachment(&path);
                self.apply(result);
            }
            Message::AttachmentError(message) => {
                self.state.error = Some(message);
            }
            Message::OpenAttachment(path) => {
                if let Err(err) = std::process::Command::new("xdg-open").arg(&path).spawn() {
                    self.state.error = Some(err.to_string());
                }
            }
            Message::Navigate(view) => {
                let result = self.state.set_view(view);
                if self.apply(result).is_some() {
                    self.state.close_editor();
                    self.description_content = widget::text_editor::Content::new();
                    self.set_show_context(false);
                    self.sync_nav();
                    return self.update_title();
                }
            }
            Message::Surface(action) => {
                return cosmic::task::message(cosmic::Action::Surface(action));
            }
            Message::Noop => {}
            Message::SubtaskInput(value) => {
                self.state.subtask_input = value;
            }
            Message::AddSubtask => {
                let content = self.state.subtask_input.trim().to_string();
                if !content.is_empty() {
                    let result = self.state.add_subtask(&content);
                    self.apply(result);
                    self.sync_nav();
                }
            }
            Message::ToggleSubtask(id) => {
                let result = self.state.toggle_subtask(&id);
                self.apply(result);
            }
            Message::DeleteSubtask(id) => {
                let result = self.state.delete_subtask(&id);
                self.apply(result);
            }
            Message::AttachmentInput(value) => {
                self.state.attachment_input = value;
            }
            Message::AddAttachment => {
                let path = self.state.attachment_input.trim().to_string();
                if !path.is_empty() {
                    let result = self.state.add_attachment(&path);
                    self.apply(result);
                }
            }
            Message::DeleteAttachment(id) => {
                let result = self.state.delete_attachment(&id);
                self.apply(result);
            }
            Message::ToggleTransferForm => {
                self.state.show_transfer_form = !self.state.show_transfer_form;
                if self.state.show_transfer_form {
                    self.state.transfer_intent = TransferIntent::Both;
                }
                self.state.show_project_form = false;
                self.state.show_label_form = false;
            }
            Message::OpenImport => {
                self.state.show_transfer_form = true;
                self.state.transfer_intent = TransferIntent::Import;
                self.state.show_project_form = false;
                self.state.show_section_form = false;
                self.state.show_label_form = false;
                self.state.show_project_manager = false;
                self.state.show_label_manager = false;
                self.state.show_completed_manager = false;
            }
            Message::OpenExport => {
                self.state.show_transfer_form = true;
                self.state.transfer_intent = TransferIntent::Export;
                self.state.show_project_form = false;
                self.state.show_section_form = false;
                self.state.show_label_form = false;
                self.state.show_project_manager = false;
                self.state.show_label_manager = false;
                self.state.show_completed_manager = false;
            }
            Message::TransferPath(value) => {
                if let Some(format) = cosmic_planify_ui::state::TransferFormat::from_path(&value) {
                    self.state.transfer_format = format;
                }
                self.state.transfer_path = value;
            }
            Message::TransferFormatCycle => {
                self.state.transfer_format = self.state.transfer_format.next();
            }
            Message::RunExport => {
                let result = self.state.export_from_form();
                if self.apply(result).is_some() {
                    self.state.show_transfer_form = false;
                }
            }
            Message::RunImport => {
                let result = self.state.import_from_form();
                if self.apply(result).is_some() {
                    self.state.show_transfer_form = false;
                    self.sync_nav();
                    self.description_content = widget::text_editor::Content::new();
                }
            }
            Message::ToggleNotifications(enabled) => {
                let result = self.state.set_notifications_enabled(enabled);
                self.apply(result);
            }
            Message::CycleStartView => {
                let result = self.state.cycle_start_view();
                if self.apply(result).is_some() {
                    self.sync_nav();
                }
            }
            Message::ToggleSearch => {
                if self.search_open {
                    self.search_open = false;
                    let result = self.state.set_search(String::new());
                    self.apply(result);
                } else {
                    self.search_open = true;
                    return widget::text_input::focus(widget::Id::new("search"));
                }
            }
            Message::CloseSearch => {
                if self.search_open || !self.state.search.is_empty() {
                    self.search_open = false;
                    let result = self.state.set_search(String::new());
                    self.apply(result);
                }
            }
            Message::Shortcut(shortcut) => match shortcut {
                Shortcut::NewTask => {
                    return self.update(Message::NewTask);
                }
                Shortcut::FocusSearch => {
                    self.search_open = true;
                    return widget::text_input::focus(widget::Id::new("search"));
                }
                Shortcut::OpenSettings => {
                    let result = self.state.set_view(View::Settings);
                    if self.apply(result).is_some() {
                        self.sync_nav();
                        return self.update_title();
                    }
                }
                Shortcut::Quit => {
                    return cosmic::iced::exit();
                }
            },
            Message::Tick => {
                let now = Utc::now();
                let mut notifier = DbusNotifier;
                let result = process_due_reminders(&mut self.state, now, &mut notifier);
                if let Err(err) = result {
                    self.state.error = Some(err.to_string());
                }
            }
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let timer =
            cosmic::iced::time::every(std::time::Duration::from_secs(30)).map(|_| Message::Tick);
        let shortcuts = keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed { key, modifiers, .. } if modifiers.control() => match &key
            {
                keyboard::Key::Character(c) if c.eq_ignore_ascii_case("n") => {
                    Some(Message::Shortcut(Shortcut::NewTask))
                }
                keyboard::Key::Character(c) if c.eq_ignore_ascii_case("f") => {
                    Some(Message::Shortcut(Shortcut::FocusSearch))
                }
                keyboard::Key::Character(c) if c == "," => {
                    Some(Message::Shortcut(Shortcut::OpenSettings))
                }
                keyboard::Key::Character(c) if c.eq_ignore_ascii_case("q") => {
                    Some(Message::Shortcut(Shortcut::Quit))
                }
                _ => None,
            },
            _ => None,
        });
        Subscription::batch(vec![timer, shortcuts])
    }

    fn view(&self) -> Element<'_, Self::Message> {
        let spacing = cosmic::theme::spacing().space_s;
        let mut view_actions: Vec<Element<'_, Message>> = Vec::new();
        match &self.state.view {
            View::Project(id) => {
                view_actions.push(
                    widget::button::standard(self.state.tr("Edit Project"))
                        .on_press(Message::EditProject(id.clone()))
                        .into(),
                );
                view_actions.push(
                    widget::button::standard(self.state.tr("Sections"))
                        .on_press(Message::ToggleSectionForm)
                        .into(),
                );
                view_actions.push(
                    widget::button::destructive(self.state.tr("Delete Project"))
                        .on_press(Message::DeleteProject(id.clone()))
                        .into(),
                );
            }
            View::Label(id) => {
                view_actions.push(
                    widget::button::standard(self.state.tr("Edit Label"))
                        .on_press(Message::EditLabel(id.clone()))
                        .into(),
                );
                view_actions.push(
                    widget::button::destructive(self.state.tr("Delete Label"))
                        .on_press(Message::DeleteLabel(id.clone()))
                        .into(),
                );
            }
            View::Completed => {
                view_actions.push(
                    widget::button::standard(self.state.tr("Manage Completed"))
                        .on_press(Message::ToggleCompletedManager)
                        .into(),
                );
                view_actions.push(
                    widget::button::destructive(self.state.tr("Clear Completed"))
                        .on_press(Message::ClearCompletedTasks)
                        .into(),
                );
            }
            _ => {}
        }

        let mut content = widget::column::with_capacity(8);
        if !view_actions.is_empty() {
            let mut action_row = widget::row::with_capacity(view_actions.len() + 1)
                .push(widget::space::horizontal());
            for action in view_actions {
                action_row = action_row.push(action);
            }
            content = content
                .push(action_row.spacing(spacing).align_y(Alignment::Center).width(Length::Fill));
        }

        if let Some(error) = &self.state.error {
            content = content.push(
                widget::container(widget::text::body(error.clone())).padding(8).width(Length::Fill),
            );
        }

        if matches!(self.state.view, View::Settings) {
            content = content.push(self.settings_view());
        } else {
            if self.state.selected_count() > 0 {
                let selection_bar = widget::row::with_capacity(5)
                    .push(widget::text::body(format!(
                        "{} {}",
                        self.state.selected_count(),
                        self.state.tr("selected")
                    )))
                    .push(widget::space::horizontal())
                    .push(
                        widget::button::standard(self.state.tr("Complete Selected"))
                            .on_press(Message::CompleteSelected),
                    )
                    .push(
                        widget::button::destructive(self.state.tr("Delete Selected"))
                            .on_press(Message::DeleteSelected),
                    )
                    .push(
                        widget::button::text(self.state.tr("Clear"))
                            .on_press(Message::ClearSelection),
                    )
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill);
                content =
                    content.push(widget::container(selection_bar).padding(8).width(Length::Fill));
            }

            if self.state.current_project_is_board() {
                content = content.push(self.board_view());
            } else if matches!(self.state.view, View::Upcoming) {
                content = content.push(self.scheduled_list_view());
            } else if matches!(self.state.view, View::Project(_)) && !self.state.sections.is_empty()
            {
                let mut list: Vec<Element<'_, Message>> = Vec::new();
                for section in self.state.sections.iter().filter(|s| !s.archived) {
                    let collapse_label = if section.collapsed { "▸" } else { "▾" };
                    list.push(
                        widget::row::with_capacity(2)
                            .push(
                                widget::button::text(collapse_label)
                                    .on_press(Message::ToggleSectionCollapsed(section.id.clone())),
                            )
                            .push(widget::text::heading(section.name.clone()))
                            .spacing(6)
                            .align_y(Alignment::Center)
                            .into(),
                    );
                    if !section.collapsed {
                        for task in self.state.tasks_in_section(Some(&section.id)) {
                            list.push(self.task_row(&task));
                        }
                    }
                }
                let uncategorized = self.state.tasks_in_section(None);
                if !uncategorized.is_empty() {
                    list.push(widget::text::heading(self.state.tr("Uncategorized")).into());
                    for task in uncategorized {
                        list.push(self.task_row(&task));
                    }
                }
                if list.is_empty() {
                    list.push(widget::text::body(self.state.tr("No tasks")).into());
                }
                let task_list = widget::scrollable(
                    widget::column::with_children(list).spacing(6).width(Length::Fill),
                )
                .height(Length::Fill);
                content = content
                    .push(widget::container(task_list).height(Length::Fill).width(Length::Fill));
            } else {
                let list: Vec<Element<'_, Message>> = if self.state.tasks.is_empty() {
                    vec![widget::text::body(self.state.tr("No tasks")).into()]
                } else {
                    self.state.tasks.iter().map(|task| self.task_row(task)).collect()
                };
                let task_list = widget::scrollable(
                    widget::column::with_children(list).spacing(6).width(Length::Fill),
                )
                .height(Length::Fill);
                content = content
                    .push(widget::container(task_list).height(Length::Fill).width(Length::Fill));
            }
        }
        content = content.spacing(spacing).width(Length::Fill).height(Length::Fill).padding(16);

        content.into()
    }
}

impl App {
    fn board_column<'a>(
        &'a self,
        title: String,
        tasks: Vec<&'a cosmic_planify_core::Task>,
        section_id: Option<String>,
    ) -> Element<'a, Message> {
        let mut items: Vec<Element<'a, Message>> = vec![widget::text::heading(title).into()];
        if tasks.is_empty() {
            items.push(widget::text::caption(self.state.tr("No tasks")).into());
        } else {
            for task in tasks {
                items.push(self.task_row(task));
            }
        }
        let column =
            widget::container(widget::column::with_children(items).spacing(6).width(Length::Fill))
                .padding(8)
                .width(Length::Fixed(280.0))
                .height(Length::Fill);
        let target_section = section_id.clone();
        widget::dnd_destination::dnd_destination_for_data::<TaskDragData, Message>(
            column,
            move |data, _action| Message::DropTaskToSection {
                dragged: data.map(|data| data.0).unwrap_or_default(),
                section_id: target_section.clone(),
            },
        )
        .into()
    }

    fn board_view<'a>(&'a self) -> Element<'a, Message> {
        let mut columns: Vec<Element<'a, Message>> = Vec::new();
        for section in self.state.sections.iter().filter(|section| !section.archived) {
            let tasks: Vec<&cosmic_planify_core::Task> = self
                .state
                .tasks
                .iter()
                .filter(|t| t.section_id.as_deref() == Some(section.id.as_str()))
                .collect();
            columns.push(self.board_column(section.name.clone(), tasks, Some(section.id.clone())));
        }
        let uncategorized: Vec<&cosmic_planify_core::Task> =
            self.state.tasks.iter().filter(|t| t.section_id.is_none()).collect();
        columns.push(self.board_column(self.state.tr("Uncategorized"), uncategorized, None));
        widget::scrollable(
            widget::row::with_children(columns)
                .spacing(8)
                .height(Length::Fill)
                .width(Length::Shrink),
        )
        .horizontal()
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
    }

    fn scheduled_list_view<'a>(&'a self) -> Element<'a, Message> {
        let mut calendar = widget::column::with_capacity(3).push(widget::calendar(
            &self.calendar_model,
            Message::CalendarSelect,
            || Message::CalendarPrev,
            || Message::CalendarNext,
            jiff::civil::Weekday::Monday,
        ));
        if let Some(date) = self.state.calendar_date {
            calendar = calendar.push(
                widget::row::with_capacity(2)
                    .push(widget::text::body(date.format("%Y-%m-%d").to_string()))
                    .push(
                        widget::button::text(self.state.tr("Clear"))
                            .on_press(Message::ClearCalendarDate),
                    )
                    .spacing(8)
                    .align_y(Alignment::Center),
            );
        }
        let calendar =
            widget::container(calendar.width(Length::Fixed(340.0))).width(Length::Fixed(360.0));

        let groups = self.state.scheduled_groups(Utc::now());
        let right: Element<'a, Message> = if groups.is_empty() {
            widget::text::body(self.state.tr("No tasks")).into()
        } else {
            let mut items: Vec<Element<'a, Message>> = Vec::new();
            for (group, tasks) in groups {
                items.push(widget::text::heading(self.state.tr(group.title_key())).into());
                for task in &tasks {
                    items.push(self.task_row(task));
                }
            }
            widget::scrollable(widget::column::with_children(items).spacing(6).width(Length::Fill))
                .height(Length::Fill)
                .width(Length::Fill)
                .into()
        };
        widget::row::with_capacity(2)
            .push(calendar)
            .push(widget::container(right).width(Length::Fill).height(Length::Fill))
            .spacing(12)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    }

    fn settings_view<'a>(&'a self) -> Element<'a, Message> {
        use cosmic::widget::settings;
        let general = settings::section()
            .title(self.state.tr("General"))
            .add(settings::item(
                self.state.tr("Start view"),
                widget::button::standard(self.state.tr(self.state.start_view_title_key()))
                    .on_press(Message::CycleStartView),
            ))
            .add(settings::item(
                self.state.tr("Notifications"),
                widget::checkbox(self.state.notifications_enabled())
                    .label(self.state.tr("Show desktop reminders"))
                    .on_toggle(Message::ToggleNotifications),
            ));
        let organization = settings::section()
            .title(self.state.tr("Organization"))
            .add(settings::item(
                self.state.tr("Projects"),
                widget::button::standard(self.state.tr("Manage Projects"))
                    .on_press(Message::ToggleProjectManager),
            ))
            .add(settings::item(
                self.state.tr("Labels"),
                widget::button::standard(self.state.tr("Manage Labels"))
                    .on_press(Message::ToggleLabelManager),
            ));
        let data = settings::section()
            .title(self.state.tr("Data"))
            .add(settings::item(
                self.state.tr("Database"),
                widget::text::body(Store::default_db_path().display().to_string()),
            ))
            .add(settings::item(
                self.state.tr("Import/Export"),
                widget::button::standard(self.state.tr("Open Import/Export"))
                    .on_press(Message::ToggleTransferForm),
            ));
        let about = settings::section()
            .title(self.state.tr("About"))
            .add(settings::item(
                self.state.tr("Version"),
                widget::text::body(env!("CARGO_PKG_VERSION")),
            ))
            .add(settings::item(self.state.tr("License"), widget::text::body("GPL-3.0-or-later")))
            .add(settings::item(
                self.state.tr("Project"),
                widget::text::body("github.com/yshngg/cosmic-planify"),
            ));
        widget::settings::view_column(vec![
            general.into(),
            organization.into(),
            data.into(),
            about.into(),
        ])
        .width(Length::Fill)
        .into()
    }

    fn task_row<'a>(&'a self, task: &cosmic_planify_core::Task) -> Element<'a, Message> {
        let label_names: Vec<String> = task
            .labels
            .iter()
            .filter_map(|id| self.state.labels.iter().find(|l| &l.id == id).map(|l| l.name.clone()))
            .collect();
        let mut meta_parts = Vec::new();
        if let Some(due) = task.due_date {
            meta_parts.push(format!("{}: {}", self.state.tr("Due"), due.format("%Y-%m-%d %H:%M")));
        }
        if task.priority != Priority::None {
            meta_parts.push(format!("{}: {}", self.state.tr("Priority"), task.priority.as_str()));
        }
        if !label_names.is_empty() {
            meta_parts.push(label_names.join(", "));
        }
        if let Some(recurrence) = &task.recurrence {
            meta_parts.push(format!(
                "{}: {}",
                self.state.tr("Recurrence"),
                recurrence.frequency.as_str()
            ));
        }
        let meta = meta_parts.join(" · ");
        let pin_label = if task.pinned { "★" } else { "☆" };
        let check_label = if task.completed { "[x]" } else { "[ ]" };
        let title = if task.completed {
            format!("~{}~", task.content)
        } else if task.pinned {
            format!("{} ★", task.content)
        } else {
            task.content.clone()
        };
        let select_label = if self.state.is_selected(&task.id) { "◉" } else { "○" };
        let children = self.state.subtasks(&task.id).unwrap_or_default();
        let has_children = !children.is_empty();
        let expanded = self.state.is_expanded(&task.id);
        let mut row = widget::row::with_capacity(10);
        if has_children {
            row = row.push(
                widget::button::text(if expanded { "▾" } else { "▸" })
                    .on_press(Message::ToggleExpanded(task.id.clone())),
            );
        }
        row = row
            .push(
                widget::button::text(select_label)
                    .on_press(Message::ToggleSelected(task.id.clone())),
            )
            .push(widget::button::text(check_label).on_press(Message::ToggleTask(task.id.clone())))
            .push(
                widget::column::with_capacity(2)
                    .push(widget::text::body(title))
                    .push(widget::text::caption(meta))
                    .width(Length::Fill),
            )
            .push(widget::button::text("↑").on_press(Message::MoveTask(task.id.clone(), -1)))
            .push(widget::button::text("↓").on_press(Message::MoveTask(task.id.clone(), 1)))
            .push(widget::button::text(pin_label).on_press(Message::TogglePin(task.id.clone())))
            .push(
                widget::button::text(self.state.tr("Edit"))
                    .on_press(Message::EditTask(task.id.clone())),
            )
            .push(widget::button::destructive("×").on_press(Message::DeleteTask(task.id.clone())))
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);
        let card = widget::container(row).padding(8).width(Length::Fill);

        let mut block = widget::column::with_capacity(2).push(card);
        if expanded {
            for child in &children {
                let child_check = if child.completed { "[x]" } else { "[ ]" };
                block = block.push(
                    widget::container(
                        widget::row::with_capacity(4)
                            .push(widget::space::horizontal().width(Length::Fixed(32.0)))
                            .push(
                                widget::button::text(child_check)
                                    .on_press(Message::ToggleTask(child.id.clone())),
                            )
                            .push(widget::text::body(child.content.clone()).width(Length::Fill))
                            .push(
                                widget::button::destructive("×")
                                    .on_press(Message::DeleteTask(child.id.clone())),
                            )
                            .spacing(6)
                            .align_y(Alignment::Center)
                            .width(Length::Fill),
                    )
                    .padding(6)
                    .width(Length::Fill),
                );
            }
        }

        let source_id = task.id.clone();
        let target_id = task.id.clone();
        let source =
            widget::dnd_source(block).drag_content(move || TaskDragData(source_id.clone()));
        let content: Element<'a, Message> =
            widget::dnd_destination::dnd_destination_for_data::<TaskDragData, Message>(
                source,
                move |data, _action| Message::DropTask {
                    dragged: data.map(|data| data.0).unwrap_or_default(),
                    target: target_id.clone(),
                },
            )
            .into();
        let menu = vec![
            menu::Tree::new(menu_button(
                self.state.tr(if task.completed { "Mark active" } else { "Complete" }),
                Message::ToggleTask(task.id.clone()),
            )),
            menu::Tree::new(menu_button(self.state.tr("Edit"), Message::EditTask(task.id.clone()))),
            menu::Tree::new(menu_button(
                self.state.tr(if task.pinned { "Unpin" } else { "Pin" }),
                Message::TogglePin(task.id.clone()),
            )),
            menu::Tree::new(menu_button(
                self.state.tr("Move up"),
                Message::MoveTask(task.id.clone(), -1),
            )),
            menu::Tree::new(menu_button(
                self.state.tr("Move down"),
                Message::MoveTask(task.id.clone(), 1),
            )),
            menu::Tree::new(menu_button(
                self.state.tr("Delete"),
                Message::DeleteTask(task.id.clone()),
            )),
        ];
        widget::context_menu(content, Some(menu)).into()
    }

    fn transfer_dialog(&self) -> Element<'_, Message> {
        let controls = widget::row::with_capacity(2)
            .push(
                widget::text_input::text_input(
                    "Path (.json, .csv, .ics)",
                    &self.state.transfer_path,
                )
                .on_input(Message::TransferPath)
                .width(Length::Fill),
            )
            .push(
                widget::button::standard(self.state.transfer_format.as_str().to_uppercase())
                    .on_press(Message::TransferFormatCycle),
            )
            .spacing(8)
            .width(Length::Fill);
        let title = match self.state.transfer_intent {
            TransferIntent::Both => self.state.tr("Import/Export"),
            TransferIntent::Import => self.state.tr("Import"),
            TransferIntent::Export => self.state.tr("Export"),
        };
        let dialog = widget::dialog()
            .title(title)
            .body(self.state.tr("Choose a path, format, and action."))
            .control(controls)
            .tertiary_action(
                widget::button::standard(self.state.tr("Cancel"))
                    .on_press(Message::ToggleTransferForm),
            );
        match self.state.transfer_intent {
            TransferIntent::Import => dialog
                .primary_action(
                    widget::button::suggested(self.state.tr("Import")).on_press(Message::RunImport),
                )
                .into(),
            TransferIntent::Export => dialog
                .primary_action(
                    widget::button::suggested(self.state.tr("Export")).on_press(Message::RunExport),
                )
                .into(),
            TransferIntent::Both => dialog
                .secondary_action(
                    widget::button::standard(self.state.tr("Import")).on_press(Message::RunImport),
                )
                .primary_action(
                    widget::button::suggested(self.state.tr("Export")).on_press(Message::RunExport),
                )
                .into(),
        }
    }

    fn completed_manager_dialog(&self) -> Element<'_, Message> {
        let tasks = self.state.completed_tasks().unwrap_or_default();
        let mut list = widget::column::with_capacity(tasks.len() + 1).push(
            widget::button::destructive(self.state.tr("Clear Completed"))
                .on_press(Message::ClearCompletedTasks),
        );
        if tasks.is_empty() {
            list = list.push(widget::text::caption(self.state.tr("No completed tasks")));
        }
        for task in tasks {
            list = list.push(
                widget::row::with_capacity(3)
                    .push(widget::text::body(task.content).width(Length::Fill))
                    .push(
                        widget::button::standard(self.state.tr("Restore"))
                            .on_press(Message::RestoreTask(task.id.clone())),
                    )
                    .push(
                        widget::button::destructive("×")
                            .on_press(Message::DeleteCompletedTask(task.id.clone())),
                    )
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        widget::dialog()
            .title(self.state.tr("Completed Tasks"))
            .control(list.spacing(6).width(Length::Fill))
            .tertiary_action(
                widget::button::standard(self.state.tr("Close"))
                    .on_press(Message::ToggleCompletedManager),
            )
            .into()
    }

    fn project_manager_dialog(&self) -> Element<'_, Message> {
        let mut list = widget::column::with_capacity(self.state.projects.len() + 1);
        let projects: Vec<_> =
            self.state.projects.iter().filter(|project| !project.is_inbox).collect();
        if projects.is_empty() {
            list = list.push(widget::text::caption(self.state.tr("No projects")));
        }
        for project in projects {
            let favorite = if project.is_favorite { "★" } else { "☆" };
            let archive = if project.is_archived {
                self.state.tr("Unarchive")
            } else {
                self.state.tr("Archive")
            };
            let name = if project.emoji.trim().is_empty() {
                project.name.clone()
            } else {
                format!("{} {}", project.emoji, project.name)
            };
            list = list.push(
                widget::row::with_capacity(8)
                    .push(widget::text::body(name).width(Length::Fill))
                    .push(
                        widget::button::text("↑")
                            .on_press(Message::MoveProject(project.id.clone(), -1)),
                    )
                    .push(
                        widget::button::text("↓")
                            .on_press(Message::MoveProject(project.id.clone(), 1)),
                    )
                    .push(
                        widget::button::text(favorite)
                            .on_press(Message::ToggleProjectFavorite(project.id.clone())),
                    )
                    .push(
                        widget::button::standard(archive)
                            .on_press(Message::ToggleProjectArchived(project.id.clone())),
                    )
                    .push(
                        widget::button::text(self.state.tr("Edit"))
                            .on_press(Message::EditProject(project.id.clone())),
                    )
                    .push(
                        widget::button::destructive("×")
                            .on_press(Message::DeleteProject(project.id.clone())),
                    )
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        let controls = widget::column::with_capacity(2)
            .push(
                widget::button::suggested(self.state.tr("New Project"))
                    .on_press(Message::ToggleProjectForm),
            )
            .push(list.spacing(6).width(Length::Fill))
            .spacing(8)
            .width(Length::Fill);
        widget::dialog()
            .title(self.state.tr("Manage Projects"))
            .control(controls)
            .tertiary_action(
                widget::button::standard(self.state.tr("Close"))
                    .on_press(Message::ToggleProjectManager),
            )
            .into()
    }

    fn label_manager_dialog(&self) -> Element<'_, Message> {
        let mut list = widget::column::with_capacity(self.state.labels.len() + 1);
        if self.state.labels.is_empty() {
            list = list.push(widget::text::caption(self.state.tr("No labels")));
        }
        for label in &self.state.labels {
            let favorite = if label.is_favorite { "★" } else { "☆" };
            list = list.push(
                widget::row::with_capacity(7)
                    .push(
                        widget::text::body(format!("{} {}", label.name, label.color))
                            .width(Length::Fill),
                    )
                    .push(
                        widget::button::text("↑")
                            .on_press(Message::MoveLabel(label.id.clone(), -1)),
                    )
                    .push(
                        widget::button::text("↓").on_press(Message::MoveLabel(label.id.clone(), 1)),
                    )
                    .push(
                        widget::button::text(favorite)
                            .on_press(Message::ToggleLabelFavorite(label.id.clone())),
                    )
                    .push(
                        widget::button::text(self.state.tr("Edit"))
                            .on_press(Message::EditLabel(label.id.clone())),
                    )
                    .push(
                        widget::button::destructive("×")
                            .on_press(Message::DeleteLabel(label.id.clone())),
                    )
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        let controls = widget::column::with_capacity(2)
            .push(
                widget::button::suggested(self.state.tr("New Label"))
                    .on_press(Message::ToggleLabelForm),
            )
            .push(list.spacing(6).width(Length::Fill))
            .spacing(8)
            .width(Length::Fill);
        widget::dialog()
            .title(self.state.tr("Manage Labels"))
            .control(controls)
            .tertiary_action(
                widget::button::standard(self.state.tr("Close"))
                    .on_press(Message::ToggleLabelManager),
            )
            .into()
    }

    fn project_dialog(&self) -> Element<'_, Message> {
        let editing = self.state.editing_project_id.is_some();
        let row1 = widget::row::with_capacity(3)
            .push(
                widget::text_input::text_input("Name", &self.state.new_project_name)
                    .on_input(Message::NewProjectName)
                    .width(Length::Fill),
            )
            .push(
                widget::text_input::text_input("Color", &self.state.new_project_color)
                    .on_input(Message::NewProjectColor)
                    .width(Length::Fixed(110.0)),
            )
            .push(
                widget::text_input::text_input("Emoji", &self.state.new_project_emoji)
                    .on_input(Message::NewProjectEmoji)
                    .width(Length::Fixed(75.0)),
            )
            .spacing(8)
            .width(Length::Fill);
        let row2 = widget::row::with_capacity(2)
            .push(
                widget::text_input::text_input(
                    self.state.tr("Description"),
                    &self.state.new_project_description,
                )
                .on_input(Message::NewProjectDescription)
                .width(Length::Fill),
            )
            .push(
                widget::text_input::text_input(
                    self.state.tr("Parent project"),
                    &self.state.new_project_parent,
                )
                .on_input(Message::NewProjectParent)
                .width(Length::Fixed(160.0)),
            )
            .spacing(8)
            .width(Length::Fill);
        let row3 = widget::row::with_capacity(4)
            .push(
                widget::checkbox(self.state.new_project_board)
                    .label(self.state.tr("Board"))
                    .on_toggle(Message::NewProjectBoard),
            )
            .push(
                widget::checkbox(self.state.new_project_favorite)
                    .label(self.state.tr("Favorite"))
                    .on_toggle(Message::NewProjectFavorite),
            )
            .push(
                widget::checkbox(self.state.new_project_archived)
                    .label(self.state.tr("Archived"))
                    .on_toggle(Message::NewProjectArchived),
            )
            .push(
                widget::checkbox(self.state.new_project_show_completed)
                    .label(self.state.tr("Show completed"))
                    .on_toggle(Message::NewProjectShowCompleted),
            )
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::Fill);
        let row4 = widget::row::with_capacity(2)
            .push(
                widget::button::standard(format!(
                    "{}: {}",
                    self.state.tr("Sort by"),
                    self.state.new_project_sorted_by.as_str()
                ))
                .on_press(Message::NewProjectSortedCycle),
            )
            .spacing(8)
            .width(Length::Fill);
        let controls = widget::column::with_capacity(4)
            .push(row1)
            .push(row2)
            .push(row3)
            .push(row4)
            .spacing(8)
            .width(Length::Fill);
        widget::dialog()
            .title(if editing {
                self.state.tr("Edit Project")
            } else {
                self.state.tr("New Project")
            })
            .control(controls)
            .tertiary_action(
                widget::button::standard(self.state.tr("Cancel")).on_press(Message::CancelProject),
            )
            .primary_action(
                widget::button::suggested(if editing {
                    self.state.tr("Save")
                } else {
                    self.state.tr("Create")
                })
                .on_press(Message::SaveProject),
            )
            .into()
    }

    fn section_dialog(&self) -> Element<'_, Message> {
        let mut list = widget::column::with_capacity(self.state.sections.len() + 2).push(
            widget::row::with_capacity(2)
                .push(
                    widget::text_input::text_input(
                        self.state.tr("New section"),
                        &self.state.new_section_name,
                    )
                    .on_input(Message::NewSectionName)
                    .on_submit(|_| Message::AddSection)
                    .width(Length::Fill),
                )
                .push(widget::button::suggested(self.state.tr("Add")).on_press(Message::AddSection))
                .spacing(8)
                .width(Length::Fill),
        );
        if self.state.sections.is_empty() {
            list = list.push(widget::text::caption(self.state.tr("No sections")));
        }
        for section in &self.state.sections {
            let collapse_label = if section.collapsed { "+" } else { "−" };
            let archive_label = if section.archived {
                self.state.tr("Unarchive")
            } else {
                self.state.tr("Archive")
            };
            list = list.push(
                widget::row::with_capacity(6)
                    .push(widget::text::body(section.name.clone()).width(Length::Fill))
                    .push(
                        widget::button::text("↑")
                            .on_press(Message::MoveSection(section.id.clone(), -1)),
                    )
                    .push(
                        widget::button::text("↓")
                            .on_press(Message::MoveSection(section.id.clone(), 1)),
                    )
                    .push(
                        widget::button::text(collapse_label)
                            .on_press(Message::ToggleSectionCollapsed(section.id.clone())),
                    )
                    .push(
                        widget::button::standard(archive_label)
                            .on_press(Message::ToggleSectionArchived(section.id.clone())),
                    )
                    .push(
                        widget::button::destructive("×")
                            .on_press(Message::DeleteSection(section.id.clone())),
                    )
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        widget::dialog()
            .title(self.state.tr("Sections"))
            .control(list.spacing(6).width(Length::Fill))
            .tertiary_action(
                widget::button::standard(self.state.tr("Close"))
                    .on_press(Message::ToggleSectionForm),
            )
            .into()
    }

    fn label_dialog(&self) -> Element<'_, Message> {
        let editing = self.state.editing_label_id.is_some();
        let controls = widget::column::with_capacity(2)
            .push(
                widget::row::with_capacity(2)
                    .push(
                        widget::text_input::text_input("Name", &self.state.new_label_name)
                            .on_input(Message::NewLabelName)
                            .width(Length::Fill),
                    )
                    .push(
                        widget::text_input::text_input("Color", &self.state.new_label_color)
                            .on_input(Message::NewLabelColor)
                            .width(Length::Fixed(120.0)),
                    )
                    .spacing(8)
                    .width(Length::Fill),
            )
            .push(
                widget::checkbox(self.state.new_label_favorite)
                    .label(self.state.tr("Favorite"))
                    .on_toggle(Message::NewLabelFavorite),
            )
            .spacing(8)
            .width(Length::Fill);
        widget::dialog()
            .title(if editing { self.state.tr("Edit Label") } else { self.state.tr("New Label") })
            .control(controls)
            .tertiary_action(
                widget::button::standard(self.state.tr("Cancel")).on_press(Message::CancelLabel),
            )
            .primary_action(
                widget::button::suggested(if editing {
                    self.state.tr("Save")
                } else {
                    self.state.tr("Create")
                })
                .on_press(Message::SaveLabel),
            )
            .into()
    }

    fn editor_panel<'a>(&'a self) -> Element<'a, Message> {
        let Some(editor) = &self.state.editor else {
            return widget::text::body("").into();
        };
        let heading = if editor.id.is_some() {
            self.state.tr("Edit Task")
        } else {
            self.state.tr("Add Task")
        };
        let recurrence_label = match editor.recurrence {
            None => self.state.tr("None"),
            Some(freq) => freq.as_str().to_string(),
        };
        let priority_label = format!("{}: {}", self.state.tr("Priority"), editor.priority.as_str());
        let recurrence_text = format!("{}: {}", self.state.tr("Recurrence"), recurrence_label);

        let row1 = widget::row::with_capacity(1)
            .push(
                widget::text_input::text_input(self.state.tr("Task"), &editor.content)
                    .on_input(Message::EditorContent)
                    .width(Length::Fill),
            )
            .spacing(8)
            .width(Length::Fill);

        let mut notes_editor = widget::column::with_capacity(8).push(
            widget::row::with_capacity(3)
                .push(widget::text::body(self.state.tr("Notes")).width(Length::Fill))
                .push(
                    widget::button::text(if self.state.markdown_preview {
                        self.state.tr("Edit")
                    } else {
                        self.state.tr("Preview")
                    })
                    .on_press(Message::ToggleMarkdownPreview),
                )
                .push(widget::text::caption(self.state.tr("Markdown supported")))
                .spacing(8)
                .align_y(Alignment::Center)
                .width(Length::Fill),
        );
        if self.state.markdown_preview {
            let blocks = parse_markdown(&editor.description);
            if blocks.is_empty() {
                notes_editor = notes_editor.push(widget::text::caption(self.state.tr("No notes")));
            } else {
                for block in blocks {
                    notes_editor = match block {
                        MarkdownBlock::Heading(text) => {
                            notes_editor.push(widget::text::heading(text))
                        }
                        MarkdownBlock::Bullet(text) => notes_editor.push(
                            widget::row::with_capacity(2)
                                .push(widget::text::body("•"))
                                .push(widget::text::body(text).width(Length::Fill))
                                .spacing(6)
                                .width(Length::Fill),
                        ),
                        MarkdownBlock::Paragraph(text) => {
                            notes_editor.push(widget::text::body(text))
                        }
                    };
                }
            }
        } else {
            notes_editor = notes_editor.push(
                widget::text_editor::text_editor(&self.description_content)
                    .placeholder(self.state.tr("Write notes in Markdown"))
                    .on_action(Message::EditorDescriptionAction)
                    .height(Length::Fixed(120.0)),
            );
        }
        let notes_editor = notes_editor.spacing(4).width(Length::Fill);

        let row2 = widget::row::with_capacity(6)
            .push(
                widget::text_input::text_input(self.state.tr("Due"), &editor.due_input)
                    .on_input(Message::EditorDue)
                    .width(Length::Fill),
            )
            .push(
                widget::text_input::text_input("Deadline", &editor.deadline_input)
                    .on_input(Message::EditorDeadline)
                    .width(Length::Fill),
            )
            .push(widget::button::standard(priority_label).on_press(Message::EditorPriority))
            .push(widget::button::standard(recurrence_text).on_press(Message::EditorRecurrence))
            .push(widget::button::standard("−").on_press(Message::EditorIntervalDelta(-1)))
            .push(widget::text::body(format!("Every {}", editor.recurrence_interval)))
            .push(widget::button::standard("+").on_press(Message::EditorIntervalDelta(1)))
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let due_quick = widget::row::with_capacity(4)
            .push(widget::button::text(self.state.tr("Today")).on_press(Message::EditorDueDays(0)))
            .push(
                widget::button::text(self.state.tr("Tomorrow")).on_press(Message::EditorDueDays(1)),
            )
            .push(
                widget::button::text(self.state.tr("Next week"))
                    .on_press(Message::EditorDueDays(7)),
            )
            .push(
                widget::button::text(self.state.tr("Clear due date"))
                    .on_press(Message::EditorClearDue),
            )
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let recurrence_details = widget::row::with_capacity(2)
            .push(
                widget::text_input::text_input(
                    self.state.tr("Weekdays (mo,we,fr)"),
                    &editor.recurrence_weekdays_input,
                )
                .on_input(Message::EditorRecurrenceWeekdays)
                .width(Length::Fill),
            )
            .push(
                widget::text_input::text_input(
                    self.state.tr("Repeat until (YYYY-MM-DD)"),
                    &editor.recurrence_until_input,
                )
                .on_input(Message::EditorRecurrenceUntil)
                .width(Length::Fill),
            )
            .spacing(8)
            .width(Length::Fill);

        let row3 = widget::row::with_capacity(4)
            .push(
                widget::text_input::text_input(self.state.tr("Project"), &editor.project_name)
                    .on_input(Message::EditorProject)
                    .width(Length::Fill),
            )
            .push(
                widget::text_input::text_input(self.state.tr("Section"), &editor.section_name)
                    .on_input(Message::EditorSection)
                    .width(Length::Fill),
            )
            .push(
                widget::text_input::text_input(self.state.tr("Labels"), &editor.labels_input)
                    .on_input(Message::EditorLabels)
                    .width(Length::Fill),
            )
            .spacing(8)
            .width(Length::Fill);

        let row4 = widget::row::with_capacity(4)
            .push(
                widget::checkbox(editor.pinned)
                    .label(self.state.tr("Pinned"))
                    .on_toggle(Message::EditorPinned),
            )
            .push(widget::space::horizontal())
            .push(widget::button::suggested(self.state.tr("Save")).on_press(Message::SaveEditor))
            .push(widget::button::standard(self.state.tr("Cancel")).on_press(Message::CancelEditor))
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill);

        let mut panel = widget::column::with_capacity(10)
            .push(widget::text::heading(heading))
            .push(row1)
            .push(notes_editor)
            .push(row2)
            .push(due_quick)
            .push(recurrence_details)
            .push(row3)
            .push(row4);

        if editor.id.is_some() {
            panel = panel.push(self.editor_subtasks_section());
            panel = panel.push(self.editor_attachments_section());
            panel = panel.push(self.editor_reminders_section());
        } else {
            panel = panel.push(widget::text::caption(
                self.state.tr("Save the task to add subtasks and attachments"),
            ));
        }

        let panel = panel.spacing(8).width(Length::Fill);
        widget::container(panel).padding(12).width(Length::Fill).into()
    }

    fn editor_subtasks_section<'a>(&'a self) -> Element<'a, Message> {
        let mut column = widget::column::with_capacity(3 + self.state.subtasks.len())
            .push(widget::text::heading(self.state.tr("Subtasks")));
        for subtask in &self.state.subtasks {
            let check_label = if subtask.completed { "[x]" } else { "[ ]" };
            column = column.push(
                widget::row::with_capacity(3)
                    .push(
                        widget::button::text(check_label)
                            .on_press(Message::ToggleSubtask(subtask.id.clone())),
                    )
                    .push(widget::text::body(subtask.content.clone()).width(Length::Fill))
                    .push(
                        widget::button::destructive("×")
                            .on_press(Message::DeleteSubtask(subtask.id.clone())),
                    )
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        column = column.push(
            widget::row::with_capacity(2)
                .push(
                    widget::text_input::text_input(
                        self.state.tr("Add Subtask"),
                        &self.state.subtask_input,
                    )
                    .on_input(Message::SubtaskInput)
                    .on_submit(|_| Message::AddSubtask)
                    .width(Length::Fill),
                )
                .push(widget::button::standard(self.state.tr("Add")).on_press(Message::AddSubtask))
                .spacing(8)
                .width(Length::Fill),
        );
        column.spacing(6).width(Length::Fill).into()
    }

    fn editor_attachments_section<'a>(&'a self) -> Element<'a, Message> {
        let mut column = widget::column::with_capacity(3 + self.state.attachments.len())
            .push(widget::text::heading(self.state.tr("Attachments")));
        for attachment in &self.state.attachments {
            column = column.push(
                widget::row::with_capacity(4)
                    .push(
                        widget::text::body(format!(
                            "{} ({}, {} bytes)",
                            attachment.file_name, attachment.file_type, attachment.file_size
                        ))
                        .width(Length::Fill),
                    )
                    .push(
                        widget::button::text(self.state.tr("Open"))
                            .on_press(Message::OpenAttachment(attachment.file_path.clone())),
                    )
                    .push(
                        widget::button::destructive("×")
                            .on_press(Message::DeleteAttachment(attachment.id.clone())),
                    )
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        column = column.push(
            widget::row::with_capacity(3)
                .push(
                    widget::text_input::text_input(
                        self.state.tr("Attachment path"),
                        &self.state.attachment_input,
                    )
                    .on_input(Message::AttachmentInput)
                    .on_submit(|_| Message::AddAttachment)
                    .width(Length::Fill),
                )
                .push(
                    widget::button::standard(self.state.tr("Choose File..."))
                        .on_press(Message::PickAttachment),
                )
                .push(
                    widget::button::standard(self.state.tr("Add")).on_press(Message::AddAttachment),
                )
                .spacing(8)
                .width(Length::Fill),
        );
        column.spacing(6).width(Length::Fill).into()
    }

    fn editor_reminders_section<'a>(&'a self) -> Element<'a, Message> {
        let mut column = widget::column::with_capacity(3 + self.state.reminders.len())
            .push(widget::text::heading(self.state.tr("Reminders")));
        for reminder in &self.state.reminders {
            let description = if let Some(at) = reminder.remind_at {
                at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
            } else if let Some(offset) = reminder.offset_minutes {
                format!("{offset} min")
            } else {
                String::new()
            };
            column = column.push(
                widget::row::with_capacity(3)
                    .push(widget::text::body(description).width(Length::Fill))
                    .push(
                        widget::button::destructive("×")
                            .on_press(Message::DeleteReminder(reminder.id.clone())),
                    )
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            );
        }
        column = column.push(
            widget::row::with_capacity(3)
                .push(
                    widget::text_input::text_input(
                        self.state.tr("Reminder time (RFC 3339 or YYYY-MM-DD)"),
                        &self.state.reminder_at_input,
                    )
                    .on_input(Message::ReminderAt)
                    .width(Length::Fill),
                )
                .push(
                    widget::text_input::text_input(
                        self.state.tr("Offset minutes"),
                        &self.state.reminder_offset_input,
                    )
                    .on_input(Message::ReminderOffset)
                    .width(Length::Fixed(120.0)),
                )
                .push(widget::button::standard(self.state.tr("Add")).on_press(Message::AddReminder))
                .spacing(8)
                .width(Length::Fill),
        );
        column.spacing(6).width(Length::Fill).into()
    }
}

fn main() -> cosmic::iced::Result {
    let settings = Settings::default().size(Size::new(1180.0, 780.0));
    cosmic::app::run::<App>(settings, ())
}
