//! The Emberline desktop app: a Tauri shell around the engine.
//!
//! The interface (React, in `app/src`) holds no engine logic. Everything it
//! needs comes through the commands defined here, which call the engine
//! crates (brief section 6). In Phase 0 there is one command, [`app_info`],
//! and one empty window.
//!
//! The app makes no network calls (brief section 9), and it is built so that
//! it cannot:
//!
//! - its content security policy allows only its own files and the bridge to
//!   this process, so a page can fetch, load or post nothing elsewhere;
//! - a guard keeps the window on the app's own pages (`may_navigate`);
//! - it has no HTTP, updater or shell permission;
//! - on Windows the web view is given a proxy address where nothing listens
//!   (`browser_arguments`), so whatever it sends arrives nowhere. WebView2
//!   needs this for two reasons, both measured (decision 17 in
//!   `docs/decisions.md`): it sends a navigation's request before it asks
//!   the guard, and it makes calls on its own account while an app is open.
//!
//! The tests at the end of this file hold the configuration to that, and the
//! smoke test (`app/tests/smoke/launch.mjs`) checks it in the running app.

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

/// Whether the window may load a page from `scheme://host`: only the app's
/// own pages, and under `tauri dev` (`dev`) the local server that the
/// interface is then served from.
fn may_navigate(scheme: &str, host: &str, dev: bool) -> bool {
    match scheme {
        "tauri" | "about" => true,
        "http" | "https" if host == "tauri.localhost" => true,
        "http" if dev && host == "localhost" => true,
        _ => false,
    }
}

/// Keeps the window on the app itself: if anything ever tries to load another
/// page into it, the load is refused, so the interface can never be replaced
/// by a web page.
///
/// On Windows this alone does not keep the request from being sent: WebView2
/// asks only once the request is on its way. `browser_arguments` sees to it
/// that the request arrives nowhere.
fn navigation_guard<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(|_webview, url| {
            may_navigate(url.scheme(), url.host_str().unwrap_or(""), tauri::is_dev())
        })
        .build()
}

/// An address on this computer where nothing listens (port 1 is assigned to
/// TCPMUX, a service long out of use). The Windows web view is told to send
/// everything through a proxy here, and so sends nothing anywhere.
#[cfg(target_os = "windows")]
const NOWHERE: &str = "http://127.0.0.1:1";

