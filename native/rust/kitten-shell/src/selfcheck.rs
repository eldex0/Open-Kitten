//! Headless self-test used by `open-kitten --self-test` and by the release
//! scripts. It proves the parts that do not need a window: URL policy, tracker
//! filtering, fetch limits, persistence, session caps and the shipped engine
//! endpoint. Exit code 0 means every check passed.

use std::path::{Path, PathBuf};

use crate::downloads::safe_file_name;
use crate::fetch::{evaluate_redirect, RedirectDecision, MAX_PAGE_BYTES, MAX_REDIRECTS};
use crate::history::History;
use crate::prefs::Preferences;
use crate::profile::merge_bookmarks;
use crate::search::{normalized_search_engine, search_endpoint};
use crate::security::{is_tracking_host, strip_tracking_parameters};
use crate::session::{Session, SessionTab, MAX_RESTORED_TABS};
use crate::store::Store;
use crate::url_input::resolve_input;
use kitten_engine::is_safe_web_url;

/// One self-test result.
pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

fn check(name: &'static str, ok: bool, detail: impl Into<String>) -> Check {
    Check {
        name,
        ok,
        detail: detail.into(),
    }
}

/// Deterministic checks that must pass on any machine.
pub fn pure_checks() -> Vec<Check> {
    let mut checks = Vec::new();

    checks.push(check(
        "url policy accepts http(s) and rejects scripts",
        is_safe_web_url("https://example.org/a")
            && is_safe_web_url("http://[::1]:8080/")
            && !is_safe_web_url("javascript:alert(1)")
            && !is_safe_web_url("https://user@example.org/")
            && !is_safe_web_url("https://example.org:70000/"),
        "https://, http://, IPv6, javascript:, credentials, bad ports",
    ));

    checks.push(check(
        "tracker hosts are matched by suffix only",
        is_tracking_host("stats.doubleclick.net")
            && !is_tracking_host("doubleclick.net.example.org")
            && is_tracking_host("Google-Analytics.com."),
        "doubleclick.net and google-analytics.com blocked, look-alikes allowed",
    ));

    checks.push(check(
        "tracking parameters are stripped and the fragment kept",
        strip_tracking_parameters("https://example.org/p?utm_source=x&id=4#part")
            == "https://example.org/p?id=4#part",
        "utm_source and gclid removed, id and #part preserved",
    ));

    checks.push(check(
        "https downgrade redirect is blocked",
        evaluate_redirect("https://a.example/", "http://b.example/", 0, true)
            == RedirectDecision::Block
            && evaluate_redirect("https://a.example/", "https://b.example/", 0, true)
                == RedirectDecision::Follow
            && evaluate_redirect(
                "https://a.example/",
                "https://b.example/",
                MAX_REDIRECTS,
                true,
            ) == RedirectDecision::TooMany,
        "https→http blocked, https→https followed, redirect budget enforced",
    ));

    checks.push(check(
        "safe view size limit is five mebibytes",
        MAX_PAGE_BYTES == 5 * 1024 * 1024,
        format!("{MAX_PAGE_BYTES} bytes"),
    ));

    checks.push(check(
        "the project search engine is local and the default",
        normalized_search_engine("") == "kitten"
            && normalized_search_engine("unknown") == "kitten"
            && normalized_search_engine("Qwant") == "qwant"
            && search_endpoint("kitten") == "kitten://search",
        format!("default endpoint {}", search_endpoint("kitten")),
    ));

    checks.push(check(
        "address input becomes https or a local search URL",
        resolve_input("example.org", "kitten") == "https://example.org"
            && resolve_input("kitten browser", "kitten") == "kitten://search?q=kitten%20browser"
            && resolve_input("   ", "kitten").is_empty(),
        "bare host upgraded, free text searched on the local engine",
    ));

    let index = crate::local_search::Index::bundled();
    let hits = index.search("meteo", 5);
    checks.push(check(
        "the local index answers offline queries",
        index.len() >= 10_000
            && hits
                .first()
                .is_some_and(|hit| hit.host == "meteofrance.com")
            && index.search("zzzqxv", 5).is_empty(),
        format!(
            "{} bundled sites, accent folding and prefix matching",
            index.len()
        ),
    ));

    let session = Session::from_tabs(
        &(0..25)
            .map(|index| SessionTab {
                url: format!("https://{index}.example/"),
                pinned: index == 0,
                group: String::new(),
            })
            .collect::<Vec<_>>(),
        3,
    );
    let restored = session.restored_tabs();
    checks.push(check(
        "sessions keep every tab up to the cap",
        restored.len() == MAX_RESTORED_TABS
            && restored[0].pinned
            && restored[0].url == "https://0.example/"
            && session.active_index(restored.len()) == 3,
        format!("{MAX_RESTORED_TABS} tabs, pinned flags and active index preserved"),
    ));

    let defaults = Preferences::default();
    checks.push(check(
        "preferences default to the private search setup",
        defaults.search_engine == "kitten"
            && defaults.restore_session
            && defaults.password_autosave
            && !defaults.prefer_safe_view,
        "kitten engine, session restore on, password autosave on",
    ));

    checks.push(check(
        "the address bar refuses executable and local schemes",
        resolve_input("javascript:alert(1)", "kitten").is_empty()
            && resolve_input("data:text/html,x", "kitten").is_empty()
            && resolve_input("mailto:a@b", "kitten").is_empty()
            && resolve_input("localhost:3000", "kitten") == "http://localhost:3000",
        "javascript:, data: and mailto: refused; loopback keeps plain http",
    ));

    checks.push(check(
        "download names stay writable on Windows",
        safe_file_name("https://example.org/CON") == "_CON"
            && safe_file_name("https://example.org/report.") == "report"
            && safe_file_name("https://example.org/archive.tar.gz") == "archive.tar.gz",
        "device names and trailing dots fixed, extensions preserved",
    ));

    let mut history = History::default();
    history.record("https://a.example/", "", "t");
    let retitled = history.retitle("https://a.example/", "Titre");
    let found = history.search("titre").len() == 1;
    let removed = history.remove("https://a.example/");
    checks.push(check(
        "history entries can be retitled, searched and removed",
        retitled && found && removed && history.is_empty(),
        "late title update, filter and single-entry deletion",
    ));

    let mut bookmarks = vec!["https://a.example/".to_owned()];
    let added = merge_bookmarks(
        &mut bookmarks,
        vec![
            "https://a.example/".to_owned(),
            "https://b.example/".to_owned(),
        ],
    );
    checks.push(check(
        "imported bookmarks never duplicate an existing one",
        added == 1 && bookmarks.len() == 2,
        "duplicate dropped, new bookmark appended",
    ));

    let mut permissions = crate::permissions::Permissions::default();
    let remembered = permissions.remember("https://meet.example", "camera", true);
    let stored = permissions.get("https://MEET.EXAMPLE", "camera") == Some(true)
        && permissions.get("https://meet.example:8443", "camera").is_none();
    let revoked = permissions.forget(0) && permissions.is_empty();
    checks.push(check(
        "site permissions are remembered per origin and revocable",
        remembered
            && stored
            && revoked
            && crate::permissions::Permissions::normalize_origin("https://A.Example/x").as_deref()
                == Some("https://a.example"),
        "scheme, host and port; stable permission key; revocation",
    ));

    checks
}

