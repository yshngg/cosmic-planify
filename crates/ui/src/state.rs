use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use cosmic_planify_core::i18n::Translator;
use cosmic_planify_core::quick_add::parse_quick_add;
use cosmic_planify_core::{
    Attachment, Error, ImportReport, Label, NewProject, NewTask, Priority, Project, ProjectSort,
    ProjectViewStyle, Recurrence, RecurrenceFrequency, Reminder, Result, Section, Store, Task,
    TaskCounts, TaskFilter, TaskSort, TaskView,
};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransferIntent {
    #[default]
    Both,
    Import,
    Export,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferFormat {
    Json,
    Csv,
    Ics,
}

impl TransferFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Ics => "ics",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Json => Self::Csv,
            Self::Csv => Self::Ics,
            Self::Ics => Self::Json,
        }
    }

    pub fn from_path(path: &str) -> Option<Self> {
        match Path::new(path)
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .as_deref()
        {
            Some("json") => Some(Self::Json),
            Some("csv") => Some(Self::Csv),
            Some("ics") => Some(Self::Ics),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Inbox,
    Today,
    Upcoming,
    Completed,
    Project(String),
    Label(String),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartView {
    Inbox,
    Today,
    Upcoming,
    Completed,
}

impl StartView {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Today => "today",
            Self::Upcoming => "upcoming",
            Self::Completed => "completed",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value {
            "today" => Self::Today,
            "upcoming" => Self::Upcoming,
            "completed" => Self::Completed,
            _ => Self::Inbox,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Inbox => Self::Today,
            Self::Today => Self::Upcoming,
            Self::Upcoming => Self::Completed,
            Self::Completed => Self::Inbox,
        }
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Self::Inbox => "Inbox",
            Self::Today => "Today",
            Self::Upcoming => "Scheduled",
            Self::Completed => "Completed Tasks",
        }
    }

    pub fn to_view(self) -> View {
        match self {
            Self::Inbox => View::Inbox,
            Self::Today => View::Today,
            Self::Upcoming => View::Upcoming,
            Self::Completed => View::Completed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleGroup {
    Overdue,
    Today,
    Tomorrow,
    ThisWeek,
    Later,
}

impl ScheduleGroup {
    pub fn title_key(self) -> &'static str {
        match self {
            Self::Overdue => "Overdue",
            Self::Today => "Today",
            Self::Tomorrow => "Tomorrow",
            Self::ThisWeek => "This Week",
            Self::Later => "Later",
        }
    }
}

pub fn schedule_group_for(task: &Task, now: DateTime<Utc>) -> ScheduleGroup {
    let today = now.date_naive();
    match task.due_date.map(|due| due.date_naive()) {
        Some(date) if date < today => ScheduleGroup::Overdue,
        Some(date) if date == today => ScheduleGroup::Today,
        Some(date) if date == today + Duration::days(1) => ScheduleGroup::Tomorrow,
        Some(date) if date <= today + Duration::days(7) => ScheduleGroup::ThisWeek,
        _ => ScheduleGroup::Later,
    }
}

impl View {
    pub fn to_filter(&self, search: &str) -> TaskFilter {
        let mut filter = TaskFilter {
            sort_by: TaskSort::Manual,
            search: if search.trim().is_empty() { None } else { Some(search.to_string()) },
            ..Default::default()
        };
        match self {
            View::Inbox => filter.view = TaskView::Inbox,
            View::Today => filter.view = TaskView::Today,
            View::Upcoming => filter.view = TaskView::Upcoming,
            View::Completed => filter.view = TaskView::Completed,
            View::Project(id) => {
                filter.view = TaskView::Project;
                filter.project_id = Some(id.clone());
            }
            View::Label(id) => {
                filter.view = TaskView::Label;
                filter.label_id = Some(id.clone());
            }
            View::Settings => filter.view = TaskView::All,
        }
        filter
    }

    pub fn title_key(&self) -> &'static str {
        match self {
            View::Inbox => "Inbox",
            View::Today => "Today",
            View::Upcoming => "Scheduled",
            View::Completed => "Completed Tasks",
            View::Project(_) => "Project",
            View::Label(_) => "Labels",
            View::Settings => "Settings",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEditor {
    pub id: Option<String>,
    pub content: String,
    pub description: String,
    pub priority: Priority,
    pub due_input: String,
    pub deadline_input: String,
    pub project_name: String,
    pub section_name: String,
    pub labels_input: String,
    pub pinned: bool,
    pub recurrence: Option<RecurrenceFrequency>,
    pub recurrence_interval: u32,
    pub recurrence_weekdays_input: String,
    pub recurrence_until_input: String,
}

impl TaskEditor {
    pub fn new(project_name: String) -> Self {
        Self {
            id: None,
            content: String::new(),
            description: String::new(),
            priority: Priority::None,
            due_input: String::new(),
            deadline_input: String::new(),
            project_name,
            section_name: String::new(),
            labels_input: String::new(),
            pinned: false,
            recurrence: None,
            recurrence_interval: 1,
            recurrence_weekdays_input: String::new(),
            recurrence_until_input: String::new(),
        }
    }

    pub fn from_task(task: &Task, projects: &[Project], labels: &[Label]) -> Self {
        let project_name = projects
            .iter()
            .find(|p| p.id == task.project_id)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let labels_input = task
            .labels
            .iter()
            .filter_map(|id| labels.iter().find(|l| &l.id == id).map(|l| l.name.clone()))
            .collect::<Vec<_>>()
            .join(", ");
        Self {
            id: Some(task.id.clone()),
            content: task.content.clone(),
            description: task.description.clone(),
            priority: task.priority,
            due_input: task
                .due_date
                .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
                .unwrap_or_default(),
            deadline_input: task
                .deadline
                .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
                .unwrap_or_default(),
            project_name,
            section_name: String::new(),
            labels_input,
            pinned: task.pinned,
            recurrence: task.recurrence.as_ref().map(|r| r.frequency),
            recurrence_interval: task.recurrence.as_ref().map(|r| r.interval).unwrap_or(1),
            recurrence_weekdays_input: task
                .recurrence
                .as_ref()
                .map(|r| r.weekdays.iter().map(u8::to_string).collect::<Vec<_>>().join(","))
                .unwrap_or_default(),
            recurrence_until_input: task
                .recurrence
                .as_ref()
                .and_then(|r| r.end_date)
                .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
                .unwrap_or_default(),
        }
    }
}

pub struct AppState {
    pub store: Store,
    pub translator: Translator,
    pub view: View,
    pub search: String,
    pub projects: Vec<Project>,
    pub labels: Vec<Label>,
    pub sections: Vec<Section>,
    pub tasks: Vec<Task>,
    pub counts: TaskCounts,
    pub editor: Option<TaskEditor>,
    pub error: Option<String>,
    pub new_project_name: String,
    pub new_project_color: String,
    pub new_project_board: bool,
    pub new_project_emoji: String,
    pub new_project_description: String,
    pub new_project_favorite: bool,
    pub new_project_archived: bool,
    pub new_project_show_completed: bool,
    pub new_project_sorted_by: ProjectSort,
    pub new_project_parent: String,
    pub editing_project_id: Option<String>,
    pub show_project_form: bool,
    pub show_section_form: bool,
    pub new_section_name: String,
    pub new_label_name: String,
    pub new_label_color: String,
    pub new_label_favorite: bool,
    pub editing_label_id: Option<String>,
    pub show_label_form: bool,
    pub subtasks: Vec<Task>,
    pub attachments: Vec<Attachment>,
    pub subtask_input: String,
    pub attachment_input: String,
    pub selected_ids: BTreeSet<String>,
    pub show_transfer_form: bool,
    pub transfer_path: String,
    pub transfer_format: TransferFormat,
    pub transfer_intent: TransferIntent,
    notifications_enabled: bool,
    pub reminders: Vec<Reminder>,
    pub reminder_at_input: String,
    pub reminder_offset_input: String,
    pub expanded_tasks: BTreeSet<String>,
    pub calendar_date: Option<NaiveDate>,
    pub show_project_manager: bool,
    pub show_label_manager: bool,
    pub show_completed_manager: bool,
    pub markdown_preview: bool,
    start_view: StartView,
}

impl AppState {
    pub fn new(store: Store, translator: Translator) -> Result<Self> {
        let start_view = StartView::parse(
            &store.get_setting("start-view")?.unwrap_or_else(|| "inbox".to_string()),
        );
        let mut state = Self {
            store,
            translator,
            view: start_view.to_view(),
            search: String::new(),
            projects: Vec::new(),
            labels: Vec::new(),
            sections: Vec::new(),
            tasks: Vec::new(),
            counts: TaskCounts::default(),
            editor: None,
            error: None,
            new_project_name: String::new(),
            new_project_color: "#3584e4".to_string(),
            new_project_board: false,
            new_project_emoji: String::new(),
            new_project_description: String::new(),
            new_project_favorite: false,
            new_project_archived: false,
            new_project_show_completed: false,
            new_project_sorted_by: ProjectSort::Manual,
            new_project_parent: String::new(),
            editing_project_id: None,
            show_project_form: false,
            show_section_form: false,
            new_section_name: String::new(),
            new_label_name: String::new(),
            new_label_color: "#3584e4".to_string(),
            new_label_favorite: false,
            editing_label_id: None,
            show_label_form: false,
            subtasks: Vec::new(),
            attachments: Vec::new(),
            subtask_input: String::new(),
            attachment_input: String::new(),
            selected_ids: BTreeSet::new(),
            show_transfer_form: false,
            transfer_path: String::new(),
            transfer_format: TransferFormat::Json,
            transfer_intent: TransferIntent::Both,
            notifications_enabled: true,
            reminders: Vec::new(),
            reminder_at_input: String::new(),
            reminder_offset_input: String::new(),
            expanded_tasks: BTreeSet::new(),
            calendar_date: None,
            show_project_manager: false,
            show_label_manager: false,
            show_completed_manager: false,
            markdown_preview: false,
            start_view,
        };
        state.notifications_enabled = state
            .store
            .get_setting("notifications-enabled")?
            .map(|value| value != "false")
            .unwrap_or(true);
        state.refresh()?;
        Ok(state)
    }

    pub fn tr(&self, key: &str) -> String {
        self.translator.tr(key).to_string()
    }

    pub fn refresh(&mut self) -> Result<()> {
        self.projects = self.store.list_projects()?;
        self.labels = self.store.list_labels()?;
        // If the currently selected project/label vanished, fall back to Inbox.
        match &self.view {
            View::Project(id) if !self.projects.iter().any(|p| &p.id == id) => {
                self.view = View::Inbox;
            }
            View::Label(id) if !self.labels.iter().any(|l| &l.id == id) => {
                self.view = View::Inbox;
            }
            _ => {}
        }
        self.tasks = match &self.view {
            View::Settings => Vec::new(),
            View::Project(id) => {
                let mut filter = self.view.to_filter(&self.search);
                if let Some(project) = self.projects.iter().find(|p| &p.id == id) {
                    filter.include_completed = project.show_completed;
                    filter.sort_by = match project.sorted_by {
                        ProjectSort::Manual => TaskSort::Manual,
                        ProjectSort::DueDate => TaskSort::DueDate,
                        ProjectSort::Priority => TaskSort::Priority,
                        ProjectSort::Created => TaskSort::Created,
                        ProjectSort::Alphabetical => TaskSort::Alphabetical,
                    };
                }
                self.store.list_tasks(&filter)?
            }
            _ => self.store.list_tasks(&self.view.to_filter(&self.search))?,
        };
        if matches!(self.view, View::Upcoming) {
            if let Some(date) = self.calendar_date {
                self.tasks.retain(|task| task.due_date.is_some_and(|due| due.date_naive() == date));
            }
        }
        self.sections = match &self.view {
            View::Project(id) => self.store.list_sections(id)?,
            _ => Vec::new(),
        };
        self.counts = self.store.task_counts(Utc::now())?;
        let visible: BTreeSet<&String> = self.tasks.iter().map(|t| &t.id).collect();
        self.selected_ids.retain(|id| visible.contains(id));
        Ok(())
    }

    pub fn current_project_is_board(&self) -> bool {
        match &self.view {
            View::Project(id) => self
                .projects
                .iter()
                .find(|p| &p.id == id)
                .is_some_and(|p| p.view_style == ProjectViewStyle::Board),
            _ => false,
        }
    }

    pub fn set_view(&mut self, view: View) -> Result<()> {
        self.view = view;
        self.selected_ids.clear();
        self.refresh()
    }

    pub fn set_search(&mut self, search: String) -> Result<()> {
        self.search = search;
        self.selected_ids.clear();
        self.refresh()
    }

    pub fn current_project_name(&self) -> String {
        match &self.view {
            View::Project(id) => self
                .projects
                .iter()
                .find(|p| &p.id == id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Inbox".to_string()),
            _ => "Inbox".to_string(),
        }
    }

    pub fn add_task(&mut self, content: &str) -> Result<Option<Task>> {
        let content = content.trim();
        if content.is_empty() {
            return Ok(None);
        }
        let mut new_task = NewTask { content: content.to_string(), ..Default::default() };
        match &self.view {
            View::Project(id) => new_task.project_id = Some(id.clone()),
            View::Label(id) => new_task.labels = vec![id.clone()],
            View::Today => {
                let today = Utc::now().date_naive();
                new_task.due_date = Some(today.and_hms_opt(9, 0, 0).unwrap().and_utc());
            }
            View::Upcoming => {
                let tomorrow = Utc::now().date_naive() + Duration::days(1);
                new_task.due_date = Some(tomorrow.and_hms_opt(9, 0, 0).unwrap().and_utc());
            }
            View::Inbox | View::Completed | View::Settings => {}
        }
        let task = self.store.create_task(new_task)?;
        self.refresh()?;
        Ok(Some(task))
    }

    pub fn add_task_quick(&mut self, input: &str) -> Result<Option<Task>> {
        let parsed = parse_quick_add(input, Utc::now());
        if parsed.content.trim().is_empty() {
            return Ok(None);
        }
        let mut new_task = NewTask {
            content: parsed.content,
            description: String::new(),
            priority: parsed.priority,
            due_date: parsed.due_date,
            deadline: None,
            pinned: false,
            labels: Vec::new(),
            recurrence: parsed.recurrence,
            ..Default::default()
        };
        if let Some(project_name) = parsed.project {
            let project = self.store.find_or_create_project_by_name(&project_name)?;
            new_task.project_id = Some(project.id);
        } else if let View::Project(id) = &self.view {
            new_task.project_id = Some(id.clone());
        }
        for label_name in parsed.labels {
            let label = self.store.find_or_create_label_by_name(&label_name)?;
            if !new_task.labels.contains(&label.id) {
                new_task.labels.push(label.id);
            }
        }
        if let View::Label(id) = &self.view {
            if !new_task.labels.contains(id) {
                new_task.labels.push(id.clone());
            }
        }
        if new_task.due_date.is_none() {
            match &self.view {
                View::Today => {
                    let today = Utc::now().date_naive();
                    new_task.due_date = Some(today.and_hms_opt(9, 0, 0).unwrap().and_utc());
                }
                View::Upcoming => {
                    let tomorrow = Utc::now().date_naive() + Duration::days(1);
                    new_task.due_date = Some(tomorrow.and_hms_opt(9, 0, 0).unwrap().and_utc());
                }
                _ => {}
            }
        }
        let task = self.store.create_task(new_task)?;
        self.refresh()?;
        Ok(Some(task))
    }

    pub fn scheduled_groups(&self, now: DateTime<Utc>) -> Vec<(ScheduleGroup, Vec<Task>)> {
        let order = [
            ScheduleGroup::Overdue,
            ScheduleGroup::Today,
            ScheduleGroup::Tomorrow,
            ScheduleGroup::ThisWeek,
            ScheduleGroup::Later,
        ];
        let mut groups: Vec<(ScheduleGroup, Vec<Task>)> =
            order.into_iter().map(|group| (group, Vec::new())).collect();
        for task in &self.tasks {
            if task.due_date.is_none() {
                continue;
            }
            let group = schedule_group_for(task, now);
            if let Some((_, tasks)) = groups.iter_mut().find(|(key, _)| *key == group) {
                tasks.push(task.clone());
            }
        }
        groups.into_iter().filter(|(_, tasks)| !tasks.is_empty()).collect()
    }

    pub fn completed_tasks(&self) -> Result<Vec<Task>> {
        self.store.list_tasks(&TaskFilter { view: TaskView::Completed, ..Default::default() })
    }

    pub fn restore_task(&mut self, id: &str) -> Result<()> {
        self.store.set_completed(id, false)?;
        self.refresh()
    }

    pub fn delete_completed_task(&mut self, id: &str) -> Result<()> {
        self.store.delete_task(id)?;
        self.refresh()
    }

    pub fn clear_completed_tasks(&mut self) -> Result<usize> {
        let completed = self.completed_tasks()?;
        let count = completed.len();
        for task in completed {
            self.store.delete_task(&task.id)?;
        }
        self.refresh()?;
        Ok(count)
    }

    pub fn toggle_markdown_preview(&mut self) {
        self.markdown_preview = !self.markdown_preview;
    }

    pub fn tasks_in_section(&self, section_id: Option<&str>) -> Vec<Task> {
        self.tasks.iter().filter(|task| task.section_id.as_deref() == section_id).cloned().collect()
    }

    pub fn start_view_key(&self) -> &'static str {
        self.start_view.as_str()
    }

    pub fn start_view_title_key(&self) -> &'static str {
        self.start_view.title_key()
    }

    pub fn cycle_start_view(&mut self) -> Result<()> {
        self.start_view = self.start_view.next();
        self.store.set_setting("start-view", self.start_view.as_str())?;
        self.selected_ids.clear();
        self.view = self.start_view.to_view();
        self.calendar_date = None;
        self.refresh()
    }

    pub fn set_editor_due_days(&mut self, days: i64) -> Result<()> {
        let editor = self
            .editor
            .as_mut()
            .ok_or_else(|| Error::InvalidValue("no task editor is open".into()))?;
        let date = Utc::now().date_naive() + Duration::days(days);
        editor.due_input = format!("{}T09:00:00Z", date.format("%Y-%m-%d"));
        Ok(())
    }

    pub fn clear_editor_due(&mut self) -> Result<()> {
        let editor = self
            .editor
            .as_mut()
            .ok_or_else(|| Error::InvalidValue("no task editor is open".into()))?;
        editor.due_input.clear();
        Ok(())
    }

    pub fn notifications_enabled(&self) -> bool {
        self.notifications_enabled
    }

    pub fn set_notifications_enabled(&mut self, enabled: bool) -> Result<()> {
        self.notifications_enabled = enabled;
        self.store.set_setting("notifications-enabled", if enabled { "true" } else { "false" })
    }

    pub fn toggle_task(&mut self, id: &str) -> Result<Option<Task>> {
        let task = self.store.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        let spawned = self.store.set_completed(&task.id, !task.completed)?;
        self.refresh()?;
        Ok(spawned)
    }

    pub fn toggle_pin(&mut self, id: &str) -> Result<()> {
        let mut task =
            self.store.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        task.pinned = !task.pinned;
        self.store.save_task(&task)?;
        self.refresh()
    }

    pub fn move_task_to_section(&mut self, id: &str, section_id: Option<&str>) -> Result<()> {
        let mut task =
            self.store.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        if let Some(section_id) = section_id {
            let section = self
                .store
                .get_section(section_id)?
                .ok_or_else(|| Error::NotFound(format!("section {section_id}")))?;
            task.project_id = section.project_id;
            task.section_id = Some(section.id);
        } else {
            task.section_id = None;
        }
        self.store.save_task(&task)?;
        self.refresh()
    }

    pub fn move_task_to_project(&mut self, id: &str, project_id: &str) -> Result<()> {
        self.store
            .get_project(project_id)?
            .ok_or_else(|| Error::NotFound(format!("project {project_id}")))?;
        let mut task =
            self.store.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        task.project_id = project_id.to_string();
        task.section_id = None;
        self.store.save_task(&task)?;
        self.refresh()
    }

    pub fn delete_task(&mut self, id: &str) -> Result<()> {
        self.store.delete_task(id)?;
        if self.editor.as_ref().and_then(|e| e.id.as_deref()) == Some(id) {
            self.editor = None;
        }
        self.refresh()
    }

    pub fn open_new_editor(&mut self) {
        self.markdown_preview = false;
        self.editor = Some(TaskEditor::new(self.current_project_name()));
        self.subtasks.clear();
        self.attachments.clear();
        self.reminders.clear();
        self.subtask_input.clear();
        self.attachment_input.clear();
        self.reminder_at_input.clear();
        self.reminder_offset_input.clear();
    }

    pub fn open_editor(&mut self, id: &str) -> Result<()> {
        self.markdown_preview = false;
        let task = self.store.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        let mut editor = TaskEditor::from_task(&task, &self.projects, &self.labels);
        if let Some(section_id) = &task.section_id {
            if let Some(section) = self
                .store
                .list_sections(&task.project_id)?
                .into_iter()
                .find(|s| &s.id == section_id)
            {
                editor.section_name = section.name;
            }
        }
        self.editor = Some(editor);
        self.subtask_input.clear();
        self.attachment_input.clear();
        self.refresh_editor_children()?;
        Ok(())
    }

    pub fn close_editor(&mut self) {
        self.editor = None;
        self.markdown_preview = false;
        self.subtasks.clear();
        self.attachments.clear();
        self.reminders.clear();
        self.subtask_input.clear();
        self.attachment_input.clear();
        self.reminder_at_input.clear();
        self.reminder_offset_input.clear();
    }

    pub fn refresh_editor_children(&mut self) -> Result<()> {
        if let Some(id) = self.editor.as_ref().and_then(|editor| editor.id.clone()) {
            self.subtasks = self.store.list_subtasks(&id)?;
            self.attachments = self.store.list_attachments(&id)?;
            self.reminders = self.store.list_reminders(&id)?;
        } else {
            self.subtasks.clear();
            self.attachments.clear();
            self.reminders.clear();
        }
        Ok(())
    }

    pub fn add_reminder_from_inputs(&mut self) -> Result<Option<Reminder>> {
        let task_id =
            self.editor.as_ref().and_then(|editor| editor.id.clone()).ok_or_else(|| {
                Error::InvalidValue("save the task before adding reminders".into())
            })?;
        let remind_at = parse_optional_datetime(&self.reminder_at_input)?;
        let offset_text = self.reminder_offset_input.trim();
        let offset_minutes = if offset_text.is_empty() {
            None
        } else {
            Some(
                offset_text
                    .parse::<i64>()
                    .map_err(|_| Error::Parse(format!("invalid reminder offset: {offset_text}")))?,
            )
        };
        if remind_at.is_none() && offset_minutes.is_none() {
            return Ok(None);
        }
        let reminder = self.store.add_reminder(&task_id, remind_at, offset_minutes)?;
        self.reminder_at_input.clear();
        self.reminder_offset_input.clear();
        self.refresh_editor_children()?;
        Ok(Some(reminder))
    }

    pub fn delete_reminder(&mut self, id: &str) -> Result<()> {
        self.store.delete_reminder(id)?;
        self.refresh_editor_children()
    }

    pub fn toggle_expanded(&mut self, id: &str) {
        if !self.expanded_tasks.remove(id) {
            self.expanded_tasks.insert(id.to_string());
        }
    }

    pub fn is_expanded(&self, id: &str) -> bool {
        self.expanded_tasks.contains(id)
    }

    pub fn set_scheduled_date(&mut self, date: Option<NaiveDate>) -> Result<()> {
        self.calendar_date = date;
        self.refresh()
    }

    pub fn add_subtask(&mut self, content: &str) -> Result<Option<Task>> {
        let content = content.trim();
        if content.is_empty() {
            return Ok(None);
        }
        let parent_id =
            self.editor.as_ref().and_then(|editor| editor.id.clone()).ok_or_else(|| {
                Error::InvalidValue("save the task before adding subtasks".into())
            })?;
        let parent = self
            .store
            .get_task(&parent_id)?
            .ok_or_else(|| Error::NotFound(format!("task {parent_id}")))?;
        let subtask = self.store.create_task(NewTask {
            content: content.to_string(),
            project_id: Some(parent.project_id),
            section_id: parent.section_id,
            parent_id: Some(parent_id),
            ..Default::default()
        })?;
        self.subtask_input.clear();
        self.refresh_editor_children()?;
        Ok(Some(subtask))
    }

    pub fn toggle_subtask(&mut self, id: &str) -> Result<Option<Task>> {
        let task = self.store.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
        let spawned = self.store.set_completed(&task.id, !task.completed)?;
        self.refresh_editor_children()?;
        match self.store.get_task(&task.id)? {
            Some(updated) => Ok(Some(updated)),
            None => Ok(spawned),
        }
    }

    pub fn delete_subtask(&mut self, id: &str) -> Result<()> {
        self.store.delete_task(id)?;
        self.refresh_editor_children()
    }

    pub fn add_attachment(&mut self, path: &str) -> Result<Option<Attachment>> {
        let path = path.trim();
        if path.is_empty() {
            return Ok(None);
        }
        let task_id =
            self.editor.as_ref().and_then(|editor| editor.id.clone()).ok_or_else(|| {
                Error::InvalidValue("save the task before adding attachments".into())
            })?;
        let file_path = Path::new(path);
        let metadata = std::fs::metadata(file_path)?;
        let file_name = file_path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| Error::InvalidValue("invalid attachment path".into()))?
            .to_string();
        let extension = file_path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.to_ascii_lowercase())
            .unwrap_or_default();
        let file_type = match extension.as_str() {
            "md" | "markdown" => "text/markdown",
            "txt" => "text/plain",
            "pdf" => "application/pdf",
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "svg" => "image/svg+xml",
            "json" => "application/json",
            _ => "application/octet-stream",
        };
        let attachment = self.store.add_attachment(
            &task_id,
            &file_name,
            &file_path.to_string_lossy(),
            file_type,
            metadata.len() as i64,
        )?;
        self.attachment_input.clear();
        self.refresh_editor_children()?;
        Ok(Some(attachment))
    }

    pub fn delete_attachment(&mut self, id: &str) -> Result<()> {
        self.store.delete_attachment(id)?;
        self.refresh_editor_children()
    }

    pub fn toggle_selected(&mut self, id: &str) {
        if !self.selected_ids.remove(id) {
            self.selected_ids.insert(id.to_string());
        }
    }

    pub fn clear_selection(&mut self) {
        self.selected_ids.clear();
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected_ids.contains(id)
    }

    pub fn selected_count(&self) -> usize {
        self.selected_ids.len()
    }

    pub fn complete_selected(&mut self, completed: bool) -> Result<usize> {
        let ids: Vec<String> = self.selected_ids.iter().cloned().collect();
        let mut count = 0;
        for id in ids {
            if self.store.get_task(&id)?.is_some() {
                self.store.set_completed(&id, completed)?;
                count += 1;
            }
        }
        self.selected_ids.clear();
        self.refresh()?;
        Ok(count)
    }

    pub fn delete_selected(&mut self) -> Result<usize> {
        let ids: Vec<String> = self.selected_ids.iter().cloned().collect();
        let mut count = 0;
        for id in ids {
            if self.store.get_task(&id)?.is_some() {
                self.store.delete_task(&id)?;
                count += 1;
            }
        }
        self.selected_ids.clear();
        self.refresh()?;
        Ok(count)
    }

    pub fn move_task(&mut self, id: &str, delta: i64) -> Result<bool> {
        let Some(index) = self.tasks.iter().position(|task| task.id == id) else {
            return Ok(false);
        };
        let target = index as i64 + delta;
        if target < 0 || target >= self.tasks.len() as i64 {
            return Ok(false);
        }
        let mut ordered_ids: Vec<String> = self.tasks.iter().map(|task| task.id.clone()).collect();
        ordered_ids.swap(index, target as usize);
        self.store.reorder_tasks(&ordered_ids)?;
        self.refresh()?;
        Ok(true)
    }

    pub fn move_task_before(&mut self, dragged: &str, target: &str) -> Result<bool> {
        if dragged == target {
            return Ok(false);
        }
        let mut ordered_ids: Vec<String> = self.tasks.iter().map(|task| task.id.clone()).collect();
        let Some(from) = ordered_ids.iter().position(|id| id == dragged) else {
            return Ok(false);
        };
        let Some(target_index) = ordered_ids.iter().position(|id| id == target) else {
            return Ok(false);
        };
        let dragged_id = ordered_ids.remove(from);
        let insert_at = if from < target_index { target_index - 1 } else { target_index };
        ordered_ids.insert(insert_at, dragged_id);
        self.store.reorder_tasks(&ordered_ids)?;
        self.refresh()?;
        Ok(true)
    }

    pub fn export_to_path(&mut self, path: &str, format: TransferFormat) -> Result<()> {
        let path = path.trim();
        if path.is_empty() {
            return Err(Error::InvalidValue("export path cannot be empty".into()));
        }
        let data = match format {
            TransferFormat::Json => self.store.export_backup_json()?,
            TransferFormat::Csv => self.store.export_csv()?,
            TransferFormat::Ics => self.store.export_ics()?,
        };
        let path = Path::new(path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, data)?;
        Ok(())
    }

    pub fn import_from_path(&mut self, path: &str, format: TransferFormat) -> Result<ImportReport> {
        let path = path.trim();
        if path.is_empty() {
            return Err(Error::InvalidValue("import path cannot be empty".into()));
        }
        let data = std::fs::read_to_string(path)?;
        let report = match format {
            TransferFormat::Json => self.store.import_backup_json(&data)?,
            TransferFormat::Csv => self.store.import_csv(&data)?,
            TransferFormat::Ics => self.store.import_ics(&data)?,
        };
        self.selected_ids.clear();
        self.editor = None;
        self.subtasks.clear();
        self.attachments.clear();
        self.refresh()?;
        Ok(report)
    }

    pub fn export_from_form(&mut self) -> Result<()> {
        let path = self.transfer_path.trim().to_string();
        let format = self.transfer_format;
        self.export_to_path(&path, format)
    }

    pub fn import_from_form(&mut self) -> Result<ImportReport> {
        let path = self.transfer_path.trim().to_string();
        let format = self.transfer_format;
        self.import_from_path(&path, format)
    }

    pub fn save_editor(&mut self) -> Result<Option<Task>> {
        let Some(editor) = self.editor.clone() else {
            return Ok(None);
        };
        if editor.content.trim().is_empty() {
            return Err(Error::InvalidValue("task content cannot be empty".into()));
        }
        let due_date = parse_optional_datetime(&editor.due_input)?;
        let deadline = parse_optional_datetime(&editor.deadline_input)?;
        let project = if editor.project_name.trim().is_empty() {
            self.store.inbox_project()?
        } else {
            self.store.find_or_create_project_by_name(editor.project_name.trim())?
        };
        let section_id = if editor.section_name.trim().is_empty() {
            None
        } else {
            let existing = self
                .store
                .list_sections(&project.id)?
                .into_iter()
                .find(|s| s.name.eq_ignore_ascii_case(editor.section_name.trim()));
            Some(match existing {
                Some(section) => section.id,
                None => self.store.create_section(&project.id, editor.section_name.trim())?.id,
            })
        };
        let mut labels = Vec::new();
        for name in editor.labels_input.split([',', ';']).map(str::trim).filter(|s| !s.is_empty()) {
            labels.push(self.store.find_or_create_label_by_name(name)?.id);
        }
        let recurrence = if let Some(frequency) = editor.recurrence {
            let mut weekdays = Vec::new();
            for item in editor.recurrence_weekdays_input.split([',', ' ', ';']) {
                let item = item.trim();
                if item.is_empty() {
                    continue;
                }
                let day = match item.to_ascii_lowercase().as_str() {
                    "mo" | "mon" | "monday" | "1" => 1,
                    "tu" | "tue" | "tuesday" | "2" => 2,
                    "we" | "wed" | "wednesday" | "3" => 3,
                    "th" | "thu" | "thursday" | "4" => 4,
                    "fr" | "fri" | "friday" | "5" => 5,
                    "sa" | "sat" | "saturday" | "6" => 6,
                    "su" | "sun" | "sunday" | "7" => 7,
                    other => {
                        return Err(Error::InvalidValue(format!(
                            "invalid weekday in recurrence: {other}"
                        )));
                    }
                };
                if !weekdays.contains(&day) {
                    weekdays.push(day);
                }
            }
            let end_date = parse_optional_datetime(&editor.recurrence_until_input)?;
            Some(Recurrence {
                frequency,
                interval: editor.recurrence_interval.max(1),
                weekdays,
                end_date,
            })
        } else {
            None
        };
        let saved = if let Some(id) = &editor.id {
            let mut task =
                self.store.get_task(id)?.ok_or_else(|| Error::NotFound(format!("task {id}")))?;
            task.content = editor.content.trim().to_string();
            task.description = editor.description;
            task.priority = editor.priority;
            task.due_date = due_date;
            task.deadline = deadline;
            task.project_id = project.id;
            task.section_id = section_id;
            task.labels = labels;
            task.pinned = editor.pinned;
            task.recurrence = recurrence;
            self.store.save_task(&task)?
        } else {
            self.store.create_task(NewTask {
                content: editor.content.trim().to_string(),
                description: editor.description,
                project_id: Some(project.id),
                section_id,
                parent_id: None,
                priority: editor.priority,
                due_date,
                deadline,
                pinned: editor.pinned,
                labels,
                recurrence,
            })?
        };
        self.editor = None;
        self.refresh()?;
        Ok(Some(saved))
    }

    pub fn open_new_project_editor(&mut self) -> Result<()> {
        self.editing_project_id = None;
        self.new_project_name.clear();
        self.new_project_color = "#3584e4".to_string();
        self.new_project_board = false;
        self.new_project_emoji.clear();
        self.new_project_description.clear();
        self.new_project_favorite = false;
        self.new_project_archived = false;
        self.new_project_show_completed = false;
        self.new_project_sorted_by = ProjectSort::Manual;
        self.new_project_parent.clear();
        self.show_project_form = true;
        Ok(())
    }

    pub fn open_project_editor(&mut self, id: &str) -> Result<()> {
        let project =
            self.store.get_project(id)?.ok_or_else(|| Error::NotFound(format!("project {id}")))?;
        self.editing_project_id = Some(project.id.clone());
        self.new_project_name = project.name;
        self.new_project_color = project.color;
        self.new_project_board = project.view_style == ProjectViewStyle::Board;
        self.new_project_emoji = project.emoji;
        self.new_project_description = project.description;
        self.new_project_favorite = project.is_favorite;
        self.new_project_archived = project.is_archived;
        self.new_project_show_completed = project.show_completed;
        self.new_project_sorted_by = project.sorted_by;
        self.new_project_parent = project
            .parent_id
            .and_then(|parent_id| {
                self.projects
                    .iter()
                    .find(|candidate| candidate.id == parent_id)
                    .map(|candidate| candidate.name.clone())
            })
            .unwrap_or_default();
        self.show_project_form = true;
        Ok(())
    }

    pub fn save_project_editor(&mut self) -> Result<Option<Project>> {
        let name = self.new_project_name.trim().to_string();
        if name.is_empty() {
            if self.editing_project_id.is_some() {
                return Err(Error::InvalidValue("project name cannot be empty".into()));
            }
            return Ok(None);
        }
        let parent_id = if self.new_project_parent.trim().is_empty() {
            None
        } else {
            let parent =
                self.store.resolve_project(self.new_project_parent.trim())?.ok_or_else(|| {
                    Error::NotFound(format!(
                        "parent project not found: {}",
                        self.new_project_parent.trim()
                    ))
                })?;
            if self.editing_project_id.as_deref() == Some(parent.id.as_str()) {
                return Err(Error::InvalidValue("a project cannot be its own parent".into()));
            }
            Some(parent.id)
        };
        let color = if self.new_project_color.trim().is_empty() {
            "#3584e4".to_string()
        } else {
            self.new_project_color.trim().to_string()
        };
        let view_style =
            if self.new_project_board { ProjectViewStyle::Board } else { ProjectViewStyle::List };
        let project = if let Some(id) = self.editing_project_id.clone() {
            let mut project = self
                .store
                .get_project(&id)?
                .ok_or_else(|| Error::NotFound(format!("project {id}")))?;
            project.name = name;
            project.color = color;
            project.emoji = self.new_project_emoji.trim().to_string();
            project.description = self.new_project_description.trim().to_string();
            project.is_favorite = self.new_project_favorite;
            project.is_archived = self.new_project_archived;
            project.view_style = view_style;
            project.show_completed = self.new_project_show_completed;
            project.sorted_by = self.new_project_sorted_by;
            project.parent_id = parent_id;
            self.store.save_project(&project)?;
            self.store.get_project(&id)?.ok_or_else(|| Error::NotFound(format!("project {id}")))?
        } else {
            self.store.create_project(NewProject {
                name,
                color,
                is_favorite: self.new_project_favorite,
                view_style,
                parent_id,
                description: self.new_project_description.trim().to_string(),
                due_date: None,
                emoji: self.new_project_emoji.trim().to_string(),
                show_completed: self.new_project_show_completed,
                sorted_by: self.new_project_sorted_by,
            })?
        };
        self.editing_project_id = None;
        self.new_project_name.clear();
        self.show_project_form = false;
        self.refresh()?;
        Ok(Some(project))
    }

    pub fn create_project(&mut self) -> Result<Option<Project>> {
        self.save_project_editor()
    }

    pub fn delete_project(&mut self, id: &str) -> Result<()> {
        self.store.delete_project(id)?;
        self.refresh()
    }

    pub fn toggle_project_favorite(&mut self, id: &str) -> Result<()> {
        let mut project =
            self.store.get_project(id)?.ok_or_else(|| Error::NotFound(format!("project {id}")))?;
        project.is_favorite = !project.is_favorite;
        self.store.save_project(&project)?;
        self.refresh()
    }

    pub fn toggle_project_archived(&mut self, id: &str) -> Result<()> {
        let mut project =
            self.store.get_project(id)?.ok_or_else(|| Error::NotFound(format!("project {id}")))?;
        if project.is_inbox {
            return Err(Error::InvalidValue("the inbox project cannot be archived".into()));
        }
        project.is_archived = !project.is_archived;
        self.store.save_project(&project)?;
        self.refresh()
    }

    pub fn move_project(&mut self, id: &str, delta: i64) -> Result<bool> {
        let ids: Vec<String> = self
            .projects
            .iter()
            .filter(|project| !project.is_inbox)
            .map(|project| project.id.clone())
            .collect();
        let Some(index) = ids.iter().position(|project_id| project_id == id) else {
            return Ok(false);
        };
        let target = index as i64 + delta;
        if target < 0 || target >= ids.len() as i64 {
            return Ok(false);
        }
        let mut reordered = ids;
        reordered.swap(index, target as usize);
        self.store.reorder_projects(&reordered)?;
        self.refresh()?;
        Ok(true)
    }

    pub fn current_project_id(&self) -> Option<String> {
        match &self.view {
            View::Project(id) => Some(id.clone()),
            _ => None,
        }
    }

    pub fn add_section(&mut self, name: &str) -> Result<Option<Section>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(None);
        }
        let project_id = self
            .current_project_id()
            .ok_or_else(|| Error::InvalidValue("select a project before adding sections".into()))?;
        let section = self.store.create_section(&project_id, name)?;
        self.new_section_name.clear();
        self.refresh()?;
        Ok(Some(section))
    }

    pub fn delete_section(&mut self, id: &str) -> Result<()> {
        self.store.delete_section(id)?;
        self.refresh()
    }

    pub fn rename_section(&mut self, id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidValue("section name cannot be empty".into()));
        }
        let mut section =
            self.store.get_section(id)?.ok_or_else(|| Error::NotFound(format!("section {id}")))?;
        section.name = name.to_string();
        self.store.save_section(&section)?;
        self.refresh()
    }

    pub fn toggle_section_collapsed(&mut self, id: &str) -> Result<()> {
        let mut section =
            self.store.get_section(id)?.ok_or_else(|| Error::NotFound(format!("section {id}")))?;
        section.collapsed = !section.collapsed;
        self.store.save_section(&section)?;
        self.refresh()
    }

    pub fn toggle_section_archived(&mut self, id: &str) -> Result<()> {
        let mut section =
            self.store.get_section(id)?.ok_or_else(|| Error::NotFound(format!("section {id}")))?;
        section.archived = !section.archived;
        self.store.save_section(&section)?;
        self.refresh()
    }

    pub fn move_section(&mut self, id: &str, delta: i64) -> Result<bool> {
        let Some(project_id) = self.current_project_id() else {
            return Ok(false);
        };
        let Some(index) = self.sections.iter().position(|section| section.id == id) else {
            return Ok(false);
        };
        let target = index as i64 + delta;
        if target < 0 || target >= self.sections.len() as i64 {
            return Ok(false);
        }
        let mut ids: Vec<String> = self.sections.iter().map(|s| s.id.clone()).collect();
        ids.swap(index, target as usize);
        self.store.reorder_sections(&project_id, &ids)?;
        self.refresh()?;
        Ok(true)
    }

    pub fn open_new_label_editor(&mut self) -> Result<()> {
        self.editing_label_id = None;
        self.new_label_name.clear();
        self.new_label_color = "#3584e4".to_string();
        self.new_label_favorite = false;
        self.show_label_form = true;
        Ok(())
    }

    pub fn open_label_editor(&mut self, id: &str) -> Result<()> {
        let label =
            self.store.get_label(id)?.ok_or_else(|| Error::NotFound(format!("label {id}")))?;
        self.editing_label_id = Some(label.id);
        self.new_label_name = label.name;
        self.new_label_color = label.color;
        self.new_label_favorite = label.is_favorite;
        self.show_label_form = true;
        Ok(())
    }

    pub fn save_label_editor(&mut self) -> Result<Option<Label>> {
        if let Some(id) = self.editing_label_id.clone() {
            let name = self.new_label_name.trim().to_string();
            let color = self.new_label_color.clone();
            let favorite = self.new_label_favorite;
            self.update_label(&id, &name, &color, favorite)?;
            let label = self.store.get_label(&id)?;
            self.editing_label_id = None;
            self.new_label_name.clear();
            self.new_label_favorite = false;
            self.show_label_form = false;
            return Ok(label);
        }
        self.create_label()
    }

    pub fn create_label(&mut self) -> Result<Option<Label>> {
        let name = self.new_label_name.trim();
        if name.is_empty() {
            return Ok(None);
        }
        let mut label = self.store.create_label(name, &self.new_label_color)?;
        if self.new_label_favorite && !label.is_favorite {
            label.is_favorite = true;
            self.store.save_label(&label)?;
        }
        self.editing_label_id = None;
        self.new_label_name.clear();
        self.new_label_favorite = false;
        self.show_label_form = false;
        self.refresh()?;
        Ok(Some(label))
    }

    pub fn update_label(
        &mut self,
        id: &str,
        name: &str,
        color: &str,
        favorite: bool,
    ) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Error::InvalidValue("label name cannot be empty".into()));
        }
        if let Some(existing) = self.store.find_label_by_name(name)? {
            if existing.id != id {
                return Err(Error::InvalidValue(format!("label already exists: {name}")));
            }
        }
        let mut label =
            self.store.get_label(id)?.ok_or_else(|| Error::NotFound(format!("label {id}")))?;
        label.name = name.to_string();
        label.color =
            if color.trim().is_empty() { "#3584e4".to_string() } else { color.trim().to_string() };
        label.is_favorite = favorite;
        self.store.save_label(&label)?;
        self.refresh()
    }

    pub fn toggle_label_favorite(&mut self, id: &str) -> Result<()> {
        let mut label =
            self.store.get_label(id)?.ok_or_else(|| Error::NotFound(format!("label {id}")))?;
        label.is_favorite = !label.is_favorite;
        self.store.save_label(&label)?;
        self.refresh()
    }

    pub fn move_label(&mut self, id: &str, delta: i64) -> Result<bool> {
        let labels = self.store.list_labels()?;
        let Some(index) = labels.iter().position(|label| label.id == id) else {
            return Ok(false);
        };
        let target = index as i64 + delta;
        if target < 0 || target >= labels.len() as i64 {
            return Ok(false);
        }
        let mut reordered = labels;
        reordered.swap(index, target as usize);
        for (order, mut label) in reordered.into_iter().enumerate() {
            label.item_order = order as i64;
            self.store.save_label(&label)?;
        }
        self.refresh()?;
        Ok(true)
    }

    pub fn delete_label(&mut self, id: &str) -> Result<()> {
        self.store.delete_label(id)?;
        self.refresh()
    }

    pub fn due_reminders(&self, now: DateTime<Utc>) -> Result<Vec<(Reminder, Task)>> {
        self.store.due_reminders(now)
    }

    pub fn fire_reminder(&mut self, id: &str, now: DateTime<Utc>) -> Result<()> {
        self.store.mark_reminder_fired(id, now)
    }

    pub fn task_by_id(&self, id: &str) -> Result<Option<Task>> {
        self.store.get_task(id)
    }

    pub fn subtasks(&self, parent_id: &str) -> Result<Vec<Task>> {
        self.store.list_subtasks(parent_id)
    }
}

