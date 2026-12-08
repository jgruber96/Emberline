//! The Emberline desktop app: a Tauri shell around the engine.
//!
//! The interface (React, in `app/src`) holds no engine logic. Everything it
//! needs comes through the commands defined here, which call the engine
//! crates (brief section 6). In Phase 0 there is one command, [`app_info`],
//! and one empty window.
//!
//! The app makes no network calls: its content security policy allows only
//! its own files and the bridge to this process, a guard refuses to load any
//! other page into the window, and it has no HTTP, updater or shell
//! permission. The tests at the end of this file hold the configuration to
//! that.

use serde::Serialize;
use tauri::{WebviewUrl, WebviewWindowBuilder};

/// The label of the main window, which `capabilities/default.json` grants its
/// permissions to.
pub const MAIN_WINDOW: &str = "main";

/// What the interface is told about the app it is running in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfo {
    /// The product's display name.
    pub name: &'static str,
    /// The app's version.
    pub version: &'static str,
    /// The engine's version.
    pub engine_version: &'static str,
}

impl AppInfo {
    /// The names and versions of this build.
    pub const fn current() -> Self {
        Self {
            name: ember_core::APP_NAME,
            version: env!("CARGO_PKG_VERSION"),
            engine_version: ember_core::ENGINE_VERSION,
        }
    }
}

/// Names and versions, for the interface to show.
#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo::current()
}

/// Whether the window may load `url`: only the app's own pages, and in a
/// debug build the local dev server.
fn may_navigate(scheme: &str, host: &str) -> bool {
    match scheme {
        "tauri" | "about" => true,
        "http" | "https" if host == "tauri.localhost" => true,
        "http" if cfg!(debug_assertions) && host == "localhost" => true,
        _ => false,
    }
}

/// Keeps the window on the app itself: if anything ever tries to load another
/// page into it, the load is refused, so the interface can never be replaced
/// by a web page.
fn navigation_guard<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(|_webview, url| may_navigate(url.scheme(), url.host_str().unwrap_or("")))
        .build()
}

/// Starts the app and runs it until its window is closed.
///
/// # Panics
///
/// Panics if the app cannot start, which leaves nothing to fall back to.
pub fn run() {
    tauri::Builder::default()
        .plugin(navigation_guard())
        .invoke_handler(tauri::generate_handler![app_info])
        .setup(|app| {
            // The window is made here rather than in tauri.conf.json so that
            // its title comes from the one constant that holds the name.
            let window = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::default())
                .title(ember_core::APP_NAME)
                .inner_size(1280.0, 800.0)
                .min_inner_size(960.0, 600.0);
            // Windows: no native frame; the interface draws the title bar and
            // the window buttons itself (TitleBar.tsx).
            #[cfg(target_os = "windows")]
            let window = window.decorations(false);
            // macOS: a see-through title bar, so the app's background runs to
            // the top edge and the traffic lights float over the toolbar.
            #[cfg(target_os = "macos")]
            let window = window
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
            window.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the app could not start");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> serde_json::Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json is JSON")
    }

    #[test]
    fn app_info_reports_the_engine() {
        let info = app_info();
        assert_eq!(info.name, ember_core::APP_NAME);
        assert_eq!(info.engine_version, ember_core::ENGINE_VERSION);
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(
            serde_json::to_value(&info).unwrap(),
            serde_json::json!({
                "name": ember_core::APP_NAME,
                "version": env!("CARGO_PKG_VERSION"),
                "engine_version": ember_core::ENGINE_VERSION,
            })
        );
    }

    /// The product name is written in two places: `ember_core::APP_NAME`,
    /// which all Rust code uses, and `productName` here, which Tauri reads as
    /// static JSON and the interface is built from. A rename changes both;
    /// this test fails if only one was changed.
    #[test]
    fn the_product_name_is_the_one_in_the_core() {
        assert_eq!(config()["productName"], ember_core::APP_NAME);
    }

    #[test]
    fn the_version_comes_from_cargo_alone() {
        // No `version` in the config: Tauri then uses the crate's, which is
        // the workspace's.
        assert!(config().get("version").is_none());
    }

    #[test]
    fn the_only_window_is_the_one_made_in_code() {
        assert_eq!(config()["app"]["windows"], serde_json::json!([]));
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(capability["windows"], serde_json::json!([MAIN_WINDOW]));
    }

    /// The shipped app makes no network calls (brief section 9). Its content
    /// security policy must name no remote origin at all.
    #[test]
    fn the_content_security_policy_allows_no_remote_origin() {
        let config = config();
        let csp = config["app"]["security"]["csp"]
            .as_object()
            .expect("the CSP is a table");
        assert_eq!(csp["default-src"], "'self'");
        let allowed = [
            "'self'",
            "'none'",
            "'unsafe-inline'",
            "data:",
            "blob:",
            "ipc:",
            "http://ipc.localhost",
        ];
        for (directive, sources) in csp {
            for source in sources
                .as_str()
                .expect("a CSP directive is a string")
                .split_whitespace()
            {
                assert!(allowed.contains(&source), "{directive} allows {source}");
            }
        }
        // Scripts in particular: the app's own files and nothing else.
        assert_eq!(csp["script-src"], "'self'");
        assert_eq!(csp["connect-src"], "'self' ipc: http://ipc.localhost");
    }

    /// Nor may the window be given a permission that reaches the network or
    /// runs programs: window handling only.
    #[test]
    fn the_window_has_window_permissions_only() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        for permission in capability["permissions"].as_array().unwrap() {
            let permission = permission.as_str().expect("permissions are listed by name");
            assert!(
                permission == "core:default" || permission.starts_with("core:window:"),
                "{permission} is not a window permission"
            );
        }
    }

    #[test]
    fn the_window_stays_on_the_app() {
        assert!(may_navigate("tauri", "localhost"));
        assert!(may_navigate("about", ""));
        assert!(may_navigate("http", "tauri.localhost"));
        assert!(may_navigate("https", "tauri.localhost"));
        assert!(!may_navigate("https", "example.com"));
        assert!(!may_navigate("http", "example.com"));
        assert!(!may_navigate("file", ""));
        assert!(!may_navigate("https", "localhost"));
        // The dev server is reachable from a debug build only.
        assert_eq!(may_navigate("http", "localhost"), cfg!(debug_assertions));
    }

    #[test]
    fn the_bundle_identifier_follows_the_owners_convention() {
        assert_eq!(config()["identifier"], "us.darkstardev.emberline");
    }
}
