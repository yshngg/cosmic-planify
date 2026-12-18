use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use clap::{Args, Parser, Subcommand, ValueEnum};
use cosmic_planify_core::quick_add::parse_quick_add;
use cosmic_planify_core::{
    NewProject, NewTask, Priority, ProjectSort, ProjectViewStyle, Recurrence, RecurrenceFrequency,
    Store, TaskFilter, TaskSort, TaskView,
};
use std::error::Error;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Parser, Debug)]
#[command(name = "cosmic-planify-cli", version, about = "Local task management for Cosmic Planify")]
struct Cli {
    /// Path to the SQLite database (defaults to the app data directory)
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Manage tasks
    Task {
        #[command(subcommand)]
        command: TaskCommands,
    },
    /// Manage projects
    Project {
        #[command(subcommand)]
        command: ProjectCommands,
    },
    /// Manage sections
    Section {
        #[command(subcommand)]
        command: SectionCommands,
    },
    /// Manage labels
    Label {
        #[command(subcommand)]
        command: LabelCommands,
    },
    /// Manage reminders
    Reminder {
        #[command(subcommand)]
        command: ReminderCommands,
    },
    /// Manage task attachment metadata
    Attachment {
        #[command(subcommand)]
        command: AttachmentCommands,
    },
    /// Export all local data
    Export {
        /// Destination file, or '-' for stdout
        file: String,
        #[arg(long, value_enum)]
        format: Option<FileFormat>,
    },
    /// Import local data
    Import {
        /// Source file, or '-' for stdin
        file: String,
        #[arg(long, value_enum)]
        format: Option<FileFormat>,
    },
}

#[derive(Subcommand, Debug)]
enum TaskCommands {
    /// Add a task
    Add(TaskAddArgs),
    /// Add a task using natural-language quick-add syntax
    QuickAdd {
        input: String,
        #[arg(long)]
        json: bool,
    },
    /// List tasks
    List(TaskListArgs),
    /// Show one task
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Edit a task
    Edit(TaskEditArgs),
    /// Complete or uncomplete a task
    Done {
        id: String,
        #[arg(long)]
        undo: bool,
    },
    /// Delete a task
    Delete { id: String },
}

#[derive(Args, Debug)]
struct TaskAddArgs {
    content: String,
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    section: Option<String>,
    #[arg(long)]
    parent: Option<String>,
    #[arg(long)]
    due: Option<String>,
    #[arg(long)]
    deadline: Option<String>,
    #[arg(long, default_value = "none")]
    priority: String,
    #[arg(long = "label")]
    labels: Vec<String>,
    #[arg(long)]
    note: Option<String>,
    #[arg(long)]
    pinned: bool,
    #[arg(long)]
    recurrence: Option<String>,
    #[arg(long, default_value_t = 1)]
    every: u32,
    #[arg(long = "weekday")]
    weekdays: Vec<String>,
    #[arg(long)]
    repeat_until: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct TaskListArgs {
    #[arg(long, default_value = "all")]
    view: String,
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    section: Option<String>,
    #[arg(long)]
    label: Option<String>,
    #[arg(long)]
    search: Option<String>,
    #[arg(long)]
    all: bool,
    #[arg(long, default_value = "manual")]
    sort: String,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct TaskEditArgs {
    id: String,
    #[arg(long)]
    content: Option<String>,
    #[arg(long)]
    note: Option<String>,
    #[arg(long)]
    priority: Option<String>,
    #[arg(long)]
    due: Option<String>,
    #[arg(long)]
    clear_due: bool,
    #[arg(long)]
    deadline: Option<String>,
    #[arg(long)]
    clear_deadline: bool,
    #[arg(long)]
    project: Option<String>,
    #[arg(long)]
    section: Option<String>,
    #[arg(long = "label")]
    labels: Vec<String>,
    #[arg(long)]
    pinned: bool,
    #[arg(long)]
    unpinned: bool,
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand, Debug)]
enum ProjectCommands {
    Add(ProjectAddArgs),
    Edit(ProjectEditArgs),
    List {
        #[arg(long)]
        json: bool,
    },
    Delete {
        project: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args, Debug)]
struct ProjectEditArgs {
    project: String,
    #[arg(long)]
    name: Option<String>,
    #[arg(long)]
    color: Option<String>,
    #[arg(long)]
    emoji: Option<String>,
    #[arg(long)]
    description: Option<String>,
    #[arg(long)]
    board: bool,
    #[arg(long)]
    list: bool,
    #[arg(long)]
    favorite: bool,
    #[arg(long)]
    unfavorite: bool,
    #[arg(long)]
    archived: bool,
    #[arg(long)]
    unarchive: bool,
    #[arg(long)]
    show_completed: bool,
    #[arg(long)]
    hide_completed: bool,
    #[arg(long)]
    sort_by: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Args, Debug)]
