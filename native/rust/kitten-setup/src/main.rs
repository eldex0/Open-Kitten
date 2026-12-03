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
//!   OpenKitten-Setup.exe              show the installation wizard
//!   OpenKitten-Setup.exe --check      verify the payload and print the plan
//!   OpenKitten-Setup.exe --uninstall  remove files, shortcut and entry
//!   OpenKitten-Setup.exe --dir <path> install to another directory

#![windows_subsystem = "windows"]

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const APP_NAME: &str = "Open Kitten";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const BROWSER_FILE: &str = "OpenKitten.exe";
const LOADER_FILE: &str = "WebView2Loader.dll";
const SETUP_FILE: &str = "OpenKitten-Setup.exe";
const SHORTCUT_NAME: &str = "Open Kitten.lnk";
const UNINSTALL_KEY: &str =
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OpenKitten";

fn windows_command(name: &str) -> Command {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut command = Command::new(name);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

fn setup_ui() -> Command {
    let mut command = windows_command("powershell.exe");
    command
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            "& ([ScriptBlock]::Create($env:OPEN_KITTEN_SETUP_UI))",
        ])
        .env("OPEN_KITTEN_SETUP_UI", include_str!("setup-ui.ps1"))
        .env("OPEN_KITTEN_SETUP_VERSION", APP_VERSION)
        .env_remove("OPEN_KITTEN_SETUP_UPGRADE")
        .env_remove("OPEN_KITTEN_SETUP_STATUS")
        .env_remove("OPEN_KITTEN_SETUP_MESSAGE")
        .env_remove("OPEN_KITTEN_SETUP_ICON_SOURCE");
    if let Ok(executable) = std::env::current_exe() {
        command.env("OPEN_KITTEN_SETUP_ICON_SOURCE", executable);
    }
    command
}

fn choose_installation(target: &Path, upgrade: bool) -> Result<Option<(PathBuf, bool)>, String> {
    let output = setup_ui()
        .env("OPEN_KITTEN_SETUP_DIR", target)
        .env("OPEN_KITTEN_SETUP_UPGRADE", if upgrade { "1" } else { "0" })
        .output()
        .map_err(|error| format!("cannot start the installer interface: {error}"))?;
    if output.status.code() == Some(2) {
        return Ok(None);
    }
    if !output.status.success() {
        return Err(format!(
            "installer interface failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let response = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
    let mut lines = response.lines();
    let launch = match lines.next() {
        Some("launch") => true,
        Some("close") => false,
        _ => return Err("unrecognized installer response".to_owned()),
    };
    let target = lines
        .next()
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| "the installer requires an absolute target folder".to_owned())?;
    Ok(Some((target, launch)))
}

fn show_setup_result(status: &str, message: &str) {
    let _ = setup_ui()
        .env("OPEN_KITTEN_SETUP_STATUS", status)
        .env("OPEN_KITTEN_SETUP_MESSAGE", message)
        .status();
}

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

fn run(program: &str, arguments: &[&str]) -> Result<(), String> {
    let status = windows_command(program)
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
    let script = "$ErrorActionPreference='Stop'; \
                  $s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:OPEN_KITTEN_SETUP_LINK); \
                  $s.TargetPath=$env:OPEN_KITTEN_SETUP_EXE; \
                  $s.WorkingDirectory=$env:OPEN_KITTEN_SETUP_WORKING; \
                  $s.IconLocation=$env:OPEN_KITTEN_SETUP_EXE + ',0'; $s.Save()";
    let status = windows_command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("OPEN_KITTEN_SETUP_LINK", link)
        .env("OPEN_KITTEN_SETUP_EXE", executable)
        .env("OPEN_KITTEN_SETUP_WORKING", working)
        .status()
        .map_err(|error| format!("cannot create the Start Menu shortcut: {error}"))?;
    if !status.success() {
        return Err(format!("cannot create the Start Menu shortcut: {status}"));
    }
    Ok(())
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
        (
            "UninstallString",
            format!(
                "\"{}\" --uninstall --dir \"{}\"",
                setup.display(),
                target.display()
            ),
        ),
        ("NoModify", "1".to_owned()),
        ("NoRepair", "1".to_owned()),
    ];
    run("reg", &["add", UNINSTALL_KEY, "/f"])?;
    for (name, value) in entries {
        run(
            "reg",
            &[
                "add",
                UNINSTALL_KEY,
                "/v",
                name,
                "/t",
                "REG_SZ",
                "/d",
                &value,
                "/f",
            ],
        )?;
    }
    Ok(())
}

fn remove_uninstall_entry() -> Result<(), String> {
    run("reg", &["delete", UNINSTALL_KEY, "/f"])
}

fn registered_location() -> Result<Option<PathBuf>, String> {
    let script = "[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); \
                  $ErrorActionPreference = 'Stop'; \
                  $key = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\OpenKitten'; \
                  if (Test-Path -LiteralPath $key) { (Get-Item -LiteralPath $key).GetValue('InstallLocation') }";
    let output = windows_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|error| format!("cannot check the existing installation: {error}"))?;
    if !output.status.success() {
        return Err("cannot read the registered Open Kitten installation".to_owned());
    }
    let text = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
    let value = text.trim_end_matches(['\r', '\n']);
    if value.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        return Err("the registered Open Kitten installation folder is invalid".to_owned());
    }
    Ok(Some(path))
}

