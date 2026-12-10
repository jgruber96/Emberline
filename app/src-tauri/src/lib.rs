//! The Emberline desktop app: a Tauri shell around the engine.
//!
//! The interface (React, in `app/src`) holds no engine logic. Everything it
//! needs comes through the commands defined here, which call the engine
//! crates (brief section 6). So far there is one, [`app_info`]: the others
//! the interface calls are listed in `docs/app-commands.md` and are answered
//! by a stand-in inside the interface (`app/src/mock`) until Phase 2 writes
//! them here. The tests at the end of this file hold what that stand-in
//! copies from `ember-core` to `ember-core`.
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
//! - it has no HTTP, updater or shell permission;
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
use tauri::{WebviewUrl, WebviewWindowBuilder};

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
        .invoke_handler(tauri::generate_handler![app_info])
        .setup(|app| {
            // The window is made here rather than in tauri.conf.json so that
            // its title comes from the one constant that holds the name.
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
    /// here. Phase 2 will wire the app to the whole engine; this is what
    /// reminds it to widen the rule.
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

    /// One of the stand-in engine's data files (`app/src/mock/data`), as JSON.
    fn stand_in(name: &str) -> serde_json::Value {
        let path = crate_folder().join("../src/mock/data").join(name);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name} is not JSON: {error}"))
    }

    /// Until Phase 2 the interface is answered by a stand-in for the engine.
    /// Where the stand-in repeats something `ember-core` defines, it must be
    /// `ember-core`'s own: the screens are built on these values, and they
    /// are what the real commands will return. To bring a file up to date,
    /// write it again from the command line (`profile show --json`,
    /// `materials list --json`, `materials do-not-laser --json`).
    #[test]
    fn the_stand_ins_machine_profile_is_the_built_in_one() {
        let copy: ember_core::MachineProfile =
            serde_json::from_value(stand_in("profile.json")).expect("a machine profile");
        assert_eq!(copy, ember_core::MachineProfile::xtool_s1());
    }

    #[test]
    fn the_stand_ins_materials_are_the_built_in_ones() {
        let copy: Vec<ember_core::Material> =
            serde_json::from_value(stand_in("materials.json")).expect("a list of materials");
        assert_eq!(copy, ember_core::Material::builtin());
    }

    #[test]
    fn the_stand_ins_do_not_laser_list_is_the_engines() {
        use ember_core::safety;
        let copy = stand_in("do-not-laser.json");
        assert_eq!(copy["sources_read"], safety::SOURCES_READ);
        assert_eq!(
            copy["materials"],
            serde_json::to_value(safety::DO_NOT_LASER).unwrap()
        );
        assert_eq!(
            copy["sources"],
            serde_json::to_value(safety::SOURCES).unwrap()
        );
        let keys: Vec<&String> = copy.as_object().expect("a table").keys().collect();
        assert_eq!(keys, ["materials", "sources", "sources_read"]);
    }

    /// The lists the stand-in offers (`core-choices.json`) are the ones
    /// `ember-core` defines, in its order, with its names and its facts. A
    /// name here begins with a capital, since it is shown on its own.
    #[test]
    fn the_stand_ins_choices_are_the_ones_the_core_defines() {
        use ember_core::machine::SpotOrientation;
        use ember_core::{
            BurnResult, LaserKind, LineInterval, MaterialFamily, Operation, RotaryMode, SourceKind,
        };
        use serde_json::{json, to_value};

        fn capitalized(label: &str) -> String {
            let mut letters = label.chars();
            match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            }
        }

        let copy = stand_in("core-choices.json");
        let keys: Vec<&String> = copy.as_object().expect("a table").keys().collect();
        assert_eq!(
            keys,
            [
                "burn_results",
                "laser_kinds",
                "lines_per_cm",
                "material_families",
                "operations",
                "rotary_modes",
                "source_kinds",
                "spot_orientations"
            ]
        );

        assert_eq!(copy["source_kinds"], to_value(SourceKind::ALL).unwrap());
        assert_eq!(copy["burn_results"], to_value(BurnResult::ALL).unwrap());
        assert_eq!(
            copy["spot_orientations"],
            to_value([
                SpotOrientation::Unconfirmed,
                SpotOrientation::LongAxisAlongX,
                SpotOrientation::LongAxisAlongY,
            ])
            .unwrap()
        );

        let families: Vec<serde_json::Value> = MaterialFamily::ALL
            .iter()
            .map(|family| {
                json!({
                    "id": family,
                    "name": family.label(),
                    "typical_burn_result": family.typical_burn_result(),
                    "typical_lasers": family.typical_lasers(),
                })
            })
            .collect();
        assert_eq!(copy["material_families"], json!(families));

        let lasers: Vec<serde_json::Value> = LaserKind::ALL
            .iter()
            .map(|kind| json!({ "id": kind, "name": capitalized(kind.label()) }))
            .collect();
        assert_eq!(copy["laser_kinds"], json!(lasers));

        let modes: Vec<serde_json::Value> = RotaryMode::ALL
            .iter()
            .map(|mode| json!({ "id": mode, "name": capitalized(mode.label()) }))
            .collect();
        assert_eq!(copy["rotary_modes"], json!(modes));

        let operations: Vec<serde_json::Value> = Operation::ALL
            .iter()
            .map(|operation| {
                json!({
                    "id": operation,
                    "name": capitalized(operation.label()),
                    "raster": operation.is_raster(),
                    "needs_line_interval": operation.needs_line_interval(),
                })
            })
            .collect();
        assert_eq!(copy["operations"], json!(operations));

        assert_eq!(
            copy["lines_per_cm"],
            json!({
                "least": LineInterval::OFFERED_LINES_PER_CM.start(),
                "most": LineInterval::OFFERED_LINES_PER_CM.end(),
            })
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