struct ProjectAddArgs {
    name: String,
    #[arg(long)]
    color: Option<String>,
    #[arg(long, default_value = "list")]
    view_style: String,
    #[arg(long)]
    favorite: bool,
    #[arg(long)]
    description: Option<String>,
    #[arg(long)]
    parent: Option<String>,
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand, Debug)]
enum SectionCommands {
    Add {
        project: String,
        name: String,
        #[arg(long)]
        json: bool,
    },
    List {
        project: String,
        #[arg(long)]
        json: bool,
    },
    Delete {
        section: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum LabelCommands {
    Add {
        name: String,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        json: bool,
    },
    List {
        #[arg(long)]
        json: bool,
    },
    Delete {
        label: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum ReminderCommands {
    Add {
        task: String,
        #[arg(long)]
        at: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        offset_minutes: Option<i64>,
        #[arg(long)]
        json: bool,
    },
    List {
        task: String,
        #[arg(long)]
        json: bool,
    },
    Due {
        #[arg(long)]
        now: Option<String>,
        #[arg(long)]
        json: bool,
    },
    Delete {
        reminder: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug)]
enum AttachmentCommands {
    Add {
        task: String,
        file: String,
        #[arg(long)]
        file_type: Option<String>,
        #[arg(long)]
        json: bool,
    },
    List {
        task: String,
        #[arg(long)]
        json: bool,
    },
    Delete {
        attachment: String,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum FileFormat {
    Json,
    Csv,
    Ics,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
}

fn run() -> std::result::Result<(), Box<dyn Error>> {
    let cli = Cli::parse();
    let path = cli.db.unwrap_or_else(Store::default_db_path);
    let mut store = Store::open(path)?;
    match cli.command {
        Commands::Task { command } => handle_task(&mut store, command)?,
        Commands::Project { command } => handle_project(&mut store, command)?,
        Commands::Section { command } => handle_section(&mut store, command)?,
        Commands::Label { command } => handle_label(&mut store, command)?,
        Commands::Reminder { command } => handle_reminder(&mut store, command)?,
        Commands::Attachment { command } => handle_attachment(&mut store, command)?,
        Commands::Export { file, format } => {
            let format = match format {
                Some(format) => format,
                None => infer_format(Path::new(&file))?,
            };
            let data = match format {
                FileFormat::Json => store.export_backup_json()?,
                FileFormat::Csv => store.export_csv()?,
                FileFormat::Ics => store.export_ics()?,
            };
            write_output(&file, &data)?;
            if file != "-" {
                println!("Exported {file}");
            }
        }
        Commands::Import { file, format } => {
            let format = match format {
                Some(format) => format,
                None => infer_format(Path::new(&file))?,
            };
            let data = read_input(&file)?;
            let report = match format {
                FileFormat::Json => store.import_backup_json(&data)?,
                FileFormat::Csv => store.import_csv(&data)?,
                FileFormat::Ics => store.import_ics(&data)?,
            };
            println!(
                "Imported: {} created, {} updated, {} skipped",
                report.created, report.updated, report.skipped
            );
        }
    }
    Ok(())
}

fn handle_task(
    store: &mut Store,
    command: TaskCommands,
) -> std::result::Result<(), Box<dyn Error>> {
    match command {
        TaskCommands::Add(args) => {
            let project_id = match &args.project {
                Some(name) => Some(resolve_project_id(store, name)?),
                None => None,
            };
            let section_id = match (&args.section, &project_id) {
                (Some(name), Some(project_id)) => {
                    Some(resolve_or_create_section(store, project_id, name)?)
                }
                (Some(_), None) => {
                    return Err("--section requires --project".into());
                }
                _ => None,
            };
            let parent_id = match &args.parent {
                Some(id) => {
                    Some(store.find_task(id)?.ok_or_else(|| format!("task not found: {id}"))?.id)
                }
                None => None,
            };
            let priority = Priority::parse(&args.priority)?;
            let due_date = args.due.as_deref().map(parse_datetime).transpose()?;
            let deadline = args.deadline.as_deref().map(parse_datetime).transpose()?;
            let mut labels = Vec::new();
            for label_name in &args.labels {
                let label = store.find_or_create_label_by_name(label_name)?;
                labels.push(label.id);
            }
            let recurrence = build_recurrence(
                args.recurrence.as_deref(),
                args.every,
                &args.weekdays,
                args.repeat_until.as_deref(),
            )?;
            let task = store.create_task(NewTask {
                content: args.content,
                description: args.note.unwrap_or_default(),
                project_id,
                section_id,
                parent_id,
                priority,
                due_date,
                deadline,
                pinned: args.pinned,
                labels,
                recurrence,
            })?;
            if args.json {
                print_json(&task)?;
            } else {
                println!("{}", format_task_line(&task));
            }
        }
        TaskCommands::QuickAdd { input, json } => {
            let parsed = parse_quick_add(&input, Utc::now());
            if parsed.content.trim().is_empty() {
                return Err("quick-add input has no task content".into());
            }
            let project_id = match parsed.project {
                Some(project_name) => Some(store.find_or_create_project_by_name(&project_name)?.id),
                None => None,
            };
            let mut labels = Vec::new();
            for label_name in parsed.labels {
                let label = store.find_or_create_label_by_name(&label_name)?;
                if !labels.contains(&label.id) {
                    labels.push(label.id);
                }
            }
            let task = store.create_task(NewTask {
                content: parsed.content,
                project_id,
                priority: parsed.priority,
                due_date: parsed.due_date,
                labels,
                recurrence: parsed.recurrence,
                ..Default::default()
            })?;
            if json {
                print_json(&task)?;
            } else {
                println!("{}", format_task_line(&task));
            }
        }
        TaskCommands::List(args) => {
            let mut filter = TaskFilter {
                include_completed: args.all,
                search: args.search,
                sort_by: parse_sort(&args.sort)?,
                ..Default::default()
            };
            filter.view = parse_view(&args.view)?;
            if let Some(project) = &args.project {
                let id = resolve_project_id(store, project)?;
                filter.project_id = Some(id);
                if matches!(filter.view, TaskView::All) {
                    filter.view = TaskView::Project;
                }
            }
            if let Some(section_name) = &args.section {
                let project_id =
                    filter.project_id.clone().or_else(|| store.inbox_project().ok().map(|p| p.id));
                if let Some(project_id) = project_id {
                    let sections = store.list_sections(&project_id)?;
                    let section = sections
                        .into_iter()
                        .find(|s| {
                            s.id == *section_name || s.name.eq_ignore_ascii_case(section_name)
                        })
                        .ok_or_else(|| format!("section not found: {section_name}"))?;
                    filter.section_id = Some(section.id);
                }
            }
            if let Some(label_name) = &args.label {
                let label = store
                    .find_label_by_name(label_name)?
                    .ok_or_else(|| format!("label not found: {label_name}"))?;
                filter.label_id = Some(label.id);
                if matches!(filter.view, TaskView::All) {
                    filter.view = TaskView::Label;
                }
            }
            let tasks = store.list_tasks(&filter)?;
            if args.json {
                print_json(&tasks)?;
            } else {
                for task in tasks {
                    println!("{}", format_task_line(&task));
                }
            }
        }
        TaskCommands::Show { id, json } => {
            let task = store.find_task(&id)?.ok_or_else(|| format!("task not found: {id}"))?;
            if json {
                print_json(&task)?;
            } else {
                println!("{}", format_task_details(&task));
            }
        }
        TaskCommands::Edit(args) => {
            let mut task =
                store.find_task(&args.id)?.ok_or_else(|| format!("task not found: {}", args.id))?;
            if let Some(content) = args.content {
                task.content = content;
            }
            if let Some(note) = args.note {
                task.description = note;
            }
            if let Some(priority) = args.priority {
                task.priority = Priority::parse(&priority)?;
            }
            if args.clear_due {
                task.due_date = None;
            } else if let Some(due) = args.due {
                task.due_date = Some(parse_datetime(&due)?);
            }
            if args.clear_deadline {
                task.deadline = None;
            } else if let Some(deadline) = args.deadline {
                task.deadline = Some(parse_datetime(&deadline)?);
            }
            if let Some(project) = args.project {
                task.project_id = resolve_project_id(store, &project)?;
            }
            if let Some(section_name) = args.section {
                task.section_id =
                    Some(resolve_or_create_section(store, &task.project_id, &section_name)?);
            }
            if !args.labels.is_empty() {
                let mut labels = Vec::new();
                for label_name in args.labels {
                    labels.push(store.find_or_create_label_by_name(&label_name)?.id);
                }
                task.labels = labels;
            }
            if args.pinned {
                task.pinned = true;
            }
            if args.unpinned {
                task.pinned = false;
            }
            let saved = store.save_task(&task)?;
            if args.json {
                print_json(&saved)?;
            } else {
                println!("{}", format_task_line(&saved));
            }
        }
        TaskCommands::Done { id, undo } => {
            let task = store.find_task(&id)?.ok_or_else(|| format!("task not found: {id}"))?;
            let spawned = store.set_completed(&task.id, !undo)?;
            let updated = store.get_task(&task.id)?.unwrap_or(task);
            println!("{}", format_task_line(&updated));
            if let Some(next) = spawned {
                println!("Next occurrence: {}", format_task_line(&next));
            }
        }
        TaskCommands::Delete { id } => {
            let task = store.find_task(&id)?.ok_or_else(|| format!("task not found: {id}"))?;
            store.delete_task(&task.id)?;
            println!("Deleted task {}", task.id);
        }
    }
    Ok(())
}

fn handle_project(
    store: &mut Store,
    command: ProjectCommands,
) -> std::result::Result<(), Box<dyn Error>> {
    match command {
        ProjectCommands::Add(args) => {
            let view_style = match args.view_style.as_str() {
                "board" => ProjectViewStyle::Board,
                "list" => ProjectViewStyle::List,
                other => return Err(format!("unknown view style: {other}").into()),
            };
            let parent_id = match args.parent {
                Some(parent) => Some(resolve_project_id(store, &parent)?),
                None => None,
            };
            let project = store.create_project(NewProject {
                name: args.name,
                color: args.color.unwrap_or_default(),
                is_favorite: args.favorite,
                view_style,
                parent_id,
                description: args.description.unwrap_or_default(),
                due_date: None,
                ..Default::default()
            })?;
            if args.json {
                print_json(&project)?;
            } else {
                println!("{} ({})", project.name, project.id);
            }
        }
        ProjectCommands::Edit(args) => {
            let resolved = store
                .resolve_project(&args.project)?
                .ok_or_else(|| format!("project not found: {}", args.project))?;
            let mut project = store
                .get_project(&resolved.id)?
                .ok_or_else(|| format!("project not found: {}", resolved.id))?;
            if let Some(name) = args.name {
                if name.trim().is_empty() {
                    return Err("project name cannot be empty".into());
                }
                project.name = name;
            }
            if let Some(color) = args.color {
                project.color = color;
            }
            if let Some(emoji) = args.emoji {
                project.emoji = emoji;
            }
            if let Some(description) = args.description {
                project.description = description;
            }
            if args.board {
                project.view_style = ProjectViewStyle::Board;
            }
            if args.list {
                project.view_style = ProjectViewStyle::List;
            }
            if args.favorite {
                project.is_favorite = true;
            }
            if args.unfavorite {
                project.is_favorite = false;
            }
            if args.archived {
                if project.is_inbox {
                    return Err("the inbox project cannot be archived".into());
                }
                project.is_archived = true;
            }
            if args.unarchive {
                project.is_archived = false;
            }
            if args.show_completed {
                project.show_completed = true;
            }
            if args.hide_completed {
                project.show_completed = false;
            }
            if let Some(sort_by) = args.sort_by {
                project.sorted_by = ProjectSort::parse(&sort_by);
            }
            store.save_project(&project)?;
            let saved = store
                .get_project(&project.id)?
                .ok_or_else(|| format!("project not found: {}", project.id))?;
            if args.json {
                print_json(&saved)?;
            } else {
                println!("Updated project {} ({})", saved.name, saved.id);
            }
        }
        ProjectCommands::List { json } => {
            let projects = store.list_projects()?;
            if json {
                print_json(&projects)?;
            } else {
                for project in projects {
                    let marker = if project.is_inbox { " [inbox]" } else { "" };
                    println!("{} ({}){marker}", project.name, project.id);
                }
            }
        }
        ProjectCommands::Delete { project, json } => {
            let resolved = store
                .resolve_project(&project)?
                .ok_or_else(|| format!("project not found: {project}"))?;
            store.delete_project(&resolved.id)?;
            if json {
                print_json(&serde_json::json!({ "deleted": resolved.id }))?;
            } else {
                println!("Deleted project {}", resolved.name);
            }
        }
    }
    Ok(())
}

fn handle_section(
    store: &mut Store,
    command: SectionCommands,
) -> std::result::Result<(), Box<dyn Error>> {
    match command {
        SectionCommands::Add { project, name, json } => {
            let project_id = resolve_project_id(store, &project)?;
            let section = store.create_section(&project_id, &name)?;
            if json {
                print_json(&section)?;
            } else {
                println!("{} ({})", section.name, section.id);
            }
        }
        SectionCommands::List { project, json } => {
            let project_id = resolve_project_id(store, &project)?;
            let sections = store.list_sections(&project_id)?;
            if json {
                print_json(&sections)?;
            } else {
                for section in sections {
                    println!("{} ({})", section.name, section.id);
                }
            }
        }
        SectionCommands::Delete { section, json } => {
            let sections = store.list_all_sections()?;
            let found = sections
                .into_iter()
                .find(|s| {
                    s.id == section
                        || s.id.starts_with(&section)
                        || s.name.eq_ignore_ascii_case(&section)
                })
                .ok_or_else(|| format!("section not found: {section}"))?;
            store.delete_section(&found.id)?;
            if json {
                print_json(&serde_json::json!({ "deleted": found.id }))?;
            } else {
                println!("Deleted section {}", found.name);
            }
        }
    }
    Ok(())
}

fn handle_label(
    store: &mut Store,
    command: LabelCommands,
) -> std::result::Result<(), Box<dyn Error>> {
    match command {
        LabelCommands::Add { name, color, json } => {
            let label = store.create_label(&name, color.as_deref().unwrap_or(""))?;
            if json {
                print_json(&label)?;
            } else {
                println!("{} ({})", label.name, label.id);
            }
        }
        LabelCommands::List { json } => {
            let labels = store.list_labels()?;
            if json {
                print_json(&labels)?;
            } else {
                for label in labels {
                    println!("{} ({}) {}", label.name, label.id, label.color);
                }
            }
        }
        LabelCommands::Delete { label, json } => {
            let labels = store.list_labels()?;
            let found = store
                .find_label_by_name(&label)?
                .or_else(|| labels.into_iter().find(|l| l.id == label || l.id.starts_with(&label)))
                .ok_or_else(|| format!("label not found: {label}"))?;
            store.delete_label(&found.id)?;
            if json {
                print_json(&serde_json::json!({ "deleted": found.id }))?;
            } else {
                println!("Deleted label {}", found.name);
            }
        }
    }
    Ok(())
}

fn handle_reminder(
    store: &mut Store,
    command: ReminderCommands,
) -> std::result::Result<(), Box<dyn Error>> {
    match command {
        ReminderCommands::Add { task, at, offset_minutes, json } => {
            let task_id =
                store.find_task(&task)?.ok_or_else(|| format!("task not found: {task}"))?.id;
            let remind_at = at.as_deref().map(parse_datetime).transpose()?;
            let reminder = store.add_reminder(&task_id, remind_at, offset_minutes)?;
            if json {
                print_json(&reminder)?;
            } else {
                println!("Reminder {} for task {}", reminder.id, reminder.task_id);
            }
        }
        ReminderCommands::List { task, json } => {
            let task_id =
                store.find_task(&task)?.ok_or_else(|| format!("task not found: {task}"))?.id;
            let reminders = store.list_reminders(&task_id)?;
            if json {
                print_json(&reminders)?;
            } else {
                for reminder in reminders {
                    match (reminder.remind_at, reminder.offset_minutes) {
                        (Some(at), _) => println!("{} at {}", reminder.id, at.to_rfc3339()),
                        (_, Some(offset)) => println!("{} offset {} min", reminder.id, offset),
                        _ => println!("{}", reminder.id),
                    }
                }
            }
        }
        ReminderCommands::Due { now, json } => {
            let now = match now {
                Some(value) => parse_datetime(&value)?,
                None => Utc::now(),
            };
            let due: Vec<_> = store
                .due_reminders(now)?
                .into_iter()
                .map(|(reminder, task)| serde_json::json!({ "reminder": reminder, "task": task }))
                .collect();
            if json {
                print_json(&due)?;
            } else if due.is_empty() {
                println!("No due reminders");
            } else {
                for item in due {
                    println!(
                        "Reminder {}: {}",
                        item["reminder"]["id"].as_str().unwrap_or(""),
                        item["task"]["content"].as_str().unwrap_or("")
                    );
                }
            }
        }
        ReminderCommands::Delete { reminder, json } => {
            store.delete_reminder(&reminder)?;
            if json {
                print_json(&serde_json::json!({ "deleted": reminder }))?;
            } else {
                println!("Deleted reminder {reminder}");
            }
        }
    }
    Ok(())
}

fn handle_attachment(
    store: &mut Store,
    command: AttachmentCommands,
) -> std::result::Result<(), Box<dyn Error>> {
    match command {
        AttachmentCommands::Add { task, file, file_type, json } => {
            let task_id =
                store.find_task(&task)?.ok_or_else(|| format!("task not found: {task}"))?.id;
            let path = Path::new(&file);
            let metadata = std::fs::metadata(path)?;
            let file_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("invalid file path")?
                .to_string();
            let file_type = file_type.unwrap_or_else(|| mime_from_extension(path));
            let attachment = store.add_attachment(
                &task_id,
                &file_name,
                &path.to_string_lossy(),
                &file_type,
                metadata.len() as i64,
            )?;
            if json {
                print_json(&attachment)?;
            } else {
                println!("{} {} ({})", attachment.id, attachment.file_name, attachment.file_type);
            }
        }
        AttachmentCommands::List { task, json } => {
            let task_id =
                store.find_task(&task)?.ok_or_else(|| format!("task not found: {task}"))?.id;
            let attachments = store.list_attachments(&task_id)?;
            if json {
                print_json(&attachments)?;
            } else {
                for attachment in attachments {
                    println!(
                        "{} {} ({}, {} bytes)",
                        attachment.id,
                        attachment.file_name,
                        attachment.file_type,
                        attachment.file_size
                    );
                }
            }
        }
        AttachmentCommands::Delete { attachment, json } => {
            store.delete_attachment(&attachment)?;
            if json {
                print_json(&serde_json::json!({ "deleted": attachment }))?;
            } else {
                println!("Deleted attachment {attachment}");
            }
        }
    }
    Ok(())
}

fn mime_from_extension(path: &Path) -> String {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("txt") | Some("md") => "text/plain",
        Some("pdf") => "application/pdf",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json",
        _ => "application/octet-stream",
    }
    .to_string()
}

fn resolve_project_id(
    store: &Store,
    name_or_id: &str,
) -> std::result::Result<String, Box<dyn Error>> {
    store
        .resolve_project(name_or_id)?
        .map(|project| project.id)
        .ok_or_else(|| format!("project not found: {name_or_id}").into())
}

fn resolve_or_create_section(
    store: &mut Store,
    project_id: &str,
    name: &str,
) -> std::result::Result<String, Box<dyn Error>> {
    let existing = store
        .list_sections(project_id)?
        .into_iter()
        .find(|s| s.name.eq_ignore_ascii_case(name.trim()));
    if let Some(section) = existing {
        return Ok(section.id);
    }
    Ok(store.create_section(project_id, name)?.id)
}

fn parse_view(value: &str) -> std::result::Result<TaskView, Box<dyn Error>> {
    Ok(match value.to_ascii_lowercase().as_str() {
        "all" => TaskView::All,
        "inbox" => TaskView::Inbox,
        "today" => TaskView::Today,
        "upcoming" | "scheduled" => TaskView::Upcoming,
        "completed" => TaskView::Completed,
        "project" => TaskView::Project,
        "label" => TaskView::Label,
        other => return Err(format!("unknown view: {other}").into()),
    })
}

fn parse_sort(value: &str) -> std::result::Result<TaskSort, Box<dyn Error>> {
    Ok(match value.to_ascii_lowercase().as_str() {
        "manual" | "order" => TaskSort::Manual,
        "due" | "due_date" => TaskSort::DueDate,
        "priority" => TaskSort::Priority,
        "created" => TaskSort::Created,
        "alpha" | "alphabetical" | "content" => TaskSort::Alphabetical,
        other => return Err(format!("unknown sort order: {other}").into()),
    })
}

fn parse_datetime(value: &str) -> cosmic_planify_core::Result<DateTime<Utc>> {
    let value = value.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Ok(dt.with_timezone(&Utc));
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%d %H:%M"] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(value, fmt) {
            return Ok(naive.and_utc());
        }
    }
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(date.and_hms_opt(0, 0, 0).unwrap().and_utc());
    }
    match value.to_ascii_lowercase().as_str() {
        "today" => {
            let date = Utc::now().date_naive();
            Ok(date.and_hms_opt(9, 0, 0).unwrap().and_utc())
        }
        "tomorrow" => {
            let date = Utc::now().date_naive() + chrono::Duration::days(1);
            Ok(date.and_hms_opt(9, 0, 0).unwrap().and_utc())
        }
        other => Err(cosmic_planify_core::Error::Parse(format!(
            "invalid datetime: {other} (use RFC 3339 or YYYY-MM-DD)"
        ))),
    }
}

fn build_recurrence(
    recurrence: Option<&str>,
    every: u32,
    weekdays: &[String],
    repeat_until: Option<&str>,
) -> std::result::Result<Option<Recurrence>, Box<dyn Error>> {
    let Some(recurrence) = recurrence else {
        return Ok(None);
    };
    let frequency = RecurrenceFrequency::parse(recurrence)?;
    let mut parsed_weekdays = Vec::new();
    for item in weekdays {
        for part in item.split(',') {
            let day = match part.trim().to_ascii_lowercase().as_str() {
                "" => continue,
                "mo" | "mon" | "monday" | "1" => 1,
                "tu" | "tue" | "tuesday" | "2" => 2,
                "we" | "wed" | "wednesday" | "3" => 3,
                "th" | "thu" | "thursday" | "4" => 4,
                "fr" | "fri" | "friday" | "5" => 5,
                "sa" | "sat" | "saturday" | "6" => 6,
                "su" | "sun" | "sunday" | "7" => 7,
                other => return Err(format!("invalid weekday: {other}").into()),
            };
            if !parsed_weekdays.contains(&day) {
                parsed_weekdays.push(day);
            }
        }
    }
    let end_date = repeat_until.map(parse_datetime).transpose()?;
    Ok(Some(Recurrence { frequency, interval: every.max(1), weekdays: parsed_weekdays, end_date }))
}

fn infer_format(path: &Path) -> std::result::Result<FileFormat, Box<dyn Error>> {
    match path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .as_deref()
    {
        Some("json") => Ok(FileFormat::Json),
        Some("csv") => Ok(FileFormat::Csv),
        Some("ics") => Ok(FileFormat::Ics),
        _ => Err("cannot infer format: specify --format json|csv|ics".into()),
    }
}

fn read_input(file: &str) -> std::result::Result<String, Box<dyn Error>> {
    if file == "-" {
        let mut data = String::new();
        std::io::stdin().read_to_string(&mut data)?;
        Ok(data)
    } else {
        Ok(std::fs::read_to_string(file)?)
    }
}

fn write_output(file: &str, data: &str) -> std::result::Result<(), Box<dyn Error>> {
    if file == "-" {
        std::io::stdout().write_all(data.as_bytes())?;
    } else {
        if let Some(parent) = Path::new(file).parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(file, data)?;
    }
    Ok(())
}

fn print_json<T: serde::Serialize>(value: &T) -> std::result::Result<(), Box<dyn Error>> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn format_task_line(task: &cosmic_planify_core::Task) -> String {
    let status = if task.completed { "x" } else { " " };
    let pin = if task.pinned { " *" } else { "" };
    let due = task
        .due_date
        .map(|dt| format!(" (due {})", dt.format("%Y-%m-%d %H:%M")))
        .unwrap_or_default();
    format!(
        "[{status}] {} {}{} [{}]{}",
        &task.id[..task.id.len().min(8)],
        task.content,
        due,
        task.priority.as_str(),
        pin
    )
}

fn format_task_details(task: &cosmic_planify_core::Task) -> String {
    let mut out = format!("{}\n", task.content);
    out.push_str(&format!("id: {}\n", task.id));
    out.push_str(&format!("project: {}\n", task.project_id));
    if let Some(section) = &task.section_id {
        out.push_str(&format!("section: {section}\n"));
    }
    out.push_str(&format!("priority: {}\n", task.priority.as_str()));
    if let Some(due) = task.due_date {
        out.push_str(&format!("due: {}\n", due.to_rfc3339()));
    }
    out.push_str(&format!("completed: {}\n", task.completed));
    out.push_str(&format!("pinned: {}\n", task.pinned));
    if !task.description.is_empty() {
        out.push_str(&format!("notes:\n{}\n", task.description));
    }
    out
}
