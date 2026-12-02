//! Open Kitten installer.
//!
//! Installs the browser into `%LOCALAPPDATA%\Programs\OpenKitten`, creates a
//! Start Menu shortcut and registers an entry in the Windows uninstall list, so
//! the browser no longer needs Inno Setup or any other external tool to ship.
//!
//! The payload is embedded when the release browser was built first; otherwise
//! the installer uses the `open-kitten.exe` and `WebView2Loader.dll` sitting
//! next to it (portable-payload mode).
//!
//! Usage:
//!   OpenKitten-Setup.exe              install
//!   OpenKitten-Setup.exe --check      verify the payload and print the plan
//!   OpenKitten-Setup.exe --uninstall  remove files, shortcut and entry
//!   OpenKitten-Setup.exe --dir <path> install to another directory

use std::path::{Path, PathBuf};
use std::process::Command;

const APP_NAME: &str = "Open Kitten";
const APP_VERSION: &str = "2.0.0";
const BROWSER_FILE: &str = "OpenKitten.exe";
const LOADER_FILE: &str = "WebView2Loader.dll";
const SETUP_FILE: &str = "OpenKitten-Setup.exe";
const SHORTCUT_NAME: &str = "Open Kitten.lnk";
const UNINSTALL_KEY: &str =
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OpenKitten";

/// The release binary, compiled in when it exists at build time.
#[cfg(embedded_payload)]
static EMBEDDED_BROWSER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/open-kitten.exe"));
/// The WebView2 loader, compiled in when it exists at build time.
#[cfg(embedded_payload)]
static EMBEDDED_LOADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/WebView2Loader.dll"));

/// The files to write, already named as they will be installed.
struct Payload {
    origin: &'static str,
    files: Vec<(String, Vec<u8>)>,
}

impl Payload {
    /// The payload compiled into this executable, when the release browser was
    /// built before the installer.
    fn embedded() -> Option<Payload> {
        #[cfg(embedded_payload)]
        {
            return Some(Payload {
                origin: "embedded",
                files: vec![
                    (BROWSER_FILE.to_owned(), EMBEDDED_BROWSER.to_vec()),
                    (LOADER_FILE.to_owned(), EMBEDDED_LOADER.to_vec()),
                ],
            });
        }
        #[cfg(not(embedded_payload))]
        {
            None
        }
    }

    /// The payload sitting next to the installer.
    #[allow(dead_code)]
    fn beside(directory: &Path) -> Result<Payload, String> {
        let mut files = Vec::new();
        for (source, target) in [
            ("open-kitten.exe", BROWSER_FILE),
            (LOADER_FILE, LOADER_FILE),
        ] {
            let path = directory.join(source);
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            files.push((target.to_owned(), bytes));
        }
        Ok(Payload {
            origin: "portable",
            files,
        })
    }

    fn total_bytes(&self) -> usize {
        self.files.iter().map(|(_, bytes)| bytes.len()).sum()
    }

    fn describe(&self) -> String {
        format!(
            "{} payload, {} file(s), {:.1} MiB",
            self.origin,
            self.files.len(),
            self.total_bytes() as f64 / (1024.0 * 1024.0)
        )
    }
}

/// `%LOCALAPPDATA%\Programs\OpenKitten`.
fn default_target() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join("OpenKitten")
}

/// `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Open Kitten.lnk`.
fn start_menu_shortcut() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(SHORTCUT_NAME)
}

fn quote(path: &Path) -> String {
    // PowerShell single-quoted strings escape a quote by doubling it.
    path.display().to_string().replace('\'', "''")
}

fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(arguments)
        .status()
        .map_err(|error| format!("cannot start {program}: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

fn create_shortcut(link: &Path, executable: &Path) -> Result<(), String> {
    if let Some(parent) = link.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let working = executable.parent().unwrap_or(Path::new("."));
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');\
         $s.TargetPath='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Save()",
        quote(link),
        quote(executable),
        quote(working),
        quote(executable)
    );
    run(
        "powershell",
        &["-NoProfile", "-NonInteractive", "-Command", &script],
    )
}

fn write_uninstall_entry(target: &Path) -> Result<(), String> {
    let executable = target.join(BROWSER_FILE);
    let setup = target.join(SETUP_FILE);
    let entries = [
        ("DisplayName", APP_NAME.to_owned()),
        ("DisplayVersion", APP_VERSION.to_owned()),
        ("Publisher", APP_NAME.to_owned()),
        ("InstallLocation", target.display().to_string()),
        ("DisplayIcon", executable.display().to_string()),
        ("UninstallString", format!("\"{}\" --uninstall", setup.display())),
        ("NoModify", "1".to_owned()),
        ("NoRepair", "1".to_owned()),
    ];
    run("reg", &["add", UNINSTALL_KEY, "/f"])?;
    for (name, value) in entries {
        run(
            "reg",
            &[
                "add", UNINSTALL_KEY, "/v", name, "/t", "REG_SZ", "/d", &value, "/f",
            ],
        )?;
    }
    Ok(())
}

fn remove_uninstall_entry() -> Result<(), String> {
    run("reg", &["delete", UNINSTALL_KEY, "/f"])
}

fn install(target: &Path, payload: &Payload) -> Result<(), String> {
    std::fs::create_dir_all(target)
        .map_err(|error| format!("cannot create {}: {error}", target.display()))?;
    for (name, bytes) in &payload.files {
        let path = target.join(name);
        std::fs::write(&path, bytes)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        println!("  wrote {}", path.display());
    }

    // Keep a copy of ourselves so the uninstall entry can call back into it.
    if let Ok(current) = std::env::current_exe() {
        let destination = target.join(SETUP_FILE);
        if current != destination {
            if let Err(error) = std::fs::copy(&current, &destination) {
                eprintln!("warning: cannot copy the installer itself: {error}");
            }
        }
    }

    let executable = target.join(BROWSER_FILE);
    match create_shortcut(&start_menu_shortcut(), &executable) {
        Ok(()) => println!("  created {}", start_menu_shortcut().display()),
        Err(error) => eprintln!("warning: shortcut not created: {error}"),
    }
    write_uninstall_entry(target)?;
    println!("  registered the uninstall entry");
    Ok(())
}

fn uninstall(target: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(start_menu_shortcut());
    remove_uninstall_entry()?;
    println!("  removed the shortcut and the uninstall entry");

    // The running executable cannot delete its own directory: hand the removal
    // to a detached shell that waits for this process to exit.
    let script = format!("timeout /t 2 /nobreak >nul & rmdir /s /q \"{}\"", target.display());
    Command::new("cmd")
        .args(["/C", &script])
        .spawn()
        .map_err(|error| format!("cannot schedule the removal: {error}"))?;
    println!("  removing {}", target.display());
    Ok(())
}

fn value_of(arguments: &[String], name: &str) -> Option<String> {
    let index = arguments.iter().position(|argument| argument == name)?;
    arguments.get(index + 1).cloned()
}

fn help() {
    println!("{APP_NAME} {APP_VERSION} installer");
    println!();
    println!("  (no option)        install into %LOCALAPPDATA%\\Programs\\OpenKitten");
    println!("  --check            verify the payload and print the plan, write nothing");
    println!("  --uninstall        remove the files, the shortcut and the uninstall entry");
    println!("  --dir <path>       install somewhere else");
    println!("  --help             this message");
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.iter().any(|argument| argument == "--help" || argument == "-h") {
        help();
        return;
    }

    let checking = arguments.iter().any(|argument| argument == "--check");
    let uninstalling = arguments.iter().any(|argument| argument == "--uninstall");
    let target = value_of(&arguments, "--dir")
        .map(PathBuf::from)
        .unwrap_or_else(default_target);

    if uninstalling {
        match uninstall(&target) {
            Ok(()) => println!("{APP_NAME} removed from {}", target.display()),
            Err(error) => {
                eprintln!("error: {error}");
                std::process::exit(1);
            }
        }
        return;
    }

    let payload = match Payload::embedded() {
        Some(payload) => payload,
        None => {
            let directory = std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(Path::to_path_buf))
                .unwrap_or_else(|| PathBuf::from("."));
            match Payload::beside(&directory) {
                Ok(payload) => payload,
                Err(error) => {
                    eprintln!("error: {error}");
                    eprintln!(
                        "hint: build the release browser first, or put open-kitten.exe and \
                         WebView2Loader.dll next to this setup."
                    );
                    std::process::exit(1);
                }
            }
        }
    };

    println!("{APP_NAME} {APP_VERSION}");
    println!("  {}", payload.describe());
    println!("  target: {}", target.display());

    if checking {
        println!("check: payload ready, nothing was written");
        return;
    }

    match install(&target, &payload) {
        Ok(()) => {
            println!("{APP_NAME} installed. Launch it from the Start Menu.");
        }
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_target_lives_under_local_app_data() {
        let target = default_target();
        assert!(target.ends_with(Path::new("Programs").join("OpenKitten")));
    }

    #[test]
    fn the_shortcut_lives_in_the_start_menu() {
        let shortcut = start_menu_shortcut();
        assert!(shortcut.to_string_lossy().ends_with("Open Kitten.lnk"));
        assert!(shortcut.to_string_lossy().contains("Start Menu"));
    }

    #[test]
    fn a_missing_payload_is_reported_instead_of_panicking() {
        let error = match Payload::beside(Path::new("definitely-not-a-directory")) {
            Ok(_) => panic!("the payload must not load from a missing directory"),
            Err(error) => error,
        };
        assert!(error.contains("cannot read"), "{error}");
    }

    #[test]
    fn arguments_are_read_by_position() {
        let arguments = vec!["--dir".to_owned(), "C:\\Temp\\Kitten".to_owned()];
        assert_eq!(
            value_of(&arguments, "--dir"),
            Some("C:\\Temp\\Kitten".to_owned())
        );
        assert_eq!(value_of(&arguments, "--missing"), None);
    }

    #[test]
    fn powershell_quotes_are_doubled() {
        assert_eq!(quote(Path::new("C:\\O'Brien")), "C:\\O''Brien");
    }
}
