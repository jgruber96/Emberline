//! The Emberline desktop app: a Tauri shell around the engine.
//!
//! The interface (React, in `app/src`) holds no engine logic. Everything it
//! needs comes through the commands defined here, which call the engine
//! crates (brief section 6); `docs/app-commands.md` describes each. A job
//! goes through `ember-job`, as it does on the command line (decision 25).
//!
//! - [`reference`]: the lists offered, the machine profile, the
//!   preferences, the materials and the do-not-laser list;
//! - [`job`]: the system's dialogs, pictures, and the job from draft to
//!   files;
//! - [`calibration`]: the cards and the import check;
//! - [`logbook`]: what worked, in the owner's folder;
//! - [`tasks`]: how a command that takes a while is followed and called
//!   off;
//! - [`kept`] and [`files`]: what is kept, where, and how files are
//!   written;
//! - [`webview`]: the window brought back when its web view's own process
//!   ends;
//! - [`dropped`]: a picture dropped on the window.
//!
//! The app makes no network calls (brief section 9). Five things stand in
//! the way of one being made by mistake, three of them here:
//!
//! - its content security policy allows only its own files and the bridge to
//!   this process, so a page can fetch, load or post nothing elsewhere;
//! - the page itself cancels a navigation that would leave the app, before
//!   anything is begun (`app/src/lib/stay.ts`);
//! - a guard here refuses a foreign page that the page did not stop
//!   (`may_navigate`);
//! - it has no HTTP, updater or shell permission, and of the dialog
//!   plugin's commands the page is granted none: the dialogs are opened
//!   from this side, by `picture_choose` and the like;
//! - on Windows the web view's requests are sent to a proxy address where
//!   nothing listens (`browser_arguments`). WebView2 needs this for two
//!   reasons, both measured: it sends a navigation's request without waiting
//!   for the guard's answer, and it makes calls on its own account while an
//!   app is open.
//!
//! Decision 17 in `docs/decisions.md` has the measurements and says what
//! these do not cover. The tests at the end of this file hold the
//! configuration to them, and the smoke test (`app/tests/smoke/launch.mjs`)
//! checks the running app.

use serde::Serialize;
use tauri::{AppHandle, Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub mod calibration;
pub mod dropped;
pub mod files;
pub mod job;
pub mod kept;
pub mod logbook;
pub mod reference;
pub mod tasks;
pub mod webview;

use kept::AppState;
use webview::Restarts;

// The smoke test's build opens a debugging port in the web view. A build
// that ships must never have one.
#[cfg(all(feature = "smoke-test", not(debug_assertions)))]
compile_error!(
    "the `smoke-test` feature is for the smoke test's debug build and must not be in a release build"
);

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
    /// What the app could not read of what it keeps, each a sentence. It
    /// started all the same, from the built-in values.
    pub notes: Vec<String>,
    /// How many times this run the window was restarted because its web
    /// view's own process ended ([`webview`]). What the page held then was
    /// lost.
    pub window_restarts: u32,
}

impl AppInfo {
    /// The names and versions of this build, with `notes`.
    pub fn current(notes: Vec<String>) -> Self {
        Self {
            name: ember_core::APP_NAME,
            version: env!("CARGO_PKG_VERSION"),
            engine_version: ember_core::ENGINE_VERSION,
            notes,
            window_restarts: 0,
        }
    }
}

/// Names and versions, for the interface to show.
#[tauri::command(rename_all = "snake_case")]
fn app_info(state: State<'_, AppState>, restarts: State<'_, Restarts>) -> AppInfo {
    let mut info = AppInfo::current(
        state
            .unread()
            .iter()
            .map(|reason| {
                format!(
                    "{reason}. {} started from its built-in values; saving writes the file again.",
                    ember_core::APP_NAME
                )
            })
            .collect(),
    );
    info.window_restarts = restarts.count();
    info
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
/// It is the second line, behind the page's own refusal
/// (`app/src/lib/stay.ts`), and on Windows it is the weaker one: WebView2
/// lets the request go while it waits for the answer here, which is why
/// `browser_arguments` sees to it that the request arrives nowhere. And on a
/// PC with an overlay tool hooked into the web view, a refusal here has been
/// seen to end the web view (decision 17).
fn navigation_guard<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(|_webview, url| {
            may_navigate(url.scheme(), url.host_str().unwrap_or(""), tauri::is_dev())
        })
        .build()
}