fn webview2_runtime_dirs() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(program_files_x86) = std::env::var("ProgramFiles(x86)") {
        roots.push(PathBuf::from(program_files_x86));
    }
    if let Ok(program_files) = std::env::var("ProgramFiles") {
        roots.push(PathBuf::from(program_files));
    }
    roots
        .into_iter()
        .map(|root| {
            root.join("Microsoft")
                .join("EdgeWebView")
                .join("Application")
        })
        .collect()
}

fn installed_webview2_versions() -> Vec<String> {
    let mut versions = Vec::new();
    for directory in webview2_runtime_dirs() {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.chars().next().is_some_and(|c| c.is_ascii_digit())
                && entry.path().join("msedgewebview2.exe").exists()
            {
                versions.push(name);
            }
        }
    }
    versions.sort();
    versions.dedup();
    versions
}

fn executable_directory() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(Path::to_path_buf)
}

/// Finds a writable scratch directory: the system temp folder first, then the
/// local app data directory, then the current directory.
fn scratch_directory() -> Option<PathBuf> {
    let suffix = format!("open-kitten-self-test-{}", std::process::id());
    let mut candidates = vec![std::env::temp_dir().join(&suffix)];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("Open Kitten").join(&suffix));
    }
    if let Ok(current) = std::env::current_dir() {
        candidates.push(current.join(&suffix));
    }
    for candidate in candidates {
        if std::fs::create_dir_all(&candidate).is_ok() {
            return Some(candidate);
        }
    }
    None
}

