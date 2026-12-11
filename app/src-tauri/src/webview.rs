//! Bringing the window back when its web view's own process ends.
//!
//! The interface runs in a web view, and on Windows that is WebView2, whose
//! pages run in processes of their own. If one of those processes ends, the
//! app's process lives on, and without this the window would stay empty
//! until the app was started again (decision 17 has the cause seen on the
//! development PC). WebView2 says so through its `ProcessFailed` event, which
//! Tauri does not pass on, so the app listens for it itself (decision 29).
//!
//! What to do is Microsoft's advice ("Handling process-related events in
//! WebView2", Microsoft Learn, read 2026-12-11):
//!
//! - the **browser process** ended: every web view it held is closed, and has
//!   to be made again. Here the window is closed and made again, with the
//!   same label, the same arguments and the same data folder;
//! - the **page's own process** (the main frame's renderer) ended: WebView2
//!   puts an error page in its place, and the page is loaded again;
//! - **any other process** (the GPU's, a utility's and the like): WebView2
//!   recovers by itself, and nothing is done. Nor for an *unresponsive*
//!   page, which WebView2 reports every few seconds while a script is busy:
//!   the app's long work runs on the Rust side, so a page that does not
//!   answer is busy, and loading it again would throw away the job.
//!
//! The page that comes back is the app's first page, and what it held of the
//! job in progress is gone; `app_info` tells it how many times the window was
//! restarted, and it says so. Should the web view keep ending, three restarts
//! within a minute are the last: the app then says plainly that it cannot
//! show its window, in the system's own message box, and closes.
//!
//! Nothing here touches the five guards of decision 17: the window is made
//! by the one function that made it in the first place
//! ([`crate::open_main_window`]), with the same arguments and the same
//! navigation guard.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Which of the web view's processes ended, as WebView2's
/// `COREWEBVIEW2_PROCESS_FAILED_KIND` tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failed {
    /// The browser process, which holds every web view (kind 0).
    Browser,
    /// The process of the page itself, its main frame (kind 1).
    Page,
    /// Any other: an unresponsive page (2), a frame within the page (3), or
    /// a helper process that WebView2 starts again itself (4 to 9, and any
    /// kind added after these).
    Other,
}

impl Failed {
    /// The process named by WebView2's number for it.
    pub fn from_kind(kind: i32) -> Self {
        match kind {
            0 => Self::Browser,
            1 => Self::Page,
            _ => Self::Other,
        }
    }
}

/// What is done about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    /// Nothing: WebView2 recovers by itself, or there is nothing to recover.
    Nothing,
    /// The page is loaded again.
    Reload,
    /// The window is closed and made again.
    NewWindow,
    /// The web view has ended too often: the app says so and closes.
    GiveUp,
}

/// How many restarts are allowed within [`WITHIN`] before the app gives up.
pub const LIMIT: usize = 3;

/// The span within which [`LIMIT`] restarts are allowed.
pub const WITHIN: Duration = Duration::from_secs(60);

/// What the app has done about its web view this run.
#[derive(Debug, Default)]
pub struct Restarts {
    /// When each recent restart was made, oldest first.
    recent: Mutex<VecDeque<Instant>>,
    /// How many restarts were made this run.
    total: AtomicU32,
    /// Whether the window is being made again: its closing is then not the
    /// end of the app.
    renewing: AtomicBool,
    /// Whether the app has given up: it says so once, however many more of
    /// the web view's processes end while it does.
    given_up: AtomicBool,
}