/// An address on this computer where nothing is expected to listen: port 1
/// is assigned to TCPMUX, a service long out of use. The Windows web view is
/// given it as its proxy.
#[cfg(target_os = "windows")]
const NOWHERE: &str = "http://127.0.0.1:1";

/// The arguments the Windows web view (WebView2) is started with.
///
/// They make [`NOWHERE`] the proxy for every address, this computer's own
/// included, so a request the web view sends through its proxy has nowhere
/// to arrive. That is the road taken by the two kinds of request that the
/// guard and the content security policy cannot stop: a navigation's, which
/// WebView2 sends before the guard has answered, and the web view's own. The
/// app's pages and the bridge to this process are answered inside the app
/// and never come to the proxy setting.
///
/// - `dev`: under `tauri dev` the interface comes from a local server, so
///   `localhost` is exempt there, and only there.
/// - `for_smoke_test`: the smoke test's build asks for a debugging port, on
///   one the system picks. It has to be asked for here: a web view whose app
///   runs elevated, as everything does on a CI runner, takes its arguments
///   from the app alone.
#[cfg(target_os = "windows")]
fn browser_arguments(dev: bool, for_smoke_test: bool) -> String {
    // Giving the web view any arguments replaces the ones wry gives it by
    // default, so those are repeated first (wry 0.58, src/webview2/mod.rs).
    // The features turned off are, in wry's words, the "mini menu" and
    // "smart screen", the second being a Microsoft service that addresses
    // would be checked with. The autoplay switch is there because wry's
    // `autoplay` is on unless an app turns it off, and Tauri leaves it on.
    // Compare these two with wry's whenever Tauri is upgraded.
    let mut arguments = String::from(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
         --autoplay-policy=no-user-gesture-required",
    );
    arguments.push_str(" --proxy-server=");
    arguments.push_str(NOWHERE);
    // Without this the web view would still reach this computer's own
    // addresses directly.
    arguments.push_str(" --proxy-bypass-list=<-loopback>");
    if dev {
        arguments.push_str(";localhost");
    }
    if for_smoke_test {
        arguments.push_str(" --remote-debugging-port=0");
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
        // The system's file dialogs, opened from this side only.
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            reference::choices,
            reference::profile_get,
            reference::profile_check,
            reference::profile_save,
            reference::profile_reset,
            reference::preferences_get,
            reference::preferences_save,
            reference::materials_list,
            reference::material_save,
            reference::material_delete,
            reference::material_check,
            reference::do_not_laser_list,
            job::picture_choose,
            job::text_file_choose,
            job::folder_choose,
            job::source_open,
            job::source_close,
            job::job_new,
            job::job_check,
            job::job_preview,
            job::trace_inspect,
            job::trace_find_page,
            job::subject_find,
            job::fonts_list,
            job::names_import,
            job::job_export_plan,
            job::job_export,
            calibration::calibration_cards,
            calibration::calibration_card_preview,
            calibration::calibration_card_export,
            calibration::calibration_photo_view,
            calibration::calibration_find_card,
            calibration::calibration_read_photo,
            calibration::calibration_read_steps,
            calibration::import_checks,
            calibration::import_files_export,
            logbook::logbook_list,
            logbook::logbook_save,
            logbook::logbook_delete,
            logbook::logbook_set_photo,
            tasks::task_cancel,
        ])
        .setup(|app| {
            // What is kept lives in the app's own data folder; a fresh
            // installation keeps its logbook among the owner's documents,
            // where it can be backed up, until the owner chooses another
            // folder (brief, open question 5).
            let paths = app.path();
            let data = paths.app_data_dir()?;
            let logbook = paths
                .document_dir()
                .unwrap_or_else(|_| data.clone())
                .join(ember_core::APP_NAME)
                .join("Logbook");
            app.manage(AppState::load(data, &logbook));
            app.manage(Restarts::default());
            open_main_window(app.handle())?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the app could not start")
        .run(|app, event| {
            // The window was closed to be made again, because its web view's
            // browser process ended (`webview`): its closing is not the end
            // of the app, and the new window is made now that the old one
            // has gone. Any other closing ends the app as before.
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
                && app.state::<Restarts>().take_renewal()
            {
                api.prevent_exit();
                let app = app.clone();
                std::thread::spawn(move || {
                    if open_main_window(&app).is_err() {
                        webview::give_up(&app);
                    }
                });
            }
        });
}

/// Makes the app's one window, and on Windows listens for its web view's
/// processes ending. The window is made here rather than in tauri.conf.json
/// so that its title comes from the one constant that holds the name; and
/// it is made by this function alone, at the start and whenever it is made
/// again, so that it is always made with the same guards.
fn open_main_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let window = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::default())
        .title(ember_core::APP_NAME)
        .inner_size(1280.0, 800.0)
        .min_inner_size(960.0, 600.0);
    // Windows: no native frame; the interface draws the title bar and
    // the window buttons itself (TitleBar.tsx). And the web view is
    // started with a proxy that leads nowhere.
    #[cfg(target_os = "windows")]
    let window = {
        let dev = tauri::is_dev();
        let window = window
            .decorations(false)
            .additional_browser_args(&browser_arguments(dev, cfg!(feature = "smoke-test")));
        if dev {
            // WebView2 refuses to start a web view on a data folder
            // that another one is using with different arguments,
            // and under `tauri dev` they do differ. With a folder of
            // its own, the app under development starts while an
            // installed copy is open, and the other way round.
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
    let window = window.build()?;
    // Tauri's own handling of a drop is left on, as it is by default: the
    // system's drop reaches this side, and never the web view, which would
    // load a dropped file as a page.
    dropped::listen(&window);
    // Without the listener the app runs as it did before there was one, so
    // failing to attach it is no reason not to start.
    #[cfg(target_os = "windows")]
    let _ = webview::listen::attach(&window);
    Ok(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> serde_json::Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json is JSON")
    }

    #[test]
    fn app_info_reports_the_engine() {
        let info = AppInfo::current(Vec::new());
        assert_eq!(info.name, ember_core::APP_NAME);
        assert_eq!(info.engine_version, ember_core::ENGINE_VERSION);
        assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(
            serde_json::to_value(&info).unwrap(),
            serde_json::json!({
                "name": ember_core::APP_NAME,
                "version": env!("CARGO_PKG_VERSION"),
                "engine_version": ember_core::ENGINE_VERSION,
                "notes": [],
                "window_restarts": 0,
            })
        );
    }

    /// Every command the interface calls is answered here, and nothing
    /// else is: the list in `docs/app-commands.md` is the one the handler
    /// is built from. (`app/tests/commands.test.ts` holds the document to
    /// `engine.ts`.)
    #[test]
    fn every_documented_command_is_answered() {
        let documented: std::collections::BTreeSet<String> =
            include_str!("../../../docs/app-commands.md")
                .lines()
                .filter_map(|line| line.strip_prefix("#### `"))
                .filter_map(|rest| rest.strip_suffix('`'))
                .map(str::to_owned)
                .collect();
        let source = include_str!("lib.rs");
        let start = source.find("generate_handler![").expect("the handler");
        let end = start + source[start..].find(']').expect("the end of the handler");
        let answered: std::collections::BTreeSet<String> = source[start..end]
            .trim_start_matches("generate_handler![")
            .split(',')
            .map(|path| {
                path.trim()
                    .rsplit("::")
                    .next()
                    .unwrap_or_default()
                    .to_owned()
            })
            .filter(|name| !name.is_empty())
            .collect();
        assert_eq!(answered, documented);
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

    /// The folder of this crate, where Tauri looks for its configuration.
    fn crate_folder() -> &'static std::path::Path {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
    }

    /// The names of the entries of `folder`.
    fn names_in(folder: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
            .map(|entry| {
                let name = entry.expect("an entry of the folder").file_name();
                name.to_string_lossy().into_owned()
            })
            .collect();
        names.sort();
        names
    }

    /// The tests here read `tauri.conf.json`. Tauri would merge a platform's
    /// own file into it (`tauri.windows.conf.json`, `Tauri.linux.toml` and
    /// the like), and would take a `Tauri.toml` in its place, without these
    /// tests seeing either. So there must be no such file.
    #[test]
    fn the_configuration_is_one_file() {
        let found: Vec<String> = names_in(crate_folder())
            .into_iter()
            .filter(|name| name.to_lowercase().starts_with("tauri."))
            .collect();
        assert_eq!(found, ["tauri.conf.json"]);
    }

    /// The smoke test builds the app with one more configuration file, and
    /// what it checks is only worth as much as that build is the app. The
    /// file may give the build its own identifier and nothing else.
    #[test]
    fn the_smoke_tests_configuration_changes_the_identifier_only() {
        let smoke: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/smoke/tauri.smoke.json"))
                .expect("tauri.smoke.json is JSON");
        let keys: Vec<&String> = smoke.as_object().expect("a table").keys().collect();
        assert_eq!(keys, ["identifier"]);
        let own = config()["identifier"]
            .as_str()
            .expect("an identifier")
            .to_owned();
        assert_eq!(smoke["identifier"], format!("{own}.smoke"));
    }

    /// Every capability file, by its path within `capabilities`. Tauri puts
    /// in force every JSON, JSON5 and TOML file in that folder and the
    /// folders inside it, so the tests read them all rather than the one
    /// they know of. A JSON5 or TOML file fails them, because they could not
    /// read it. Other files are no more to Tauri than they are here.
    fn capabilities() -> Vec<(String, serde_json::Value)> {
        fn collect(folder: &std::path::Path, within: &str, found: &mut Vec<(String, String)>) {
            for name in names_in(folder) {
                let path = folder.join(&name);
                let shown = format!("{within}{name}");
                if path.is_dir() {
                    collect(&path, &format!("{shown}/"), found);
                } else if within.ends_with("schemas/") {
                    // Tauri leaves out what lies in a folder of this name.
                } else if name.ends_with(".json") {
                    let text = std::fs::read_to_string(&path).expect("a readable file");
                    found.push((shown, text));
                } else {
                    assert!(
                        !name.ends_with(".json5") && !name.ends_with(".toml"),
                        "{shown}: write capabilities as JSON, so that the tests can read them"
                    );
                }
            }
        }
        let mut files = Vec::new();
        collect(&crate_folder().join("capabilities"), "", &mut files);
        assert!(!files.is_empty(), "no capability files");
        files
            .into_iter()
            .map(|(name, text)| {
                let capability = serde_json::from_str(&text)
                    .unwrap_or_else(|error| panic!("{name} is not JSON: {error}"));
                (name, capability)
            })
            .collect()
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
    ///
    /// The dialog plugin (decision 17, as the owner allowed it in Phase 2)
    /// is no exception: the dialogs are opened by this side's commands, so
    /// the page needs none of the plugin's own, and is given none.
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
    fn the_web_view_is_given_a_proxy_that_leads_nowhere() {
        // The proxy is on this computer.
        assert!(NOWHERE.starts_with("http://127.0.0.1:"));

        let shipped = browser_arguments(false, false);
        let mut arguments: Vec<&str> = shipped.split(' ').collect();
        arguments.sort_unstable();
        assert_eq!(
            arguments,
            [
                // The two that wry would give by default (wry 0.58.2).
                "--autoplay-policy=no-user-gesture-required",
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection",
                // No address is exempt, this computer's own included.
                "--proxy-bypass-list=<-loopback>",
                "--proxy-server=http://127.0.0.1:1",
            ]
        );

        // Under `tauri dev` the one exemption is the dev server's host.
        assert_eq!(
            browser_arguments(true, false),
            shipped.replace("<-loopback>", "<-loopback>;localhost")
        );

        // The smoke test's build has a debugging port besides, and is
        // otherwise the app as shipped.
        assert_eq!(
            browser_arguments(false, true),
            format!("{shipped} --remote-debugging-port=0")
        );
    }

    /// The debugging port comes with a feature that nothing turns on but the
    /// smoke test's own build command. (A release build with it does not
    /// compile; see the top of this file.)
    #[test]
    fn the_debugging_port_is_never_on_by_default() {
        let manifest = include_str!("../Cargo.toml");
        assert!(manifest.contains("\nsmoke-test = []\n"));
        assert!(
            !manifest.contains("\ndefault ="),
            "a default feature set could turn `smoke-test` on"
        );
    }

    #[test]
    fn the_bundle_identifier_follows_the_owners_convention() {
        assert_eq!(config()["identifier"], "us.darkstardev.emberline");
    }

    /// The Windows installer reaches nothing on the network (decision 26):
    /// it does not fetch the WebView2 runtime, it checks for it as
    /// Microsoft says and stops if it is missing, and it installs for the
    /// user alone, with the third-party notices beside the app.
    #[test]
    fn the_installer_fetches_nothing_and_carries_the_notices() {
        let bundle = &config()["bundle"];
        let windows = &bundle["windows"];
        assert_eq!(
            windows["webviewInstallMode"],
            serde_json::json!({ "type": "skip" })
        );
        assert_eq!(windows["nsis"]["installMode"], "currentUser");
        assert_eq!(windows["nsis"]["installerHooks"], "./windows/hooks.nsh");
        // Nothing else that could download or update: no updater, no
        // bootstrapper, no settings for WiX.
        let keys: Vec<&String> = windows.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["nsis", "webviewInstallMode"]);
        assert!(config()["plugins"].is_null());

        let hooks = std::fs::read_to_string(crate_folder().join("windows/hooks.nsh")).unwrap();
        assert!(hooks.contains("{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"));
        assert!(hooks.contains(r#"HKLM "SOFTWARE\WOW6432Node\${EMBERLINE_WEBVIEW2_KEY}""#));
        assert!(hooks.contains(r#"HKCU "Software\${EMBERLINE_WEBVIEW2_KEY}""#));
        assert!(hooks.contains(r#""0.0.0.0""#) && hooks.contains("Abort"));

        assert_eq!(
            bundle["resources"],
            serde_json::json!({ "notices/THIRD-PARTY-NOTICES.txt": "THIRD-PARTY-NOTICES.txt" })
        );
        let notices =
            std::fs::read_to_string(crate_folder().join("notices/THIRD-PARTY-NOTICES.txt"))
                .unwrap();
        assert!(notices.starts_with(&format!("Third-party notices for {}", ember_core::APP_NAME)));
        for name in ["SIL OPEN FONT LICENSE", "\ntauri ", "\nserde ", "\nreact "] {
            assert!(notices.contains(name), "the notices do not mention {name}");
        }
    }

    /// The workspace crates a manifest depends on: the `ember-*` names in
    /// its `[dependencies]` table. Crates used only by tests do not count.
    fn workspace_dependencies(manifest: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut in_dependencies = false;
        for line in manifest.lines().map(str::trim) {
            if line.starts_with('[') {
                in_dependencies = line == "[dependencies]";
            } else if in_dependencies
                && let Some((name, _)) = line.split_once('=')
                && name.trim().starts_with("ember-")
            {
                found.push(name.trim().to_owned());
            }
        }
        found
    }

    /// CI runs the app's jobs only for a change to something the app is
    /// built from (`.github/scripts/changed-areas.sh`; decision 14). That
    /// list has to name every workspace crate the app depends on, directly
    /// or through another, or a change to one of them would not be checked
    /// here.
    #[test]
    fn the_ci_rules_name_every_crate_the_app_is_built_from() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read = |path: std::path::PathBuf| {
            std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        };
        let script = read(root.join(".github/scripts/changed-areas.sh"));
        let rule = script
            .lines()
            .find(|line| line.starts_with("APP=("))
            .expect("the script has a line that begins APP=(");
        assert!(rule.contains("'app/*'"), "{rule}");

        let mut needed = std::collections::BTreeSet::new();
        let mut to_visit = workspace_dependencies(include_str!("../Cargo.toml"));
        while let Some(name) = to_visit.pop() {
            if needed.insert(name.clone()) {
                let manifest = read(root.join("crates").join(&name).join("Cargo.toml"));
                to_visit.extend(workspace_dependencies(&manifest));
            }
        }
        assert!(
            needed.contains("ember-core"),
            "the app is built on ember-core: {needed:?}"
        );
        for name in &needed {
            assert!(
                rule.contains(&format!("'crates/{name}/*'")) || rule.contains("'crates/*'"),
                "the app depends on {name}, which the app's CI rule does not name: {rule}"
            );
        }
    }

    /// One of the test double's data files (`app/tests/double/data`), as
    /// JSON.
    fn double(name: &str) -> serde_json::Value {
        let path = crate_folder().join("../tests/double/data").join(name);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is not JSON: {error}"))
    }

    /// The interface's tests are answered by a test double
    /// (`app/tests/double`). Where it repeats what the engine answers, it
    /// must be the engine's own, or the screens would be tested against
    /// values the app never sees. Set `EMBERLINE_WRITE_DOUBLE=1` to write
    /// the lists again from the engine; the profile and the materials are
    /// written by the command line (`profile show --json`,
    /// `materials list --json`).
    #[test]
    fn the_doubles_data_is_the_engines() {
        // The profile and the materials are compared as what they are, so
        // that 498 and 498.0 are the same width.
        let profile: ember_core::MachineProfile =
            serde_json::from_value(double("profile.json")).expect("a machine profile");
        assert_eq!(profile, ember_core::MachineProfile::xtool_s1());
        let materials: Vec<ember_core::Material> =
            serde_json::from_value(double("materials.json")).expect("a list of materials");
        assert_eq!(materials, ember_core::Material::builtin());

        let engine = [
            (
                "choices.json",
                serde_json::to_value(reference::choices_now()).unwrap(),
            ),
            (
                "do-not-laser.json",
                serde_json::to_value(reference::do_not_laser_list()).unwrap(),
            ),
        ];
        let write = std::env::var_os("EMBERLINE_WRITE_DOUBLE").is_some();
        for (name, value) in engine {
            if write {
                let path = crate_folder().join("../tests/double/data").join(name);
                let text = serde_json::to_string_pretty(&value).unwrap()
                    + "
";
                std::fs::write(&path, text).unwrap();
            }
            assert_eq!(
                double(name),
                value,
                "{name} differs from the engine's; EMBERLINE_WRITE_DOUBLE=1 writes it again"
            );
        }
    }

    /// The `key = value` lines of the tables whose headers are
    /// `[<prefix>rust]` and `[<prefix>clippy]`, as `table.key` to value.
    fn lints(manifest: &str, prefix: &str) -> std::collections::BTreeMap<String, String> {
        let mut found = std::collections::BTreeMap::new();
        let mut table: Option<String> = None;
        for line in manifest.lines().map(str::trim) {
            if line.starts_with('[') {
                table = line
                    .strip_prefix('[')
                    .and_then(|rest| rest.strip_suffix(']'))
                    .and_then(|name| name.strip_prefix(prefix))
                    .filter(|name| ["rust", "clippy"].contains(name))
                    .map(str::to_owned);
            } else if !line.is_empty()
                && !line.starts_with('#')
                && let (Some(table), Some((key, value))) = (&table, line.split_once('='))
            {
                found.insert(format!("{table}.{}", key.trim()), value.trim().to_owned());
            }
        }
        found
    }

    /// The shell writes its lints out because it needs one of them weaker
    /// (decision 29): `unsafe_code` is "deny" here, so the three calls to
    /// WebView2 can be allowed by name. Written out, the two copies could
    /// drift apart unnoticed; this is what notices.
    #[test]
    fn the_lints_are_the_workspaces_but_for_the_one_about_unsafe_code() {
        let workspace = lints(include_str!("../../../Cargo.toml"), "workspace.lints.");
        let own = lints(include_str!("../Cargo.toml"), "lints.");
        assert!(workspace.len() >= 7, "the workspace's lints: {workspace:?}");
        assert_eq!(
            workspace.get("rust.unsafe_code").map(String::as_str),
            Some("\"forbid\"")
        );
        assert_eq!(
            own.get("rust.unsafe_code").map(String::as_str),
            Some("\"deny\"")
        );
        let without_unsafe = |mut lints: std::collections::BTreeMap<String, String>| {
            lints.remove("rust.unsafe_code");
            lints
        };
        assert_eq!(without_unsafe(own), without_unsafe(workspace));
    }

    #[test]
    fn a_drop_on_the_window_is_heard_here_and_never_by_the_web_view() {
        // Tauri's own handling of a drop is what keeps a dropped file from
        // the web view: with it on, wry tells WebView2 to take no drop from
        // outside (`SetAllowExternalDrop(false)`) and the system hands every
        // drop to this side. Turning it off would give drops to the web view.
        let source = include_str!("lib.rs");
        let code = &source[..source.find("#[cfg(test)]").expect("the tests")];
        assert!(!code.contains(concat!("disable_", "drag_drop_handler")));
        let opening = &code[code.find("fn open_main_window").expect("the window")..];
        assert!(opening.contains("dropped::listen(&window);"));
    }

    /// The allowance is for the calls to WebView2 and nothing else: two
    /// `unsafe` blocks, in `webview.rs`, in its Windows listener.
    #[test]
    fn unsafe_code_is_allowed_for_webview2_alone() {
        let source = crate_folder().join("src");
        let mut allowances = Vec::new();
        for name in names_in(&source) {
            if name.ends_with(".rs") {
                let text = std::fs::read_to_string(source.join(&name)).unwrap();
                let count = text.matches("allow(unsafe_code)").count();
                if count > 0 {
                    allowances.push((name, count));
                }
            }
        }
        // This file names the attribute in its tests, and allows nothing.
        allowances.retain(|(name, _)| name != "lib.rs");
        assert_eq!(allowances, [("webview.rs".to_owned(), 2)]);
        let webview = include_str!("webview.rs");
        let listener = webview
            .find("pub mod listen")
            .expect("the Windows listener");
        let tests = webview.find("mod tests").expect("the tests");
        for (at, _) in webview.match_indices("allow(unsafe_code)") {
            assert!(
                at > listener && at < tests,
                "an allowance outside the listener"
            );
        }
        assert!(
            !include_str!("lib.rs")
                .split("#[cfg(test)]")
                .next()
                .unwrap()
                .contains("unsafe"),
            "lib.rs has unsafe code outside its tests"
        );
    }

    #[test]
    fn workspace_dependencies_are_read_from_the_dependencies_table_alone() {
        let manifest = "\
[package]
name = \"x\"

[dependencies]
ember-core = { workspace = true }
ember-export={ workspace = true }
serde = { workspace = true }

[dev-dependencies]
ember-fixtures = { workspace = true }
";
        assert_eq!(
            workspace_dependencies(manifest),
            ["ember-core", "ember-export"]
        );
    }
}
