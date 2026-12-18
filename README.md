# Cosmic Planify

A native [COSMIC Desktop](https://github.com/pop-os/cosmic-epoch) task and
project manager written in Rust with [libcosmic](https://github.com/pop-os/libcosmic).

Cosmic Planify is an independent, local-first desktop task manager with its
own application identity: `io.github.yshngg.cosmic-planify`. It uses a clean
SQLite schema and supports versioned JSON backups plus CSV and ICS
import/export.

## Features

- **Local-only and offline**: SQLite database under
  `~/.local/share/io.github.yshngg.cosmic-planify/database.db`.
- **Task views**: Inbox, Today, Scheduled, Completed, projects, and labels.
- **Organization**: projects with list and board layouts, collapsible section
  groups in both list and board views, labels, priorities, pinned tasks, due
  dates, and deadlines.
- **Task editor**: COSMIC context drawer with multi-line Markdown notes and
  preview toggle, subtasks, reminders, and attachment metadata management,
  with multi-select bulk complete/delete, task right-click context menus,
  manual drag-and-drop or arrow-key reordering, and board drag-and-drop
  between sections.
- **Quick add**: natural-language syntax for projects (`#project`), labels
  (`@label`), priorities (`!high`), dates/times, and recurring rules, available
  in both the desktop UI and `cosmic-planify-cli task quick-add`.
- **COSMIC-native UI**: context drawers, dialog overlays, settings page with
  persisted start-view selection, project/label manager dialogs, header
  actions, icon navigation sidebar, quick due-date shortcuts, and scheduled
  views with a calendar date filter grouped by overdue, today, tomorrow, this
  week, and later.
- **Recurring tasks**: daily, weekly, monthly, and yearly rules.
- **Reminders**: absolute or relative to due date, desktop notifications over
  D-Bus while the app is running, with a settings toggle.
- **Import/export**: COSMIC dialog and CLI JSON backup/restore, CSV, and ICS
  (VTODO/VEVENT) interchange.
- **Completed tasks manager**: COSMIC dialog to restore or delete completed
  tasks and clear all completed items.
- **XDG Portal attachments**: pick attachments with the native file chooser
  portal and open them from the task drawer.
- **Shortcuts**: `Ctrl+N` new task, `Ctrl+F` search, `Ctrl+,` settings,
  `Ctrl+Q` quit, and `Escape` closes the active drawer or dialog.
- **CLI**: `cosmic-planify-cli` operates on the same local database.
- **Translations**: gettext PO catalogs in `po/` loaded at runtime.
- **License**: GPL-3.0-or-later.

## Workspace

```text
crates/
  core/   # domain models, SQLite migrations/store, import/export, i18n
  cli/    # cosmic-planify-cli
  ui/     # cosmic-planify libcosmic application
data/     # desktop entry, AppStream metainfo, icons, screenshots
po/       # gettext translation catalogs
```

## Build

Requirements:

- Rust 1.93 or newer (libcosmic currently requires it)
- A C compiler and linker
- Wayland/X11 and xkbcommon development libraries
- `pkg-config`

```sh
cargo build --release
cargo test --workspace
cargo fmt --all -- --check
```

Run the desktop application:

```sh
cargo run -p cosmic-planify
```

Run the CLI:

```sh
cargo run -p cosmic-planify-cli -- task add "Buy milk" --due 2026-12-20
cargo run -p cosmic-planify-cli -- task list
```

Set `COSMIC_PLANIFY_DB=/path/to/test.db` to use an alternate database in the UI.
Set `COSMIC_PLANIFY_PO_DIR=/path/to/po` to override the translation catalog
location.

## CLI quick reference

```sh
cosmic-planify-cli task add <content> [--project P] [--section S] [--due DT]
    [--deadline DT] [--priority none|low|medium|high|urgent]
    [--label L]... [--note TEXT] [--pinned]
    [--recurrence daily|weekly|monthly|yearly] [--every N]
cosmic-planify-cli task list [--view all|inbox|today|upcoming|completed]
    [--project P] [--label L] [--search TEXT] [--sort manual|due|priority|created|alpha]
cosmic-planify-cli task show <id>
cosmic-planify-cli task edit <id> [--content TEXT] [--note TEXT] [--priority P]
    [--due DT|--clear-due] [--project P] [--section S] [--label L]...
cosmic-planify-cli task done <id> [--undo]
cosmic-planify-cli task delete <id>
cosmic-planify-cli project add <name> [--color C] [--view-style list|board]
cosmic-planify-cli project list
cosmic-planify-cli project delete <id|name>
cosmic-planify-cli section add <project> <name>
cosmic-planify-cli section list <project>
cosmic-planify-cli label add <name> [--color C]
cosmic-planify-cli label list
cosmic-planify-cli reminder add <task> [--at DT | --offset-minutes N]
cosmic-planify-cli reminder due [--now DT]
cosmic-planify-cli export <file.json|file.csv|file.ics> [--format json|csv|ics]
cosmic-planify-cli import <file.json|file.csv|file.ics> [--format json|csv|ics]
```

Most commands accept `--json` for machine-readable output. `--db PATH` selects
a database file. Export/import accept `-` for stdin/stdout.

## Data compatibility

- Own clean schema with versioned migrations (`PRAGMA user_version`).
- JSON backup format version 1 with projects, sections, labels, tasks,
  subtasks, labels, reminders, attachments, and settings.
- CSV preserves descriptions, project/section names, labels, priorities,
  dates, completion, pinning, and parent links.
- ICS uses VTODO entries with standard fields plus `X-COSMIC-*` extension
  fields for project, section, recurrence, deadline, and pinning. External
  VTODO/VEVENT entries can be imported as tasks.

## Packaging

The Flatpak manifest is in `build-aux/flatpak/`. AppStream metadata and
desktop files are in `data/`. See [docs/flathub.md](docs/flathub.md) for the
Flathub submission checklist.

## License

Licensed under GPL-3.0-or-later. See [LICENSE](LICENSE). Translation
contributor credits are preserved in the PO catalog headers.
