//! Commands that take a while: run off the main thread, followed through a
//! channel, and called off by name (`docs/app-commands.md`, "Commands that
//! take a while").

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};

use ember_core::error::{Error, Result};
use ember_job::render::{Cancel, cancelled};

use crate::kept::AppState;

/// How far a long command has got.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    /// 0 to 1, or `None` when it cannot be said.
    pub fraction: Option<f64>,
    /// What it is doing, in a few words.
    pub text: String,
}

/// Runs `work` on a thread of its own. It is told the task has been called
/// off by `cancel`, and stops at its next step; a task called off before it
/// began does not begin.
pub async fn run<T: Send + 'static>(
    app: AppHandle,
    task: String,
    progress: Channel<Progress>,
    text: &str,
    work: impl FnOnce(&AppState, Cancel<'_>) -> Result<T> + Send + 'static,
) -> Result<T> {
    // A channel the page has let go of is no reason to stop.
    let _ = progress.send(Progress {
        fraction: None,
        text: text.to_owned(),
    });
    let result = tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let cancel = || state.is_cancelled(&task);
        let result = if cancel() {
            Err(cancelled())
        } else {
            work(&state, &cancel)
        };
        state.forget_task(&task);
        result
    })
    .await
    .map_err(|error| Error::other("task", error.to_string()))?;
    if result.is_ok() {
        let _ = progress.send(Progress {
            fraction: Some(1.0),
            text: text.to_owned(),
        });
    }
    result
}

/// Asks a long command to stop. It fails when it has.
#[tauri::command(rename_all = "snake_case")]
pub fn task_cancel(state: State<'_, AppState>, task: String) {
    state.cancel(&task);
}