fn check_registered_location(target: &Path) -> Result<(), String> {
    let Some(registered) = registered_location()? else {
        return Ok(());
    };
    if registered == target
        || matches!((registered.canonicalize(), target.canonicalize()), (Ok(old), Ok(new)) if old == new)
    {
        return Ok(());
    }
    Err("Open Kitten is already registered at another location. Use its registered folder or uninstall it first.".to_owned())
}

fn install(target: &Path, payload: &Payload) -> Result<(), String> {
    let target = std::path::absolute(target)
        .map_err(|error| format!("cannot resolve {}: {error}", target.display()))?;
    check_registered_location(&target)?;
    std::fs::create_dir_all(&target)
        .map_err(|error| format!("cannot create {}: {error}", target.display()))?;

    // Probe all existing files before replacing any of them, so an open
    // browser blocks the upgrade before its installation changes.
    for name in [BROWSER_FILE, LOADER_FILE, SETUP_FILE] {
        let path = target.join(name);
        match std::fs::OpenOptions::new().write(true).open(&path) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!("cannot replace {}: {error}. Close Open Kitten and its installer before retrying.", path.display()));
            }
        }
    }
    for (name, bytes) in &payload.files {
        let path = target.join(name);
        std::fs::write(&path, bytes)
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        println!("  wrote {}", path.display());
    }

    // Keep a copy of ourselves so the uninstall entry can call back into it.
    let current = std::env::current_exe()
        .map_err(|error| format!("cannot locate this installer: {error}"))?;
    let destination = target.join(SETUP_FILE);
    if current != destination {
        std::fs::copy(&current, &destination).map_err(|error| {
            format!(
                "cannot copy the installer to {}: {error}",
                destination.display()
            )
        })?;
    }

    let executable = target.join(BROWSER_FILE);
    match create_shortcut(&start_menu_shortcut(), &executable) {
        Ok(()) => println!("  created {}", start_menu_shortcut().display()),
        Err(error) => eprintln!("warning: shortcut not created: {error}"),
    }
    write_uninstall_entry(&target)?;
    println!("  registered the uninstall entry");
    Ok(())
}

fn uninstall(target: &Path) -> Result<(), String> {
    let target = std::path::absolute(target)
        .map_err(|error| format!("cannot resolve {}: {error}", target.display()))?;
    if !target.join(SETUP_FILE).is_file() {
        return Err(format!(
            "no installed Open Kitten setup in {}",
            target.display()
        ));
    }
    check_registered_location(&target)?;

    for name in [BROWSER_FILE, LOADER_FILE] {
        let file = target.join(name);
        match std::fs::remove_file(&file) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("cannot remove {}: {error}", file.display())),
        }
    }
    let _ = std::fs::remove_file(start_menu_shortcut());
    remove_uninstall_entry()?;
    println!("  removed the shortcut and the uninstall entry");

    // The running setup is released on process exit. Delete only the known
    // installer file, then remove the directory if it is empty.
    let script = "Wait-Process -Id $env:OPEN_KITTEN_UNINSTALL_PID -ErrorAction SilentlyContinue; \
                  [IO.File]::Delete([IO.Path]::Combine($env:OPEN_KITTEN_UNINSTALL_DIR, 'OpenKitten-Setup.exe')); \
                  try { [IO.Directory]::Delete($env:OPEN_KITTEN_UNINSTALL_DIR, $false) } catch [IO.IOException] {}";
    windows_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .env("OPEN_KITTEN_UNINSTALL_PID", std::process::id().to_string())
        .env("OPEN_KITTEN_UNINSTALL_DIR", &target)
        .spawn()
        .map_err(|error| format!("cannot schedule the removal: {error}"))?;
    println!("  scheduled installer cleanup in {}", target.display());
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Wizard,
    Silent,
    Check,
    Uninstall,
    License,
    Help,
}

