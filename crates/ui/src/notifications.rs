use chrono::{DateTime, Utc};
use cosmic_planify_core::Result;

use crate::state::AppState;

pub trait Notifier {
    fn notify(&mut self, content: &str);
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DbusNotifier;

impl Notifier for DbusNotifier {
    fn notify(&mut self, content: &str) {
        let _ = notify_rust::Notification::new()
            .appname("Cosmic Planify")
            .summary("Cosmic Planify")
            .body(content)
            .timeout(notify_rust::Timeout::Milliseconds(5000))
            .show();
    }
}

/// Deliver all reminders due at `now`, mark them as fired, and return how many
/// notifications were produced. Completed tasks are ignored by the store.
pub fn process_due_reminders(
    state: &mut AppState,
    now: DateTime<Utc>,
    notifier: &mut impl Notifier,
) -> Result<usize> {
    let due = state.due_reminders(now)?;
    if !state.notifications_enabled() {
        for (reminder, _) in due {
            state.fire_reminder(&reminder.id, now)?;
        }
        return Ok(0);
    }
    let count = due.len();
    for (reminder, task) in due {
        notifier.notify(&task.content);
        state.fire_reminder(&reminder.id, now)?;
    }
    Ok(count)
}