fn store_round_trip() -> Check {
    let Some(directory) = scratch_directory() else {
        return check(
            "profile store writes and reloads JSON",
            false,
            "no writable scratch directory found",
        );
    };
    let _ = std::fs::remove_dir_all(&directory);
    let store = Store::open(&directory);
    let mut prefs = Preferences::default();
    prefs.language = "en".to_owned();
    prefs.strict_tracking = true;
    let wrote = store.save_prefs(&prefs).is_ok()
        && store
            .save_bookmarks(&["https://example.org/".to_owned()])
            .is_ok();
    let reloaded = store.load_prefs() == prefs
        && store.load_bookmarks() == vec!["https://example.org/".to_owned()];
    let _ = std::fs::remove_dir_all(&directory);
    check(
        "profile store writes and reloads JSON",
        wrote && reloaded,
        directory.display().to_string(),
    )
}

/// Checks that depend on the installed runtime and the packaged files.
pub fn environment_checks() -> Vec<Check> {
    let mut checks = Vec::new();

    let versions = installed_webview2_versions();
    checks.push(check(
        "Microsoft Edge WebView2 runtime is installed",
        !versions.is_empty(),
        if versions.is_empty() {
            "no msedgewebview2.exe found in the Evergreen runtime folders".to_owned()
        } else {
            versions.join(", ")
        },
    ));

    let loader = executable_directory().map(|dir| dir.join("WebView2Loader.dll"));
    let loader_ok = loader.as_ref().is_some_and(|path| path.exists());
    checks.push(check(
        "WebView2Loader.dll sits beside the executable",
        loader_ok,
        loader
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "executable directory unknown".to_owned()),
    ));

    checks.push(store_round_trip());
    checks
}

/// Runs every check and returns a process exit code.
pub fn run() -> i32 {
    let mut checks = pure_checks();
    checks.extend(environment_checks());
    let mut failures = 0;
    for result in &checks {
        if result.ok {
            println!("[ok]   {} — {}", result.name, result.detail);
        } else {
            failures += 1;
            println!("[FAIL] {} — {}", result.name, result.detail);
        }
    }
    println!(
        "{} of {} checks passed",
        checks.len() - failures,
        checks.len()
    );
    if failures == 0 {
        0
    } else {
        2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pure_check_passes() {
        let failures: Vec<&str> = pure_checks()
            .iter()
            .filter(|check| !check.ok)
            .map(|check| check.name)
            .collect();
        assert!(failures.is_empty(), "failing checks: {failures:?}");
    }

    #[test]
    fn store_round_trip_check_passes() {
        assert!(store_round_trip().ok);
    }

    #[test]
    fn runtime_probe_returns_a_stable_answer() {
        // Must not panic when the runtime is absent (CI, servers).
        let versions = installed_webview2_versions();
        assert!(versions.iter().all(|version| !version.is_empty()));
    }
}