fn parse_arguments(arguments: &[String]) -> Result<(Mode, Option<PathBuf>), String> {
    let mut mode = None;
    let mut directory = None;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        let next_mode = match argument.as_str() {
            "--silent" => Mode::Silent,
            "--check" => Mode::Check,
            "--uninstall" => Mode::Uninstall,
            "--license" => Mode::License,
            "--help" | "-h" => Mode::Help,
            "--dir" if directory.is_none() => {
                let path = arguments
                    .next()
                    .filter(|path| !path.trim().is_empty() && !path.starts_with('-'))
                    .ok_or_else(|| "--dir requires a folder path".to_owned())?;
                directory = Some(PathBuf::from(path));
                continue;
            }
            _ => return Err(format!("unknown or repeated option: {argument}")),
        };
        if mode.replace(next_mode).is_some() {
            return Err("specify only one installer mode".to_owned());
        }
    }
    let mode = mode.unwrap_or(if directory.is_some() {
        Mode::Silent
    } else {
        Mode::Wizard
    });
    if directory.is_some() && matches!(mode, Mode::Help | Mode::License) {
        return Err("--dir cannot be combined with --help or --license".to_owned());
    }
    Ok((mode, directory))
}

fn help() {
    println!("{APP_NAME} {APP_VERSION} installer");
    println!();
    println!("  (no option)        open the installation wizard");
    println!("  --silent           install or update without a wizard");
    println!("  --check            verify the payload and print the plan, write nothing");
    println!("  --uninstall        remove the files, the shortcut and the uninstall entry");
    println!("  --dir <path>       install somewhere else");
    println!("  --license          display the project's licensing notice");
    println!("  --help             this message");
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (mode, directory) = match parse_arguments(&arguments) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(2);
        }
    };
    let interactive = mode == Mode::Wizard;
    if mode == Mode::License {
        print!("{}", include_str!("../../../../LICENSE"));
        return;
    }
    if mode == Mode::Help {
        help();
        return;
    }

    let registered = if directory.is_none() {
        match registered_location() {
            Ok(location) => location,
            Err(error) => {
                eprintln!("error: {error}");
                if interactive {
                    show_setup_result("error", &error);
                }
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    let upgrade = registered.is_some();
    let mut target = directory.or(registered).unwrap_or_else(default_target);

    if mode == Mode::Uninstall {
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
                    if interactive {
                        show_setup_result("error", &error);
                    }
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

    if mode == Mode::Check {
        println!("check: payload ready, nothing was written");
        return;
    }

    let mut launch = false;
    if interactive {
        match choose_installation(&target, upgrade) {
            Ok(Some((chosen, should_launch))) => {
                target = chosen;
                launch = should_launch;
            }
            Ok(None) => return,
            Err(error) => {
                eprintln!("error: {error}");
                show_setup_result("error", &error);
                std::process::exit(1);
            }
        }
    }

    match install(&target, &payload) {
        Ok(()) => {
            println!("{APP_NAME} installed. Launch it from the Start Menu.");
            if launch {
                if let Err(error) = Command::new(target.join(BROWSER_FILE)).spawn() {
                    show_setup_result("launch-error", &error.to_string());
                }
            } else if interactive {
                show_setup_result("success", &target.display().to_string());
            }
        }
        Err(error) => {
            eprintln!("error: {error}");
            if interactive {
                show_setup_result("error", &error);
            }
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
    fn arguments_preserve_wizard_and_explicit_directory_installation() {
        assert_eq!(parse_arguments(&[]).unwrap(), (Mode::Wizard, None));
        let path = "C:\\Temp\\Kitten";
        let arguments = ["--dir", path].map(str::to_owned);
        assert_eq!(
            parse_arguments(&arguments).unwrap(),
            (Mode::Silent, Some(path.into()))
        );
        let arguments = ["--uninstall", "--dir", path].map(str::to_owned);
        assert_eq!(
            parse_arguments(&arguments).unwrap(),
            (Mode::Uninstall, Some(path.into()))
        );
    }

    #[test]
    fn mistaken_arguments_never_fall_back_to_installation() {
        for arguments in [
            &["--slient"][..],
            &["--dir"],
            &["--dir", "--silent"],
            &["--dir", "one", "--dir", "two"],
            &["--silent", "--check"],
        ] {
            let arguments: Vec<_> = arguments.iter().map(|value| (*value).to_owned()).collect();
            assert!(parse_arguments(&arguments).is_err());
        }
    }
}