impl Restarts {
    /// Decides what to do about a process that ended at `now`, and counts
    /// it if it is a restart.
    pub fn decide(&self, failed: Failed, now: Instant) -> Recovery {
        let wanted = match failed {
            Failed::Browser => Recovery::NewWindow,
            Failed::Page => Recovery::Reload,
            Failed::Other => return Recovery::Nothing,
        };
        let mut recent = self
            .recent
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Under the lock, so that two at once cannot both give up.
        if self.given_up.load(Ordering::SeqCst) {
            return Recovery::Nothing;
        }
        while recent
            .front()
            .is_some_and(|&then| now.saturating_duration_since(then) >= WITHIN)
        {
            recent.pop_front();
        }
        if recent.len() >= LIMIT {
            self.given_up.store(true, Ordering::SeqCst);
            return Recovery::GiveUp;
        }
        recent.push_back(now);
        self.total.fetch_add(1, Ordering::SeqCst);
        if wanted == Recovery::NewWindow {
            self.renewing.store(true, Ordering::SeqCst);
        }
        wanted
    }

    /// How many times the window was restarted this run.
    pub fn count(&self) -> u32 {
        self.total.load(Ordering::SeqCst)
    }

    /// Whether the window that has just closed is being made again; asking
    /// answers once.
    pub fn take_renewal(&self) -> bool {
        self.renewing.swap(false, Ordering::SeqCst)
    }
}

/// What the system's message box says when the app gives up.
pub fn giving_up_message() -> String {
    format!(
        "{name}'s window stopped working {LIMIT} times within a minute, and could not be shown again. \
         {name} will close now. If this keeps happening, a program that loads itself into others \
         (an overlay or screen recorder, for example) may be the cause.",
        name = ember_core::APP_NAME
    )
}

/// Listens for the web view's processes ending (Windows, WebView2).
#[cfg(target_os = "windows")]
pub mod listen {
    use tauri::{AppHandle, Manager, WebviewWindow};
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PROCESS_FAILED_KIND;
    use webview2_com::ProcessFailedEventHandler;

    use super::{Failed, Recovery, Restarts};

    /// Has WebView2 tell the app when one of `window`'s processes ends, and
    /// recovers as [`Restarts::decide`] says.
    pub fn attach(window: &WebviewWindow) -> tauri::Result<()> {
        let app = window.app_handle().clone();
        window.with_webview(move |platform| {
            let controller = platform.controller();
            let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(args) = args {
                    #[allow(unsafe_code)]
                    // SAFETY: `args` is the live event argument WebView2
                    // passed to this handler, and `kind` is a valid place
                    // for the answer.
                    unsafe {
                        args.ProcessFailedKind(&mut kind)?;
                    }
                }
                recover(&app, Failed::from_kind(kind.0));
                Ok(())
            }));
            register(&controller, &handler);
        })
    }

    /// Adds `handler` to the web view `controller` holds. Failing that, the
    /// app runs as it did before this existed.
    fn register(
        controller: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller,
        handler: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ProcessFailedEventHandler,
    ) {
        let mut token = 0_i64;
        // SAFETY: this runs on the web view's own thread, inside
        // `with_webview`, where `controller` is the live controller wry
        // made. `CoreWebView2` and `add_ProcessFailed` are plain COM calls
        // on it; `token` is a valid place for the registration's number.
        // The handler is reference-counted by COM and lives as long as the
        // web view holds it.
        #[allow(unsafe_code)]
        let _ = unsafe {
            controller
                .CoreWebView2()
                .and_then(|core| core.add_ProcessFailed(handler, &mut token))
        };
    }

    /// Does what `failed` calls for. Never inside WebView2's own call: the
    /// work is handed to another thread, as Microsoft asks, and Tauri takes
    /// it back to the window's thread in good order.
    fn recover(app: &AppHandle, failed: Failed) {
        let restarts = app.state::<Restarts>();
        let decision = restarts.decide(failed, std::time::Instant::now());
        let app = app.clone();
        match decision {
            Recovery::Nothing => {}
            Recovery::Reload => {
                std::thread::spawn(move || {
                    if let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) {
                        let _ = window.reload();
                    }
                });
            }
            Recovery::NewWindow => {
                // The window is closed here and made again once it has gone
                // (`crate::run`, on `ExitRequested`), since two windows
                // cannot share its label.
                std::thread::spawn(move || {
                    if let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) {
                        let _ = window.destroy();
                    }
                });
            }
            Recovery::GiveUp => {
                std::thread::spawn(move || super::give_up(&app));
            }
        }
    }
}