pub fn parse_optional_datetime(value: &str) -> Result<Option<DateTime<Utc>>> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Ok(Some(dt.with_timezone(&Utc)));
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(value, fmt) {
            return Ok(Some(naive.and_utc()));
        }
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(Some(date.and_hms_opt(9, 0, 0).unwrap().and_utc()));
    }
    Err(Error::Parse(format!("invalid date/time '{value}' (use RFC 3339 or YYYY-MM-DD)")))
}

pub fn next_priority(priority: Priority) -> Priority {
    match priority {
        Priority::None => Priority::Low,
        Priority::Low => Priority::Medium,
        Priority::Medium => Priority::High,
        Priority::High => Priority::Urgent,
        Priority::Urgent => Priority::None,
    }
}

pub fn next_recurrence(recurrence: Option<RecurrenceFrequency>) -> Option<RecurrenceFrequency> {
    match recurrence {
        None => Some(RecurrenceFrequency::Daily),
        Some(RecurrenceFrequency::Daily) => Some(RecurrenceFrequency::Weekly),
        Some(RecurrenceFrequency::Weekly) => Some(RecurrenceFrequency::Monthly),
        Some(RecurrenceFrequency::Monthly) => Some(RecurrenceFrequency::Yearly),
        Some(RecurrenceFrequency::Yearly) => None,
    }
}