/// The arguments the Windows web view (WebView2) is started with.
///
/// They set [`NOWHERE`] as the proxy for every address, this computer's own
/// included, so a request the web view makes has nowhere to arrive: not one
/// that a page gets past the guard and the content security policy, and not
/// the calls the web view makes on its own account. The app's pages and the
/// bridge to this process are not requests in that sense; they are answered
/// inside the app and never come to the proxy setting.
///
/// Under `tauri dev` (`dev`) the interface comes from a local server, so
/// `localhost` is exempt there, and only there.
#[cfg(target_os = "windows")]
fn browser_arguments(dev: bool) -> String {
    // Giving the web view any arguments replaces the ones wry gives it by
    // default, so those are repeated. In wry's words (src/webview2/mod.rs)
    // they remove the "mini menu" and "smart screen"; the second is a
    // Microsoft service that addresses would be checked with. Compare this
    // list with wry's whenever Tauri is upgraded.
    let mut arguments =
        String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection");
    arguments.push_str(" --proxy-server=");
    arguments.push_str(NOWHERE);
    // Without this the web view would still reach this computer's own
    // addresses directly.
    arguments.push_str(" --proxy-bypass-list=<-loopback>");
    if dev {
        arguments.push_str(";localhost");
    }
    arguments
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
            // the window buttons itself (TitleBar.tsx). And no way out to the
            // network for the web view.
            #[cfg(target_os = "windows")]
            let window = {
                let dev = tauri::is_dev();
                let window = window
                    .decorations(false)
                    .additional_browser_args(&browser_arguments(dev));
                if dev {
                    // WebView2 refuses to start a web view on a data folder
                    // that another one is using with different arguments,
                    // and under `tauri dev` they do differ. With a folder of
                    // its own, the app under development starts while an
                    // installed copy is open, and the other way round.
                    use tauri::Manager;
                    window.data_directory(app.path().app_local_data_dir()?.join("dev"))
                } else {
                    window
                }
            };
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

    /// Every capability file, by name. Tauri puts in force whatever is in
    /// the `capabilities` folder, so the tests read the folder, not one file
    /// they know of. Anything there that is not a JSON file fails them: it
    /// would be in force and go unread here.
    fn capabilities() -> Vec<(String, serde_json::Value)> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&folder).expect("the capabilities folder") {
            let path = entry.expect("an entry of the folder").path();
            let name = path
                .file_name()
                .expect("a file name")
                .to_string_lossy()
                .into_owned();
            assert!(
                path.is_file() && name.ends_with(".json"),
                "{name} is not a JSON capability file"
            );
            let text = std::fs::read_to_string(&path).expect("a readable file");
            let capability = serde_json::from_str(&text)
                .unwrap_or_else(|error| panic!("{name} is not JSON: {error}"));
            found.push((name, capability));
        }
        assert!(!found.is_empty(), "no capability files");
        found
    }

    #[test]
    fn the_only_window_is_the_one_made_in_code() {
        assert_eq!(config()["app"]["windows"], serde_json::json!([]));
        for (name, capability) in capabilities() {
            assert_eq!(
                capability["windows"],
                serde_json::json!([MAIN_WINDOW]),
                "{name}"
            );
        }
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

    /// Nor may anything be given a permission that reaches the network or
    /// runs programs. A capability may grant Tauri's defaults for its own
    /// core and the handling of the window, nothing from a plugin, and
    /// nothing to a page that is not the app's.
    #[test]
    fn capabilities_grant_core_defaults_and_window_handling_only() {
        // The capabilities in force are the files in the folder: the
        // configuration neither picks among them nor adds its own.
        assert!(config()["app"]["security"].get("capabilities").is_none());
        for (name, capability) in capabilities() {
            assert!(capability.get("remote").is_none(), "{name}");
            assert!(capability.get("webviews").is_none(), "{name}");
            let permissions = capability["permissions"]
                .as_array()
                .unwrap_or_else(|| panic!("{name} lists no permissions"));
            for permission in permissions {
                let permission = permission
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: permissions are listed by name"));
                assert!(
                    permission == "core:default" || permission.starts_with("core:window:"),
                    "{name} grants {permission}"
                );
            }
        }
    }

    #[test]
    fn the_window_stays_on_the_app() {
        for dev in [false, true] {
            assert!(may_navigate("tauri", "localhost", dev));
            assert!(may_navigate("about", "", dev));
            assert!(may_navigate("http", "tauri.localhost", dev));
            assert!(may_navigate("https", "tauri.localhost", dev));
            assert!(!may_navigate("https", "example.com", dev));
            assert!(!may_navigate("http", "example.com", dev));
            assert!(!may_navigate("http", "127.0.0.1", dev));
            assert!(!may_navigate("file", "", dev));
            assert!(!may_navigate("https", "localhost", dev));
        }
        // The dev server is reachable under `tauri dev` only.
        assert!(may_navigate("http", "localhost", true));
        assert!(!may_navigate("http", "localhost", false));
    }

    /// The dev server the guard and the proxy setting make room for is the
    /// one the configuration names.
    #[test]
    fn the_dev_server_is_on_localhost() {
        let config = config();
        let dev_url = config["build"]["devUrl"].as_str().expect("a dev URL");
        assert!(dev_url.starts_with("http://localhost:"), "{dev_url}");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_web_view_is_given_no_way_out() {
        // The proxy is on this computer.
        assert!(NOWHERE.starts_with("http://127.0.0.1:"));

        let shipped = browser_arguments(false);
        let mut arguments: Vec<&str> = shipped.split(' ').collect();
        arguments.sort_unstable();
        assert_eq!(
            arguments,
            [
                // wry's defaults, kept.
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
                // No address is exempt, this computer's own included.
                "--proxy-bypass-list=<-loopback>",
                "--proxy-server=http://127.0.0.1:1",
            ]
        );

        // Under `tauri dev` the one exemption is the dev server's host.
        let dev = browser_arguments(true);
        assert_eq!(dev, shipped.replace("<-loopback>", "<-loopback>;localhost"));
    }

    #[test]
    fn the_bundle_identifier_follows_the_owners_convention() {
        assert_eq!(config()["identifier"], "us.darkstardev.emberline");
    }
}