/// Says in the system's own message box that the window cannot be shown,
/// and closes the app.
pub fn give_up(app: &tauri::AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    app.dialog()
        .message(giving_up_message())
        .title(ember_core::APP_NAME)
        .kind(MessageDialogKind::Error)
        .blocking_show();
    app.exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_process_is_named_as_webview2_numbers_it() {
        // COREWEBVIEW2_PROCESS_FAILED_KIND, as webview2-com-sys 0.39 gives it.
        assert_eq!(Failed::from_kind(0), Failed::Browser);
        assert_eq!(Failed::from_kind(1), Failed::Page);
        for kind in [2, 3, 4, 5, 6, 7, 8, 9, 10, -1] {
            assert_eq!(Failed::from_kind(kind), Failed::Other, "kind {kind}");
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_numbers_are_webview2s_own() {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        assert_eq!(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED.0, 0);
        assert_eq!(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED.0, 1);
        assert_eq!(
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE.0,
            2
        );
        assert_eq!(
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED.0,
            3
        );
        assert_eq!(COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED.0, 6);
    }

    #[test]
    fn the_browser_ending_makes_a_new_window_and_the_page_ending_a_reload() {
        let restarts = Restarts::default();
        let now = Instant::now();
        assert!(!restarts.take_renewal());
        assert_eq!(restarts.decide(Failed::Page, now), Recovery::Reload);
        assert!(!restarts.take_renewal(), "a reload keeps the window");
        assert_eq!(restarts.decide(Failed::Browser, now), Recovery::NewWindow);
        assert!(
            restarts.take_renewal(),
            "the window's closing is not the end"
        );
        assert!(!restarts.take_renewal(), "and only that one closing");
        assert_eq!(restarts.count(), 2);
    }

    #[test]
    fn what_webview2_recovers_by_itself_is_left_to_it_and_not_counted() {
        let restarts = Restarts::default();
        let now = Instant::now();
        for _ in 0..10 {
            assert_eq!(restarts.decide(Failed::Other, now), Recovery::Nothing);
        }
        assert_eq!(restarts.count(), 0);
        assert!(!restarts.take_renewal());
    }

    #[test]
    fn three_restarts_within_a_minute_are_the_last() {
        let restarts = Restarts::default();
        let start = Instant::now();
        for second in 0..3 {
            let at = start + Duration::from_secs(second * 10);
            assert_ne!(restarts.decide(Failed::Browser, at), Recovery::GiveUp);
            assert!(restarts.take_renewal());
        }
        let fourth = start + Duration::from_secs(40);
        assert_eq!(restarts.decide(Failed::Browser, fourth), Recovery::GiveUp);
        assert!(!restarts.take_renewal(), "giving up makes no new window");
        // It gives up once: what ends while it says so is left alone, even
        // a minute later, since the app is closing.
        assert_eq!(restarts.decide(Failed::Page, fourth), Recovery::Nothing);
        let later = fourth + WITHIN * 2;
        assert_eq!(restarts.decide(Failed::Browser, later), Recovery::Nothing);
        assert!(!restarts.take_renewal());
        assert_eq!(restarts.count(), 3);
    }

    #[test]
    fn restarts_a_minute_apart_go_on_for_as_long_as_needed() {
        let restarts = Restarts::default();
        let start = Instant::now();
        for minute in 0..10 {
            let at = start + WITHIN * minute;
            assert_eq!(restarts.decide(Failed::Browser, at), Recovery::NewWindow);
        }
        assert_eq!(restarts.count(), 10);
    }

    #[test]
    fn giving_up_says_why_plainly() {
        let message = giving_up_message();
        assert!(message.starts_with(ember_core::APP_NAME));
        assert!(message.contains("3 times within a minute"));
        assert!(message.contains("will close now"));
    }
}
