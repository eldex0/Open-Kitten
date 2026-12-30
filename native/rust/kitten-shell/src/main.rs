//! Open Kitten — pure-Rust Win32 + WebView2 browser shell.
//!
//! Every tab owns its own WebView2 controller, child window and JavaScript
//! context, so switching tabs keeps scroll position and back/forward history.
//! An HTML "chrome" view draws the tab strip, toolbar, shields, bookmarks bar
//! and find bar, and talks to Rust through JSON messages. Persistence is local
//! JSON in the profile directory — there is no telemetry.

#![windows_subsystem = "windows"]

mod safeview_async;
mod trusted_page;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use kitten_security_core::bundled_shields;
use kitten_shell::{
    accounts_page, bookmarks_page, chrome, clean_url, downloads, error_page,
    evaluate_navigation_with, evaluate_resource_with, extract_urls, history_page, home_page,
    https_warning_page, human_size, import_bookmarks, language_code, language_from_code,
    local_search::Index, merge_bookmarks, normalized_search_engine, normalized_zoom,
    permissions_page, privacy_page, resolve_input, search_engine_name, search_page, search_url,
    selfcheck, settings_page, shields::host_of as site_host, tabs_page, ui_text, upgrade_to_https,
    Accounts, DownloadRow, History, NavigationDecision, Permissions, Preferences, SavedDownload,
    Session, SessionTab, ShieldSettings, Store, UiLanguage,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, MoveWindow, ShowWindow, SW_HIDE, SW_SHOW,
};
use windows_webview::{
    AcceleratorKeyPressedArgs, Color, Controller, ControllerOptions, DownloadInterruptReason,
    DownloadOperation, DownloadStartingArgs, DownloadState, Environment, EnvironmentOptions,
    EventRegistration, KeyEventKind,
    NavigationStartingArgs, NewWindowRequestedArgs, PermissionKind, PermissionRequestedArgs,
    PermissionState, ProcessFailedKind, WebMessageReceivedArgs, WebResourceRequest,
    WebResourceResponse, WebView,
};
use windows_window::{quit, run, Window};

type Hwnd = *mut core::ffi::c_void;

enum BrowserAction {
    Chrome(serde_json::Value),
    Menu(MenuCommand),
    Local { tab_id: usize, source: String, message: serde_json::Value },
    OpenTab(String),
    /// Navigate a tab to a target computed outside a WebView2 callback
    /// (HTTPS upgrade of a link click).
    Navigate(usize, String),
    /// Show the HTTPS-Only warning after a failed secure load.
    HttpsWarning(usize, String),
    ReopenTab,
    CloseTab,
    CycleTab(bool),
    SelectTab(usize),
    ClearHistory,
    Permission(usize, PermissionRequestedArgs, windows_webview::Deferral),
}

struct BrowserMenu {
    hwnd: Hwnd,
    controller: Rc<Controller>,
    view: WebView,
    document_pending: Rc<Cell<bool>>,
    _events: Vec<EventRegistration>,
}

/// A tab's browsing state. Its renderer lives in [`TabView`], keyed by `id`.
#[derive(Clone, Debug)]
struct Tab {
    id: usize,
    url: String,
    title: String,
    pinned: bool,
    blocked: u32,
    /// Tab-group colour id (empty when ungrouped).
    group: String,
    /// Renderer freed to save memory; the page reloads when selected again.
    sleeping: bool,
}

impl Tab {
    /// A fresh, ungrouped, awake tab for `url`.
    fn new(id: usize, url: String) -> Self {
        Tab {
            id,
            url,
            title: String::new(),
            pinned: false,
            blocked: 0,
            group: String::new(),
            sleeping: false,
        }
    }
}

/// One per-tab renderer: child window, controller, view and event registrations.
struct TabView {
    tab_id: usize,
    hwnd: Hwnd,
    controller: Controller,
    view: WebView,
    loaded: bool,
    local_token: Option<String>,
    _registrations: Vec<EventRegistration>,
}

/// A tab the user closed, kept so Ctrl+Shift+T can bring it back.
#[derive(Clone)]
struct ClosedTab {
    url: String,
    title: String,
    pinned: bool,
    group: String,
    position: usize,
}

/// How many closed tabs are remembered for reopening.
const MAX_CLOSED_TABS: usize = 25;

/// A hard cap on open tabs: a page calling `window.open` in a loop must not
/// exhaust the renderer processes.
const MAX_TABS: usize = 50;
/// Renderers kept alive at once; older inactive unpinned tabs go to sleep.
const MAX_LIVE_VIEWS: usize = 8;

/// Longest page title kept in the tab strip.
const MAX_TAB_TITLE: usize = 200;

/// One download started in this session.
#[derive(Clone)]
struct DownloadItem {
    url: String,
    path: String,
    operation: DownloadOperation,
}

/// Shared browser state. Interior mutability everywhere so handlers take `&self`.
#[derive(Clone)]
struct App {
    store: Store,
    private: bool,
    smoke: Option<Rc<Cell<u8>>>,
    tabs: Rc<RefCell<Vec<Tab>>>,
    views: Rc<RefCell<Vec<TabView>>>,
    next_id: Rc<Cell<usize>>,
    active: Rc<Cell<usize>>,
    environment: Rc<RefCell<Option<Environment>>>,
    chrome_view: Rc<RefCell<Option<WebView>>>,
    chrome_document_pending: Rc<Cell<bool>>,
    content_view: Rc<RefCell<Option<WebView>>>,
    chrome_controller: Rc<RefCell<Option<Controller>>>,
    window: Rc<Cell<Option<Hwnd>>>,
    chrome_hwnd: Rc<Cell<Option<Hwnd>>>,
    browser_menu: Rc<RefCell<Option<BrowserMenu>>>,
    menu_open: Rc<Cell<bool>>,
    pending_actions: Rc<RefCell<VecDeque<BrowserAction>>>,
    class: Rc<RefCell<Vec<u16>>>,
    size: Rc<Cell<(i32, i32)>>,
    url: Rc<RefCell<String>>,
    title: Rc<RefCell<String>>,
    protection: Rc<Cell<bool>>,
    /// Per-site shield overrides (Brave model): shields off or scripts blocked
    /// for one site, remembered across restarts.
    site_shields: Rc<RefCell<ShieldSettings>>,
    /// HTTPS-Only: plain HTTP navigations are upgraded to HTTPS first.
    https_only: Rc<Cell<bool>>,
    /// Hosts the user allowed over plain HTTP for this session.
    http_exempt: Rc<RefCell<BTreeSet<String>>>,
    /// Hosts whose HTTPS-Only upgrade is in flight: only a failed upgrade
    /// offers the plain HTTP fallback.
    https_upgrades: Rc<RefCell<BTreeSet<String>>>,
    /// Vertical tabs: the chrome view becomes a left sidebar.
    vertical_tabs: Rc<Cell<bool>>,
    /// Tab groups collapsed to their chip (session only).
    collapsed_groups: Rc<RefCell<BTreeSet<String>>>,
    safe_view: Rc<Cell<bool>>,
    restore_session: Rc<Cell<bool>>,
    bookmarks_bar: Rc<Cell<bool>>,
    autosave: Rc<Cell<bool>>,
    language: Rc<Cell<UiLanguage>>,
    engine: Rc<RefCell<String>>,
    history: Rc<RefCell<History>>,
    bookmarks: Rc<RefCell<Vec<String>>>,
    downloads: Rc<RefCell<Vec<DownloadItem>>>,
    saved_downloads: Rc<RefCell<Vec<SavedDownload>>>,
    closed: Rc<RefCell<Vec<ClosedTab>>>,
    permissions: Rc<RefCell<Permissions>>,
    index: Rc<RefCell<Index>>,
    /// Timestamp of the last index write, so browsing cannot rewrite a large
    /// JSON file on every page load.
    last_index_save: Rc<Cell<Option<Instant>>>,

    /// Local accounts, and the data root that holds their profile folders.
    accounts: Rc<RefCell<Accounts>>,
    root: Rc<PathBuf>,
    zoom: Rc<Cell<f64>>,
}

/// Unix epoch seconds as a string.
fn now_timestamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_default()
}

/// Prints a startup milestone on stderr when `OPEN_KITTEN_DEBUG` is set.
fn stage(name: &str) {
    if std::env::var_os("OPEN_KITTEN_DEBUG").is_some() {
        eprintln!("[stage] {name}");
    }
}

/// `true` when `dir` can be created and accepts a file write.
fn is_writable_dir(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".write-test-{}", std::process::id()));
    match std::fs::write(&probe, b"open-kitten") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Profile roots in order of preference. `OPEN_KITTEN_DATA_DIR` wins when set.
fn data_dir_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(dir) = std::env::var_os("OPEN_KITTEN_DATA_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local).join("Open Kitten"));
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        candidates.push(PathBuf::from(roaming).join("Open Kitten"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("Open Kitten Data"));
        }
    }
    candidates.push(std::env::temp_dir().join("Open Kitten"));
    // Last resort: a folder next to the current directory. Some locked-down
    // environments only allow relative writes for the renderer process.
    candidates.push(PathBuf::from(".open-kitten-profile"));
    candidates
}

/// Root directory for Open Kitten data.
///
/// WebView2 refuses to start when its user data folder is read-only (it fails
/// with `E_UNEXPECTED`), so a locked-down `%LOCALAPPDATA%` must not be fatal:
/// the first writable root wins and the substituted path is reported.
fn data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let candidates = data_dir_candidates();
        let preferred = candidates
            .first()
            .cloned()
            .unwrap_or_else(|| PathBuf::from("Open Kitten"));
        for candidate in candidates {
            if is_writable_dir(&candidate) {
                if candidate != preferred {
                    eprintln!(
                        "[profile] {} is not writable; using {}",
                        preferred.display(),
                        candidate.display()
                    );
                }
                return candidate;
            }
        }
        eprintln!(
            "[profile] no writable data folder found; falling back to {}",
            preferred.display()
        );
        preferred
    })
    .clone()
}

/// The user's Downloads folder, falling back to the profile directory.
fn download_dir() -> PathBuf {
    let mut candidates = Vec::new();
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        candidates.push(PathBuf::from(profile).join("Downloads"));
    }
    candidates.push(data_dir().join("Downloads"));
    for candidate in &candidates {
        if std::fs::create_dir_all(candidate).is_ok() {
            return candidate.clone();
        }
    }
    data_dir()
}

/// Enables or disables JavaScript on one renderer (Safe View pages run without it).
fn set_view_scripts(view: &WebView, enabled: bool) {
    if let Ok(settings) = view.settings() {
        let _ = settings.set_script_enabled(enabled);
    }
}

/// Applies the bundled element-hiding rules to a loaded page once.
fn apply_cosmetic_filters(renderer: &WebView, page_url: &str) {
    let css = bundled_shields().cosmetic_css(page_url);
    if css.is_empty() {
        return;
    }
    let Ok(encoded) = serde_json::to_string(&css) else {
        return;
    };
    let script = format!(
        "(function(){{if(document.getElementById('kitten-shields-css'))return;var s=document.createElement('style');s.id='kitten-shields-css';s.textContent={encoded};(document.head||document.documentElement).appendChild(s);}})()"
    );
    let _ = renderer.execute_script(&script, |_| {});
}

/// `true` when Ctrl is physically down (WebView2 does not report modifiers).
fn ctrl_down() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 }
}

/// `true` when Shift is physically down, for Ctrl+Shift shortcuts.
fn shift_down() -> bool {
    unsafe { GetKeyState(VK_SHIFT as i32) < 0 }
}

/// Opens a downloaded file with the system's default handler.
fn open_path(path: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}

/// Puts `text` on the Windows clipboard (CF_UNICODETEXT).
fn copy_text(hwnd: Hwnd, text: &str) -> bool {
    const CF_UNICODETEXT: u32 = 13;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        let _ = EmptyClipboard();
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if handle.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        let pointer = GlobalLock(handle) as *mut u16;
        if pointer.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), pointer, wide.len());
        let _ = GlobalUnlock(handle);
        if SetClipboardData(CF_UNICODETEXT, handle).is_null() {
            let _ = CloseClipboard();
            return false;
        }
        let _ = CloseClipboard();
    }
    true
}

/// Shows a downloaded file in Explorer with the file selected.
fn reveal_path(path: &str) {
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{path}"))
        .spawn();
}

/// JavaScript that returns the page title and visible text for indexing.
const EXTRACT_PAGE_SCRIPT: &str = "try{JSON.stringify({title:document.title||'',text:(document.body&&document.body.innerText||'').slice(0,20000)})}catch(e){'null'}";

/// Parses the value produced by [`EXTRACT_PAGE_SCRIPT`].
fn parse_extraction<E>(result: Result<String, E>) -> Option<(String, String)> {
    let raw = result.ok()?;
    let inner = serde_json::from_str::<String>(&raw).ok().unwrap_or(raw);
    let value: serde_json::Value = serde_json::from_str(&inner).ok()?;
    let title = value
        .get("title")
        .and_then(|field| field.as_str())
        .unwrap_or_default()
        .to_owned();
    let text = value
        .get("text")
        .and_then(|field| field.as_str())
        .unwrap_or_default()
        .to_owned();
    if title.is_empty() && text.is_empty() {
        None
    } else {
        Some((title, text))
    }
}

/// The local query carried by a `kitten://search` address, if it is one.
fn local_search_query(page: &str) -> Option<String> {
    let rest = page.strip_prefix("kitten://search")?;
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    if rest.is_empty() {
        return Some(String::new());
    }
    let rest = rest.strip_prefix('?')?;
    for pair in rest.split('&') {
        if let Some(value) = pair.strip_prefix("q=") {
            return Some(kitten_shell::percent_decode(value));
        }
    }
    Some(String::new())
}

/// WebView2 download state name, with a paused download reported as paused
/// rather than as a generic interruption.
fn live_download_state(operation: &DownloadOperation) -> &'static str {
    match operation.state() {
        DownloadState::InProgress => "InProgress",
        DownloadState::Completed => "Completed",
        DownloadState::Interrupted => match operation.interrupt_reason() {
            DownloadInterruptReason::UserPaused => "Paused",
            _ => "Interrupted",
        },
    }
}

/// File name shown for a download path.
fn download_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_owned())
}

/// Short, localized label for a tab before the page reports its title.
fn display_title(url: &str, language: UiLanguage) -> String {
    let lower = url.to_ascii_lowercase();
    for (prefix, french, english) in [
        ("kitten://home", "Nouvel onglet", "New tab"),
        ("kitten://privacy", "Bouclier", "Shields"),
        ("kitten://settings", "Paramètres", "Settings"),
        ("kitten://about", "À propos d’Open Kitten", "About Open Kitten"),
        ("kitten://history", "Historique", "History"),
        ("kitten://downloads", "Téléchargements", "Downloads"),
        ("kitten://bookmarks", "Favoris", "Bookmarks"),
        ("kitten://accounts", "Comptes", "Accounts"),
        ("kitten://index", "Index local", "Local index"),
        ("kitten://search", "Recherche", "Search"),
    ] {
        if lower.starts_with(prefix) {
            return ui_text(language, french, english);
        }
    }
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(host) = parsed.host_str() {
            return host.trim_start_matches("www.").chars().take(30).collect();
        }
    }
    if url.trim().is_empty() {
        ui_text(language, "Nouvel onglet", "New tab")
    } else {
        url.chars().take(30).collect()
    }
}

/// Native Yes/No dialog for a site permission.
fn prompt_permission(hwnd: Hwnd, site: &str, permission: &str, language: UiLanguage) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONQUESTION, MB_YESNO,
    };
    let text = ui_text(
        language,
        "%1 souhaite utiliser %2. Autoriser ?",
        "%1 wants to use %2. Allow?",
    )
    .replace("%1", site)
    .replace("%2", permission);
    let message: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = ui_text(language, "Permission du site", "Site permission")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let result = unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            caption.as_ptr(),
            MB_YESNO | MB_ICONQUESTION,
        )
    };
    result == IDYES
}

/// Native Yes/No confirmation for a destructive action.
fn confirm(hwnd: Hwnd, question: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONWARNING, MB_YESNO,
    };
    let message: Vec<u16> = question.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = "Open Kitten"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let answer = unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            caption.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    };
    answer == IDYES
}

fn permission_key(kind: PermissionKind) -> Option<&'static str> {
    match kind {
        PermissionKind::Microphone => Some("microphone"),
        PermissionKind::Camera => Some("camera"),
        PermissionKind::Geolocation => Some("geolocation"),
        PermissionKind::Notifications => Some("notifications"),
        PermissionKind::ClipboardRead => Some("clipboard-read"),
        PermissionKind::MultipleAutomaticDownloads => Some("multiple-downloads"),
        PermissionKind::FileReadWrite => Some("file-read-write"),
        _ => None,
    }
}

/// Real client area of a window, measured instead of assumed.
fn client_size(hwnd: Hwnd) -> (i32, i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
    let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
    unsafe {
        let _ = GetClientRect(hwnd, &mut rect);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

/// Desktop area available for a normal window, excluding the taskbar.
/// What one of the chrome's window buttons asks the shell to do.
#[derive(Clone, Copy)]
enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    /// Hand the pointer to Windows so the window follows it, as a title bar would.
    Drag,
}

/// Drops the Windows title bar while keeping everything it provided: the resize
/// frame, the Aero snap layout and the drop shadow all come from `WS_THICKFRAME`,
/// which stays. The chrome draws the buttons and starts the drag instead.
///
/// Set `OPEN_KITTEN_NATIVE_FRAME=1` to keep the system title bar.
fn remove_system_title_bar(hwnd: Hwnd) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_CAPTION,
    };
    if hwnd.is_null() || std::env::var_os("OPEN_KITTEN_NATIVE_FRAME").is_some() {
        return;
    }
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let visible = style & !(WS_CAPTION as isize);
        if visible == style {
            return;
        }
        SetWindowLongPtrW(hwnd, GWL_STYLE, visible);
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
}

fn custom_frame_message(hwnd: Hwnd, message: u32, wparam: usize, lparam: isize) -> Option<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetWindowLongPtrW, IsZoomed, GWL_STYLE, NCCALCSIZE_PARAMS,
        WM_NCCALCSIZE, WS_CAPTION,
    };
    if message != WM_NCCALCSIZE || wparam == 0 || lparam == 0 {
        return None;
    }
    unsafe {
        if IsZoomed(hwnd) != 0 || GetWindowLongPtrW(hwnd, GWL_STYLE) & WS_CAPTION as isize != 0 {
            return None;
        }
        let params = lparam as *mut NCCALCSIZE_PARAMS;
        let top = (*params).rgrc[0].top;
        DefWindowProcW(hwnd, message, wparam, lparam);
        // Keep the side and bottom resize borders, and let the chrome fill
        // the restored window's otherwise empty top frame.
        (*params).rgrc[0].top = top + 1;
    }
    Some(0)
}

/// Runs one window button. `Close` posts `WM_CLOSE` so the normal shutdown path
/// runs rather than leaving straight away.
fn window_control(hwnd: Hwnd, action: WindowAction) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsZoomed, PostMessageW, SendMessageW, ShowWindow, HTCAPTION, SW_MAXIMIZE, SW_MINIMIZE,
        SW_RESTORE, WM_CLOSE, WM_NCLBUTTONDOWN,
    };
    if hwnd.is_null() {
        return;
    }
    unsafe {
        match action {
            WindowAction::Minimize => {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            }
            WindowAction::ToggleMaximize => {
                let _ = if IsZoomed(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE)
                } else {
                    ShowWindow(hwnd, SW_MAXIMIZE)
                };
            }
            WindowAction::Close => {
                let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            WindowAction::Drag => {
                ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
            }
        }
    }
}

fn work_area() -> (i32, i32) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA,
    };
    let mut rect: RECT = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rect as *mut RECT as *mut core::ffi::c_void,
            0,
        )
    };
    if ok != 0 && rect.right > rect.left && rect.bottom > rect.top {
        (rect.right - rect.left, rect.bottom - rect.top)
    } else {
        unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
    }
}

/// Fits the default window inside the desktop: the toolbar lives at the right
/// edge, so a window wider than the screen hides the menu and the zoom pill.
fn fitted_window_size(work_width: i32, work_height: i32) -> (i32, i32) {
    let width = work_width.saturating_sub(80).clamp(720, 1200);
    let height = work_height.saturating_sub(120).clamp(480, 800);
    (width, height)
}

/// Registers the child-window class used by the chrome strip and every tab.
fn register_child_class(parent: Hwnd) -> Vec<u16> {
    use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetWindowLongPtrW, RegisterClassW, GWLP_HINSTANCE, WNDCLASSW,
    };
    let name: Vec<u16> = "OpenKittenView"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let instance = GetWindowLongPtrW(parent, GWLP_HINSTANCE);
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.lpfnWndProc = Some(DefWindowProcW);
        class.hInstance = instance as *mut core::ffi::c_void;
        class.lpszClassName = name.as_ptr();
        class.hbrBackground = CreateSolidBrush(0x00161a10);
        RegisterClassW(&class);
    }
    name
}

fn create_child(parent: Hwnd, class: &[u16], x: i32, y: i32, width: i32, height: i32) -> Hwnd {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    };
    unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            parent,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    }
}

impl App {
    fn enqueue(&self, action: BrowserAction) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_NULL};
        self.pending_actions.borrow_mut().push_back(action);
        // Wake the outer loop even when COM delivers a callback during GetMessage.
        if let Some(hwnd) = self.window.get() {
            unsafe { PostMessageW(hwnd, WM_NULL, 0, 0); }
        }
    }

    fn chrome_height(&self) -> i32 {
        chrome::height(self.bookmarks_bar.get())
    }

    /// Current client area, falling back to the last resize event.
    fn measured_size(&self) -> (i32, i32) {
        match self.window.get() {
            Some(hwnd) => client_size(hwnd),
            None => self.size.get(),
        }
    }

    fn active_index(&self) -> usize {
        let len = self.tabs.borrow().len();
        if len == 0 {
            return 0;
        }
        self.active.get().min(len - 1)
    }

    fn active_tab_id(&self) -> usize {
        self.tabs
            .borrow()
            .get(self.active_index())
            .map(|tab| tab.id)
            .unwrap_or(0)
    }

    fn tab(&self, id: usize) -> Option<Tab> {
        self.tabs.borrow().iter().find(|tab| tab.id == id).cloned()
    }

    fn view_index(&self, tab_id: usize) -> Option<usize> {
        self.views
            .borrow()
            .iter()
            .position(|view| view.tab_id == tab_id)
    }

    fn view_for(&self, tab_id: usize) -> Option<WebView> {
        let index = self.view_index(tab_id)?;
        self.views.borrow().get(index).map(|view| view.view.clone())
    }

    fn set_local_token(&self, tab_id: usize, token: Option<String>) {
        if let Some(view) = self.views.borrow_mut().iter_mut().find(|view| view.tab_id == tab_id) {
            view.local_token = token;
        }
    }

    fn authorizes_local_message(&self, tab_id: usize, source: &str, message: &serde_json::Value) -> bool {
        tab_id == self.active_tab_id() && self.views.borrow().iter()
            .find(|view| view.tab_id == tab_id)
            .is_some_and(|view| trusted_page::accepts(
                view.local_token.as_deref(), source, message.get("token").and_then(|token| token.as_str())
            ))
    }

    fn local_message(&self, tab_id: usize, source: &str, message: &serde_json::Value) {
        if !self.authorizes_local_message(tab_id, source, message) {
            return;
        }
        match message.get("cmd").and_then(|cmd| cmd.as_str()) {
            Some("internal") => {
                if let Some(target) = message.get("url").and_then(|url| url.as_str()) {
                    if target.starts_with("kitten://") {
                        self.internal(target);
                    }
                }
            }
            Some("search") => {
                if let Some(query) = message.get("q").and_then(|query| query.as_str()) {
                    self.run_local_search(query);
                }
            }
            Some("account") if message.get("action").and_then(|action| action.as_str()) == Some("create") => {
                if let Some(name) = message.get("name").and_then(|name| name.as_str()) {
                    self.create_account(name);
                }
            }
            _ => {}
        }
    }

    fn set_tab_url(&self, id: usize, url: &str) {
        {
            let mut tabs = self.tabs.borrow_mut();
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                tab.url = url.to_owned();
                tab.blocked = 0;
            }
        }
        if id == self.active_tab_id() {
            *self.url.borrow_mut() = url.to_owned();
        }
    }

    fn set_tab_title(&self, id: usize, title: &str) {
        let title: String = title.chars().take(MAX_TAB_TITLE).collect();
        {
            let mut tabs = self.tabs.borrow_mut();
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                tab.title = title.clone();
            }
        }
        if id == self.active_tab_id() {
            *self.title.borrow_mut() = title.clone();
        }
        // A meaningful title makes the page findable in the local engine and
        // lets a history entry replace the placeholder it was recorded with.
        if let Some(url) = self.tab(id).map(|tab| tab.url) {
            self.index_title(&url, &title);
            if !self.private && self.history.borrow_mut().retitle(&url, &title) {
                self.persist_history();
            }
        }
        // Background tabs still show their title in the strip.
        self.push();
    }

    fn count_blocked(&self, id: usize) {
        {
            let mut tabs = self.tabs.borrow_mut();
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                tab.blocked = tab.blocked.saturating_add(1);
            }
        }
        if id == self.active_tab_id() {
            self.push();
        }
    }

    fn state(&self) -> String {
        let url = self.url.borrow().clone();
        let bookmarks = self.bookmarks.borrow().clone();
        let mut suggestions: Vec<String> = bookmarks.clone();
        for entry in self.history.borrow().entries.iter().take(120) {
            if suggestions.len() >= 60 {
                break;
            }
            if !entry.url.starts_with("http") || suggestions.iter().any(|known| known == &entry.url)
            {
                continue;
            }
            suggestions.push(entry.url.clone());
        }
        let engine = search_engine_name(&self.engine.borrow()).to_owned();
        let active_id = self.active_tab_id();
        let views: Vec<chrome::TabView> = {
            let tabs = self.tabs.borrow();
            tabs.iter()
                .map(|tab| chrome::TabView {
                    title: if tab.title.is_empty() {
                        display_title(&tab.url, self.language.get())
                    } else {
                        tab.title.clone()
                    },
                    url: tab.url.clone(),
                    pinned: tab.pinned,
                    active: tab.id == active_id,
                    group: tab.group.clone(),
                    sleeping: tab.sleeping,
                })
                .collect()
        };
        let blocked = self
            .tabs
            .borrow()
            .iter()
            .find(|tab| tab.id == active_id)
            .map(|tab| tab.blocked)
            .unwrap_or(0);
        let collapsed: Vec<String> = self.collapsed_groups.borrow().iter().cloned().collect();
        chrome::state_json(&chrome::ChromeState {
            tabs: &views,
            url: &url,
            bookmarked: bookmarks.iter().any(|bookmark| *bookmark == url),
            protection: self.shields_for_url(&url),
            blocked,
            bookmarks: &bookmarks,
            safe_view: self.safe_view.get(),
            engine: &engine,
            private: self.private,
            maximized: self.chrome_hwnd.get().is_some_and(|hwnd| unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{GetParent, IsZoomed};
                IsZoomed(GetParent(hwnd)) != 0
            }),
            native_frame: self.chrome_hwnd.get().is_some_and(|hwnd| unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    GetParent, GetWindowLongPtrW, GWL_STYLE, WS_CAPTION,
                };
                GetWindowLongPtrW(GetParent(hwnd), GWL_STYLE) & WS_CAPTION as isize != 0
            }),
            downloads: self.downloads.borrow().len(),
            suggestions: &suggestions,
            zoom: self.zoom.get(),
            collapsed_groups: &collapsed,
        })
    }

    fn push(&self) {
        let state = self.state();
        if let Some(view) = self.chrome_view.borrow().as_ref() {
            let _ = view.post_web_message_as_string(&state);
        }
    }

    fn push_message(&self, message: serde_json::Value) {
        if let Some(view) = self.chrome_view.borrow().as_ref() {
            let _ = view.post_web_message_as_string(&message.to_string());
        }
    }

    fn settings_of(&self) -> Option<windows_webview::Settings> {
        self.content_view
            .borrow()
            .as_ref()
            .and_then(|view| view.settings().ok())
    }

    fn set_scripts(&self, enabled: bool) {
        if let Some(view) = self.content_view.borrow().as_ref() {
            set_view_scripts(view, enabled);
        }
    }

    fn apply_autosave(&self) {
        if let Some(settings) = self.settings_of() {
            let enabled = !self.private && self.autosave.get();
            let _ = settings.set_password_autosave_enabled(enabled);
            let _ = settings.set_general_autofill_enabled(enabled);
        }
    }

    /// Creates the renderer for `tab_id` when the tab has none.
    fn ensure_view(&self, tab_id: usize) -> bool {
        if self.view_index(tab_id).is_some() {
            return true;
        }
        let environment_slot = self.environment.borrow();
        let Some(environment) = environment_slot.as_ref() else {
            eprintln!("[view] tab {tab_id}: no WebView2 environment");
            return false;
        };
        let Some(parent) = self.window.get() else {
            eprintln!("[view] tab {tab_id}: no window");
            return false;
        };
        let class = self.class.borrow().clone();
        let (x, y, width, content_height) = self.content_bounds();
        let hwnd = create_child(parent, &class, x, y, width, content_height);
        if hwnd.is_null() {
            eprintln!(
                "[view] tab {tab_id}: CreateWindowExW failed: {}",
                std::io::Error::last_os_error()
            );
            return false;
        }
        // The child must be visible when the controller is created: a controller
        // built for a hidden window never paints, even after it is shown.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let controller = unsafe {
            environment.create_controller_with_options_for_hwnd(
                hwnd,
                &ControllerOptions::new()
                    .profile_name("OpenKittenContent")
                    .in_private_mode(self.private)
                    .default_background_color(Color {
                        r: 0x10,
                        g: 0x11,
                        b: 0x16,
                        a: 255,
                    }),
            )
        };
        let controller = match controller {
            Ok(controller) => controller,
            Err(error) => {
                eprintln!("[view] tab {tab_id}: controller creation failed: {error:?}");
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return false;
            }
        };
        let view = match controller.webview() {
            Ok(view) => view,
            Err(error) => {
                eprintln!("[view] tab {tab_id}: webview unavailable: {error:?}");
                let _ = controller.close();
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return false;
            }
        };
        let _ = controller.set_bounds(0, 0, width, content_height);
        let _ = controller.set_zoom_factor(self.zoom.get());
        let registrations = install_tab_handlers(self, tab_id, &view, &controller);
        stage(&format!("[view] tab {tab_id}: renderer created"));
        self.views.borrow_mut().push(TabView {
            tab_id,
            hwnd,
            controller,
            view,
            loaded: false,
            local_token: None,
            _registrations: registrations,
        });
        true
    }

    /// Loads the active tab's URL into its renderer when it has not been shown.
    fn load_tab(&self, tab_id: usize) {
        let Some(tab) = self.tab(tab_id) else {
            return;
        };
        if self
            .view_index(tab_id)
            .and_then(|index| self.views.borrow().get(index).map(|view| view.loaded))
            .unwrap_or(false)
        {
            return;
        }
        if tab.url.starts_with("kitten://") {
            self.internal(&tab.url);
        } else if !tab.url.is_empty() {
            self.navigate(&tab.url);
        }
    }

    fn mark_loaded(&self, tab_id: usize) {
        if let Some(index) = self.view_index(tab_id) {
            if let Some(view) = self.views.borrow_mut().get_mut(index) {
                view.loaded = true;
            }
        }
    }

    /// Shows the active tab's renderer, hides the others and sizes everything.
    /// Geometry of the content area: below the top chrome, or right of the
    /// vertical tab sidebar.
    fn content_bounds(&self) -> (i32, i32, i32, i32) {
        let (width, height) = self.measured_size();
        if self.vertical_tabs.get() {
            let sidebar = chrome::SIDEBAR_WIDTH.min(width);
            (sidebar, 0, (width - sidebar).max(0), height)
        } else {
            let top = self.chrome_height();
            (0, top, width, (height - top).max(0))
        }
    }

    fn activate(&self) {
        let tab_id = self.active_tab_id();
        if !self.ensure_view(tab_id) {
            return;
        }
        // Views stay in least-recently-used order: the active one moves last,
        // so sleep picks the stalest inactive tab first.
        {
            let mut views = self.views.borrow_mut();
            if let Some(index) = views.iter().position(|view| view.tab_id == tab_id) {
                let view = views.remove(index);
                views.push(view);
            }
        }
        let (x, y, width, content_height) = self.content_bounds();
        let mut active_view = None;
        {
            let views = self.views.borrow();
            for view in views.iter() {
                let _ = view.controller.set_bounds(0, 0, width, content_height);
                unsafe {
                    let _ = MoveWindow(view.hwnd, x, y, width, content_height, 1);
                    let _ = ShowWindow(
                        view.hwnd,
                        if view.tab_id == tab_id {
                            SW_SHOW
                        } else {
                            SW_HIDE
                        },
                    );
                }
                if view.tab_id == tab_id {
                    active_view = Some(view.view.clone());
                }
            }
        }
        *self.content_view.borrow_mut() = active_view;
        if let Some(tab) = self.tabs.borrow_mut().iter_mut().find(|tab| tab.id == tab_id) {
            tab.sleeping = false;
        }
        self.load_tab(tab_id);
        self.apply_autosave();
        self.discard_extra_views(tab_id);
        self.push();
    }

    /// Puts an inactive tab to sleep: its renderer is destroyed and the page
    /// reloads from the tab URL when the tab is selected again.
    fn discard_tab(&self, tab_id: usize) {
        if tab_id == self.active_tab_id() || self.view_index(tab_id).is_none() {
            return;
        }
        self.destroy_view(tab_id);
        if let Some(tab) = self.tabs.borrow_mut().iter_mut().find(|tab| tab.id == tab_id) {
            tab.sleeping = true;
            tab.blocked = 0;
        }
        stage(&format!("tab {tab_id} asleep"));
    }

    /// Keeps at most [`MAX_LIVE_VIEWS`] renderers alive: the first inactive,
    /// unpinned tabs in least-recently-used order go to sleep, so memory
    /// follows the tabs in use, not the tabs ever opened.
    fn discard_extra_views(&self, active_id: usize) {
        let excess = self.views.borrow().len().saturating_sub(MAX_LIVE_VIEWS);
        if excess == 0 {
            return;
        }
        let candidates: Vec<usize> = self
            .views
            .borrow()
            .iter()
            .map(|view| view.tab_id)
            .filter(|id| *id != active_id && self.tab(*id).is_some_and(|tab| !tab.pinned))
            .take(excess)
            .collect();
        for id in candidates {
            self.discard_tab(id);
        }
    }

    fn layout(&self) {
        let (width, height) = self.measured_size();
        let (x, y, content_width, content_height) = self.content_bounds();
        let (chrome_width, chrome_height) = if self.vertical_tabs.get() {
            (x, height)
        } else {
            (width, y)
        };
        if let Some(hwnd) = self.chrome_hwnd.get() {
            unsafe {
                let _ = MoveWindow(hwnd, 0, 0, chrome_width, chrome_height, 1);
            }
        }
        if let Some(controller) = self.chrome_controller.borrow().as_ref() {
            let _ = controller.set_bounds(0, 0, chrome_width, chrome_height);
        }
        for view in self.views.borrow().iter() {
            unsafe {
                let _ = MoveWindow(view.hwnd, x, y, content_width, content_height, 1);
            }
            let _ = view.controller.set_bounds(0, 0, content_width, content_height);
        }
        self.layout_browser_menu();
    }

    fn show(&self, page_url: &str, html: &str) {
        let tab_id = self.active_tab_id();
        self.set_tab_url(tab_id, page_url);
        // Internal pages render instantly, so their tab title should not wait
        // for a document title event that may never come.
        self.set_tab_title(tab_id, &display_title(page_url, self.language.get()));
        self.mark_loaded(tab_id);
        let token = trusted_page::nonce();
        let localized = kitten_shell::localization::localize_document(html, self.language.get());
        let html = token.as_ref().map_or_else(|| localized.clone(), |nonce| trusted_page::equip(&localized, nonce));
        self.set_local_token(tab_id, token);
        self.set_scripts(true);
        let view = self.content_view.borrow().clone();
        match view {
            Some(view) => match view.navigate_to_string(&html) {
                Ok(()) => stage(&format!("internal page {page_url}: {} bytes", html.len())),
                Err(error) => eprintln!("[show] {page_url} failed: {error:?}"),
            },
            None => eprintln!("[show] {page_url}: no content view"),
        }
        self.push();
    }

    fn show_settings(&self) {
        let account = self.accounts.borrow().active_account().name.clone();
        let html = settings_page(
            self.language.get(),
            &self.engine.borrow(),
            self.safe_view.get(),
            self.protection.get(),
            self.https_only.get(),
            self.restore_session.get(),
            self.bookmarks_bar.get(),
            self.vertical_tabs.get(),
            self.autosave.get(),
            &account,
            self.zoom.get(),
            &self.store.directory().to_string_lossy(),
        );
        self.show("kitten://settings", &html);
    }

    fn show_permissions(&self) {
        let html = permissions_page(self.language.get(), &self.permissions.borrow());
        self.show("kitten://permissions", &html);
    }

    fn handle_permission(&self, tab_id: usize, args: &PermissionRequestedArgs) {
        let Some(key) = permission_key(args.kind()) else { return };
        let Some(origin) = Permissions::normalize_origin(&args.uri()) else { return };
        if tab_id != self.active_tab_id() || self.view_for(tab_id)
            .and_then(|view| Permissions::normalize_origin(&view.source())).as_ref() != Some(&origin)
        {
            return;
        }
        let remembered = self.permissions.borrow().get(&origin, key);
        let allowed = remembered.unwrap_or_else(|| {
            let answer = prompt_permission(
                self.window.get().unwrap_or(std::ptr::null_mut()),
                &origin,
                &kitten_shell::permissions::permission_label(key, self.language.get()),
                self.language.get(),
            );
            self.permissions.borrow_mut().remember(&origin, key, answer);
            self.save_permissions();
            answer
        });
        if allowed {
            let _ = args.set_state(PermissionState::Allow);
        }
    }

    fn save_permissions(&self) {
        if !self.private {
            let _ = self.store.save_permissions(&self.permissions.borrow());
        }
    }

    fn show_tabs(&self) {
        let rows: Vec<(String, String, bool)> = {
            let tabs = self.tabs.borrow();
            let active = self.active_index();
            tabs.iter()
                .enumerate()
                .map(|(index, tab)| {
                    let title = if tab.title.is_empty() {
                        display_title(&tab.url, self.language.get())
                    } else {
                        tab.title.clone()
                    };
                    (title, tab.url.clone(), index == active)
                })
                .collect()
        };
        let html = tabs_page(self.language.get(), &rows);
        self.show("kitten://tabs", &html);
    }

    fn show_accounts(&self) {
        let html = accounts_page(self.language.get(), &self.accounts.borrow());
        self.show("kitten://accounts", &html);
    }

    /// Makes `id` the active account and reopens the browser on its profile.
    fn switch_account(&self, id: &str) {
        if self.private { return; }
        let mut accounts = self.accounts.borrow_mut();
        if !accounts.switch(id) {
            return;
        }
        let _ = accounts.save(&self.root);
        drop(accounts);
        Self::relaunch();
    }

    /// Adds an account, makes it active and reopens the browser on it.
    fn create_account(&self, name: &str) {
        if self.private { return; }
        let mut accounts = self.accounts.borrow_mut();
        let Some(account) = accounts.create(name) else {
            stage("account limit reached");
            return;
        };
        accounts.switch(&account.id);
        let _ = accounts.save(&self.root);
        drop(accounts);
        Self::relaunch();
    }

    /// Deletes an inactive account and its profile folder after confirmation.
    fn delete_account(&self, id: &str) {
        if self.private { return; }
        let Some(name) = self
            .accounts
            .borrow()
            .account(id)
            .map(|account| account.name.clone())
        else {
            return;
        };
        if self.accounts.borrow().active == id {
            return;
        }
        let hwnd = self.window.get().unwrap_or(std::ptr::null_mut());
        let question = ui_text(
            self.language.get(),
            "Supprimer le compte « %1 » et toutes ses données ?\n\
             Historique, favoris, session et index de recherche seront perdus.",
            "Delete the account \"%1\" and all its data?\n\
             History, bookmarks, session and search index will be lost.",
        )
        .replace("%1", &name);
        if !confirm(hwnd, &question) {
            return;
        }
        let mut updated = self.accounts.borrow().clone();
        let Some(removed) = updated.remove(id) else {
            return;
        };
        let Ok(path) = kitten_shell::accounts::checked_profile_dir(&self.root, &removed.dir) else {
            return;
        };
        if path.exists() {
            if let Err(error) = std::fs::remove_dir_all(path) {
                eprintln!("[account] profile removal failed: {error}");
                return;
            }
        }
        if updated.save(&self.root).is_ok() {
            *self.accounts.borrow_mut() = updated;
        }
        self.show_accounts();
    }

    /// Reopens the executable so it loads the profile of the active account.
    fn relaunch() {
        if let Ok(exe) = std::env::current_exe() {
            match std::process::Command::new(exe).spawn() {
                Ok(_) => quit(),
                Err(error) => eprintln!("[account] relaunch failed: {error}"),
            }
        }
    }

    /// Rebuilds the chrome document after a language or engine change.
    fn refresh_chrome(&self) {
        if let Some(view) = self.chrome_view.borrow().as_ref() {
            self.chrome_document_pending.set(true);
            let _ = view.navigate_to_string(&chrome::html_for(
                self.private,
                search_engine_name(&self.engine.borrow()),
                self.language.get(),
                self.vertical_tabs.get(),
            ));
        }
        self.push();
    }

    fn show_downloads(&self) {
        self.remember_downloads();
        let rows = self.download_rows();
        let html = downloads::downloads_page(self.language.get(), &rows);
        self.show("kitten://downloads", &html);
    }

    fn show_history(&self) {
        let html = history_page(self.language.get(), &self.history.borrow().entries);
        self.show("kitten://history", &html);
    }

    fn clear_history(&self) {
        let hwnd = self.window.get().unwrap_or(std::ptr::null_mut());
        let question = ui_text(
            self.language.get(),
            "Effacer tout l’historique et les pages visitées de l’index local ?",
            "Clear the whole history and the visited pages from the local index?",
        );
        if confirm(hwnd, &question) {
            self.history.borrow_mut().clear();
            self.index.borrow_mut().forget_visits();
            if !self.private {
                if let Err(error) = self.store.save_history_clear(&self.history.borrow(), &self.index.borrow()) {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
                    let title: Vec<u16> = "Open Kitten".encode_utf16().chain([0]).collect();
                    let message: Vec<u16> = format!("{}\n{error}", ui_text(
                        self.language.get(),
                        "L’effacement des données locales n’a pas pu être terminé.",
                        "Local data could not be fully cleared.",
                    )).encode_utf16().chain([0]).collect();
                    unsafe { MessageBoxW(hwnd, message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR); }
                }
            }
            self.show_history();
        }
    }

    fn show_bookmarks(&self) {
        let html = bookmarks_page(self.language.get(), &self.bookmarks.borrow());
        self.show("kitten://bookmarks", &html);
    }

    fn show_index(&self) {
        let html = kitten_shell::index_page(self.language.get(), &self.index.borrow());
        self.show("kitten://index", &html);
    }

    /// Answers a query from the local index and renders the results page.
    fn run_local_search(&self, query: &str) {
        let started = Instant::now();
        let (html, count, top) = {
            let index = self.index.borrow();
            let hits = index.search(query, kitten_shell::MAX_RESULTS);
            let elapsed = started.elapsed().as_millis();
            let html = search_page(self.language.get(), query, &index, &hits, elapsed);
            let top = hits
                .first()
                .map(|hit| format!("{} <{}>", hit.host, hit.url));
            (html, hits.len(), top)
        };
        let address = search_url("kitten", query);
        self.show(&address, &html);
        stage(&format!("local search {query:?}: {count} hits"));
        if let Some(top) = top {
            stage(&format!("top hit {top}"));
        }
    }

    /// Saves the index after a change (never in a private window). Writes are
    /// throttled: the index is several hundred kilobytes and a page load must
    /// not rewrite it every time. [`App::persist`] still saves it on exit.
    fn save_index(&self) {
        if self.private {
            return;
        }
        let now = Instant::now();
        if let Some(last) = self.last_index_save.get() {
            if now.duration_since(last) < Duration::from_secs(2) {
                return;
            }
        }
        self.last_index_save.set(Some(now));
        let _ = self.store.save_search_index(&self.index.borrow());
    }

    fn index_visit(&self, url: &str, title: &str) {
        if self.private {
            return;
        }
        let changed = self.index.borrow_mut().record_visit(url, title);
        if changed {
            self.save_index();
        }
    }

    fn index_title(&self, url: &str, title: &str) {
        if self.private {
            return;
        }
        let changed = self.index.borrow_mut().record_title(url, title);
        if changed {
            self.save_index();
        }
    }

    /// Indexes the visible text of a page once it has finished loading.
    fn index_page(&self, url: &str, title: &str, text: &str) {
        if self.private {
            return;
        }
        let changed = self.index.borrow_mut().record_page(url, title, text);
        if changed {
            self.save_index();
        }
    }

    fn download_rows(&self) -> Vec<DownloadRow> {
        let live: Vec<DownloadRow> = self
            .downloads
            .borrow()
            .iter()
            .map(|item| {
                let received = item.operation.bytes_received();
                let total = item.operation.total_bytes_to_receive();
                let label = downloads::download_state_label(
                    self.language.get(),
                    live_download_state(&item.operation),
                );
                let state = if total > 0 {
                    format!("{} / {} · {label}", human_size(received), human_size(total))
                } else {
                    format!("{} · {label}", human_size(received))
                };
                DownloadRow {
                    name: download_name(&item.path),
                    url: item.url.clone(),
                    state,
                    can_pause: item.operation.state() == DownloadState::InProgress,
                    can_resume: item.operation.state() == DownloadState::Interrupted
                        && item.operation.can_resume(),
                }
            })
            .collect();
        let paths: Vec<String> = self
            .downloads
            .borrow()
            .iter()
            .map(|item| item.path.clone())
            .collect();
        let mut rows = live;
        for saved in self.saved_downloads.borrow().iter() {
            if paths.iter().any(|path| path == &saved.path) {
                continue;
            }
            rows.push(DownloadRow {
                name: download_name(&saved.path),
                url: saved.url.clone(),
                state: downloads::download_state_label(self.language.get(), &saved.state),
                can_pause: false,
                can_resume: false,
            });
        }
        rows
    }

    /// Copies finished downloads into the profile so the list survives a restart.
    fn remember_downloads(&self) {
        if self.private {
            return;
        }
        let mut saved = self.saved_downloads.borrow_mut();
        for item in self.downloads.borrow().iter() {
            let state = live_download_state(&item.operation).to_owned();
            match saved.iter_mut().find(|entry| entry.path == item.path) {
                Some(entry) => {
                    entry.url = item.url.clone();
                    entry.state = state;
                }
                None => saved.insert(
                    0,
                    SavedDownload {
                        url: item.url.clone(),
                        path: item.path.clone(),
                        state,
                    },
                ),
            }
        }
        saved.truncate(100);
        let _ = self.store.save_saved_downloads(&saved);
    }

    /// Paths in the same order as [`App::download_rows`], for open/reveal links.
    fn download_paths(&self) -> Vec<String> {
        let mut paths: Vec<String> = self
            .downloads
            .borrow()
            .iter()
            .map(|item| item.path.clone())
            .collect();
        for saved in self.saved_downloads.borrow().iter() {
            if !paths.iter().any(|path| path == &saved.path) {
                paths.push(saved.path.clone());
            }
        }
        paths
    }

    fn completed_download_path(&self, position: usize) -> Option<String> {
        let path = self.download_paths().get(position)?.clone();
        let completed = self.downloads.borrow().iter().find(|item| item.path == path)
            .map(|item| item.operation.state() == DownloadState::Completed)
            .unwrap_or_else(|| self.saved_downloads.borrow().iter()
                .any(|item| item.path == path && item.state.eq_ignore_ascii_case("completed")));
        let file = Path::new(&path);
        (completed && file.is_absolute() && file.is_file()).then_some(path)
    }

    fn import_bookmarks(&self) {
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        let filter: Vec<u16> =
            "Favoris et fichiers texte\0*.html;*.htm;*.txt\0Tous les fichiers\0*.*\0\0"
                .encode_utf16()
                .collect();
        let title: Vec<u16> = "Importer des favoris"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let mut file = vec![0u16; 4096];
        let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        dialog.hwndOwner = self.window.get().unwrap_or(std::ptr::null_mut());
        dialog.lpstrFilter = filter.as_ptr();
        dialog.lpstrFile = file.as_mut_ptr();
        dialog.nMaxFile = file.len() as u32;
        dialog.lpstrTitle = title.as_ptr();
        dialog.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
        if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
            return;
        }
        let length = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        let path = String::from_utf16_lossy(&file[..length]);
        let Ok(bytes) = std::fs::read(&path) else {
            return;
        };
        let text = String::from_utf8_lossy(&bytes);
        let imported = import_bookmarks(&extract_urls(&text));
        let added = {
            let mut bookmarks = self.bookmarks.borrow_mut();
            let before = bookmarks.len();
            merge_bookmarks(&mut bookmarks, imported);
            bookmarks[before..].to_vec()
        };
        for url in &added {
            self.index.borrow_mut().record_bookmark(url);
        }
        if !added.is_empty() {
            self.save_index();
            self.persist();
        }
        self.show_bookmarks();
    }

    /// Handles a `kitten://` page. Returns `false` when the URL is unknown.
    fn internal(&self, page: &str) -> bool {
        if let Some(query) = local_search_query(page) {
            self.run_local_search(&query);
            return true;
        }
        let lower = page.trim_end_matches('/').to_ascii_lowercase();
        let language = self.language.get();
        if lower == "kitten://home" {
            let indexed = self.index.borrow().len();
            let recent: Vec<(String, String)> = self
                .history
                .borrow()
                .entries
                .iter()
                .filter(|entry| entry.url.starts_with("http"))
                .take(6)
                .map(|entry| {
                    let title = if entry.title.is_empty() {
                        display_title(&entry.url, language)
                    } else {
                        entry.title.clone()
                    };
                    (title, entry.url.clone())
                })
                .collect();
            let html = home_page(
                language,
                self.private,
                &self.engine.borrow(),
                indexed,
                &recent,
            );
            self.show("kitten://home", &html);
            return true;
        }
        if lower == "kitten://privacy" {
            let html = privacy_page(language);
            self.show("kitten://privacy", &html);
            return true;
        }
        if lower == "kitten://settings" {
            self.show_settings();
            return true;
        }
        if lower == "kitten://about" {
            self.show("kitten://about", &kitten_shell::pages::about_page(language));
            return true;
        }
        if lower == "kitten://history" {
            self.show_history();
            return true;
        }
        if lower == "kitten://downloads" {
            self.show_downloads();
            return true;
        }
        if lower == "kitten://bookmarks" {
            self.show_bookmarks();
            return true;
        }
        if lower == "kitten://index" {
            self.show_index();
            return true;
        }
        if lower == "kitten://action/forgetvisits" {
            self.index.borrow_mut().forget_visits();
            self.save_index();
            self.show_index();
            return true;
        }
        if lower == "kitten://import" {
            self.import_bookmarks();
            return true;
        }
        if lower == "kitten://action/private" {
            Self::spawn_private();
            return true;
        }
        if matches!(lower.as_str(), "kitten://action/clearhistory" | "kitten://history/clear") {
            self.clear_history();
            return true;
        }
        if let Some(position) = lower.strip_prefix("kitten://history/delete/") {
            if let Ok(position) = position.parse::<usize>() {
                let removed = {
                    let mut history = self.history.borrow_mut();
                    if position < history.entries.len() {
                        Some(history.entries.remove(position))
                    } else {
                        None
                    }
                };
                if let Some(entry) = removed {
                    self.index.borrow_mut().forget_visit(&entry.url);
                    self.persist();
                }
            }
            self.show_history();
            return true;
        }
        if let Some(position) = lower.strip_prefix("kitten://bookmark/remove/") {
            if let Ok(position) = position.parse::<usize>() {
                let mut bookmarks = self.bookmarks.borrow_mut();
                if position < bookmarks.len() {
                    let url = bookmarks.remove(position);
                    drop(bookmarks);
                    self.index.borrow_mut().forget_bookmark(&url);
                    self.persist();
                }
            }
            self.show_bookmarks();
            return true;
        }
        if lower == "kitten://permissions" {
            self.show_permissions();
            return true;
        }
        if let Some(position) = lower.strip_prefix("kitten://permissions/revoke/") {
            if let Ok(position) = position.parse::<usize>() {
                self.permissions.borrow_mut().forget(position);
                self.save_permissions();
            }
            self.show_permissions();
            return true;
        }
        if lower == "kitten://tabs" {
            self.show_tabs();
            return true;
        }
        if let Some(position) = lower.strip_prefix("kitten://tab/switch/") {
            if let Ok(position) = position.parse::<usize>() {
                self.switch_tab(position);
            }
            return true;
        }
        if lower == "kitten://action/opendata" {
            let folder = self.store.directory().to_string_lossy().to_string();
            open_path(&folder);
            self.show_settings();
            return true;
        }
        if lower == "kitten://action/resetprefs" {
            let hwnd = self.window.get().unwrap_or(std::ptr::null_mut());
            let question = ui_text(
                self.language.get(),
                "Rétablir tous les réglages par défaut ? L’historique, les favoris et les comptes sont conservés.",
                "Restore every default setting? History, bookmarks and accounts are kept.",
            );
            if confirm(hwnd, &question) {
                let defaults = Preferences::default();
                self.language.set(language_from_code(&defaults.language));
                *self.engine.borrow_mut() = defaults.search_engine.clone();
                self.safe_view.set(defaults.prefer_safe_view);
                self.protection.set(defaults.strict_tracking);
                *self.site_shields.borrow_mut() = ShieldSettings::default();
                self.save_shields();
                self.https_only.set(defaults.https_only);
                self.http_exempt.borrow_mut().clear();
                self.https_upgrades.borrow_mut().clear();
                self.vertical_tabs.set(defaults.vertical_tabs);
                self.collapsed_groups.borrow_mut().clear();
                self.restore_session.set(defaults.restore_session);
                self.bookmarks_bar.set(defaults.show_bookmarks_bar);
                self.autosave.set(defaults.password_autosave);
                self.zoom.set(defaults.default_zoom);
                self.with_active_controller(|controller| {
                    let _ = controller.set_zoom_factor(defaults.default_zoom);
                });
                self.persist();
                self.layout();
                self.refresh_chrome();
            }
            self.show_settings();
            return true;
        }
        if lower.starts_with("kitten://allowhttp/") {
            // The HTTPS-Only warning page asks to continue over plain HTTP for
            // this host during the session; the URL itself travelled encoded.
            let target = kitten_shell::percent_decode(&page["kitten://allowhttp/".len()..]);
            let plain_http = target
                .split_once("://")
                .is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("http"));
            if plain_http {
                if let Some(host) = site_host(&target) {
                    stage(&format!("http allowed for {host} (this session)"));
                    self.http_exempt.borrow_mut().insert(host);
                }
                self.navigate(&target);
            }
            return true;
        }
        let pause = lower
            .strip_prefix("kitten://downloads/pause/")
            .map(|rest| (rest, true));
        let resume = lower
            .strip_prefix("kitten://downloads/resume/")
            .map(|rest| (rest, false));
        if let Some((position, pause)) = pause.or(resume) {
            // Live downloads come first in the row list, so the page position
            // indexes the session's DownloadItem list directly.
            if let Ok(position) = position.parse::<usize>() {
                let downloads = self.downloads.borrow();
                if let Some(item) = downloads.get(position) {
                    let outcome = if pause {
                        Some(item.operation.pause())
                    } else if item.operation.can_resume() {
                        Some(item.operation.resume())
                    } else {
                        None
                    };
                    let verb = if pause { "paused" } else { "resumed" };
                    match outcome {
                        Some(Ok(())) => stage(&format!("download {verb}")),
                        Some(Err(error)) => {
                            stage(&format!("download {verb} failed: {error:?}"))
                        }
                        None => {}
                    }
                }
            }
            self.show_downloads();
            return true;
        }
        if lower == "kitten://downloads/clear" {
            self.downloads.borrow_mut().clear();
            self.saved_downloads.borrow_mut().clear();
            if !self.private {
                let _ = self.store.save_saved_downloads(&[]);
            }
            self.push();
            self.show_downloads();
            return true;
        }
        if let Some(position) = lower.strip_prefix("kitten://downloads/open/") {
            if let Ok(position) = position.parse::<usize>() {
                if let Some(path) = self.completed_download_path(position) {
                    let hwnd = self.window.get().unwrap_or(std::ptr::null_mut());
                    let question = ui_text(self.language.get(),
                        "Ouvrir ce fichier téléchargé avec Windows ?\n%1",
                        "Open this downloaded file in Windows?\n%1",
                    ).replace("%1", &path);
                    if confirm(hwnd, &question) && !open_path(&path) {
                        let message = ui_text(
                            self.language.get(),
                            "Impossible d’ouvrir %1.",
                            "Could not open %1.",
                        )
                        .replace("%1", &path);
                        confirm(hwnd, &message);
                    }
                }
            }
            self.show_downloads();
            return true;
        }
        if let Some(position) = lower.strip_prefix("kitten://downloads/reveal/") {
            if let Ok(position) = position.parse::<usize>() {
                let path = self.download_paths().get(position).cloned();
                if let Some(path) = path {
                    reveal_path(&path);
                }
            }
            self.show_downloads();
            return true;
        }
        if lower == "kitten://accounts" {
            self.show_accounts();
            return true;
        }
        if let Some(id) = lower.strip_prefix("kitten://account/delete/") {
            self.delete_account(id);
            return true;
        }
        if let Some(id) = lower.strip_prefix("kitten://account/") {
            self.switch_account(id);
            return true;
        }
        if let Some(percent) = lower.strip_prefix("kitten://zoom/") {
            if let Ok(percent) = percent.parse::<f64>() {
                let zoom = normalized_zoom(percent / 100.0);
                self.zoom.set(zoom);
                self.persist_prefs();
                self.with_active_controller(|controller| {
                    let _ = controller.set_zoom_factor(zoom);
                });
                self.show_settings();
            }
            return true;
        }
        if let Some(code) = lower.strip_prefix("kitten://lang/") {
            stage(&format!("language request {code}"));
            self.language.set(language_from_code(code));
            self.persist();
            self.refresh_chrome();
            self.show_settings();
            return true;
        }
        if let Some(engine) = lower.strip_prefix("kitten://search/") {
            stage(&format!("engine request {engine}"));
            *self.engine.borrow_mut() = normalized_search_engine(engine);
            self.persist();
            self.refresh_chrome();
            self.show_settings();
            return true;
        }
        if lower.starts_with("kitten://") {
            // An unknown internal page must say so instead of handing the
            // custom scheme to the renderer, which cannot load it.
            let html = error_page(
                language,
                &ui_text(
                    language,
                    "Cette page interne n’existe pas.",
                    "This internal page does not exist.",
                ),
                page,
            );
            self.show(page, &html);
            return true;
        }
        if let Some(key) = lower.strip_prefix("kitten://toggle/") {
            match key {
                "safeview" => self.safe_view.set(!self.safe_view.get()),
                "strict" => self.protection.set(!self.protection.get()),
                "https" => self.https_only.set(!self.https_only.get()),
                "vertical" => {
                    self.vertical_tabs.set(!self.vertical_tabs.get());
                    self.layout();
                    self.refresh_chrome();
                }
                "restore" => self.restore_session.set(!self.restore_session.get()),
                "bookmarks" => {
                    self.bookmarks_bar.set(!self.bookmarks_bar.get());
                    self.layout();
                }
                "autosave" => {
                    self.autosave.set(!self.autosave.get());
                    self.apply_autosave();
                }
                _ => {}
            }
            self.persist();
            self.show_settings();
            return true;
        }
        false
    }

    fn start_safe_view(&self, tab_id: usize, url: &str) {
        let Some(view) = self.view_for(tab_id) else {
            return;
        };
        safeview_async::start(
            view,
            self.window.get(),
            url,
            self.shields_for_url(url),
            self.language.get(),
        );
        self.mark_loaded(tab_id);
    }

    /// Navigates the active tab. Tracking parameters are stripped from web
    /// addresses before the request leaves the browser.
    fn navigate(&self, target: &str) {
        if target.is_empty() {
            return;
        }
        let target = if target.starts_with("http://") || target.starts_with("https://") {
            clean_url(target)
        } else {
            target.to_owned()
        };
        // HTTPS-Only upgrades a typed or navigated HTTP address before it loads.
        let target = self.upgrade_for_load(&target).unwrap_or(target);
        let tab_id = self.active_tab_id();
        if !self.ensure_view(tab_id) {
            return;
        }
        if self.internal(&target) {
            return;
        }
        self.set_local_token(tab_id, None);
        stage(&format!("navigate tab {tab_id} -> {target}"));
        self.set_tab_url(tab_id, &target);
        self.mark_loaded(tab_id);
        if self.safe_view.get() {
            self.start_safe_view(tab_id, &target);
        } else {
            // A tab that showed a Safe View page keeps scripting off until the
            // next normal navigation re-enables it, unless the site blocks
            // scripts on purpose.
            self.load_web(tab_id, &target);
        }
        self.push();
    }

    /// Opens `target` in a new tab and focuses it.
    fn open_tab(&self, target: &str) {
        if self.tabs.borrow().len() >= MAX_TABS {
            stage(&format!("tab limit reached ({MAX_TABS})"));
            return;
        }
        let target = if target.trim().is_empty() {
            "kitten://home".to_owned()
        } else {
            target.to_owned()
        };
        let id = {
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            id
        };
        self.tabs.borrow_mut().push(Tab::new(id, target.clone()));
        let index = self.tabs.borrow().len() - 1;
        self.active.set(index);
        *self.url.borrow_mut() = target.clone();
        self.activate();
        self.persist_session();
    }

    /// Remembers a closed tab so `Ctrl+Shift+T` can restore it.
    fn remember_closed(&self, tab: &Tab, position: usize) {
        let mut closed = self.closed.borrow_mut();
        if closed.len() >= MAX_CLOSED_TABS {
            closed.remove(0);
        }
        closed.push(ClosedTab {
            url: tab.url.clone(),
            title: tab.title.clone(),
            pinned: tab.pinned,
            group: tab.group.clone(),
            position,
        });
    }

    /// Restores the most recently closed tab at its original position.
    fn reopen_closed_tab(&self) {
        let Some(tab) = self.closed.borrow_mut().pop() else {
            return;
        };
        let id = {
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            id
        };
        let position = tab.position.min(self.tabs.borrow().len());
        let mut restored = Tab::new(id, tab.url.clone());
        restored.title = tab.title;
        restored.pinned = tab.pinned;
        restored.group = tab.group;
        self.tabs.borrow_mut().insert(position, restored);
        self.active.set(position);
        *self.url.borrow_mut() = tab.url;
        self.activate();
        self.persist_session();
    }

    /// Opens a copy of a tab right after it.
    fn duplicate_tab(&self, index: usize) {
        let Some(tab) = self.tabs.borrow().get(index).cloned() else {
            return;
        };
        let id = {
            let id = self.next_id.get() + 1;
            self.next_id.set(id);
            id
        };
        let mut copy = Tab::new(id, tab.url.clone());
        copy.title = tab.title;
        copy.pinned = tab.pinned;
        copy.group = tab.group;
        self.tabs.borrow_mut().insert(index + 1, copy);
        self.active.set(index + 1);
        *self.url.borrow_mut() = tab.url;
        self.activate();
        self.persist_session();
    }

    /// Closes every tab except `index`, remembering them for reopening.
    fn close_other_tabs(&self, index: usize) {
        if index >= self.tabs.borrow().len() {
            return;
        }
        let keep_id = self.tabs.borrow()[index].id;
        let removed: Vec<(usize, Tab)> = self
            .tabs
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, tab)| tab.id != keep_id)
            .map(|(position, tab)| (position, tab.clone()))
            .collect();
        if removed.is_empty() {
            return;
        }
        for (_, tab) in &removed {
            self.destroy_view(tab.id);
        }
        for (position, tab) in removed.iter().rev() {
            self.remember_closed(tab, *position);
        }
        let kept = self.tabs.borrow()[index].clone();
        self.tabs.borrow_mut().clear();
        self.tabs.borrow_mut().push(kept);
        self.active.set(0);
        self.activate();
        self.persist_session();
    }

    /// Tabs are numbered from 1; 9 always means the last tab.
    fn select_tab(&self, number: usize) {
        let len = self.tabs.borrow().len();
        if len == 0 {
            return;
        }
        let index = if number >= 9 {
            len - 1
        } else {
            number.saturating_sub(1)
        };
        if index < len {
            self.switch_tab(index);
        }
    }

    fn destroy_view(&self, tab_id: usize) {
        let Some(index) = self.view_index(tab_id) else {
            return;
        };
        let view = {
            let mut views = self.views.borrow_mut();
            if index < views.len() {
                Some(views.remove(index))
            } else {
                None
            }
        };
        if let Some(view) = view {
            let _ = view.controller.close();
            unsafe {
                let _ = DestroyWindow(view.hwnd);
            }
        }
    }

    fn close_tab(&self, index: usize) {
        let len = self.tabs.borrow().len();
        if index >= len {
            return;
        }
        let tab = self.tabs.borrow()[index].clone();
        self.remember_closed(&tab, index);
        let id = tab.id;
        self.destroy_view(id);
        if len == 1 {
            let new_id = {
                let id = self.next_id.get() + 1;
                self.next_id.set(id);
                id
            };
            self.tabs.borrow_mut()[0] = Tab::new(new_id, "kitten://home".to_owned());
            self.active.set(0);
            *self.url.borrow_mut() = "kitten://home".to_owned();
            self.activate();
            self.persist_session();
            return;
        }
        self.tabs.borrow_mut().remove(index);
        let new_index = self.active.get().min(self.tabs.borrow().len() - 1);
        self.active.set(new_index);
        let url = self.tabs.borrow()[new_index].url.clone();
        *self.url.borrow_mut() = url;
        self.activate();
        self.persist_session();
    }

    /// Moves a tab to another position; renderers are keyed by tab id, so they
    /// survive the move and keep their page state.
    fn move_tab(&self, from: usize, to: usize) {
        let len = self.tabs.borrow().len();
        if from >= len || to >= len || from == to {
            return;
        }
        let active_id = self.active_tab_id();
        {
            let mut tabs = self.tabs.borrow_mut();
            let tab = tabs.remove(from);
            tabs.insert(to, tab);
        }
        if let Some(position) = self
            .tabs
            .borrow()
            .iter()
            .position(|tab| tab.id == active_id)
        {
            self.active.set(position);
        }
        self.persist_session();
        self.push();
    }

    /// Copies the active address to the clipboard.
    fn copy_address(&self) {
        let url = self.url.borrow().clone();
        if url.is_empty() {
            return;
        }
        let hwnd = self.window.get().unwrap_or(std::ptr::null_mut());
        if !copy_text(hwnd, &url) {
            stage("clipboard copy failed");
        }
    }

    fn switch_tab(&self, index: usize) {
        if index >= self.tabs.borrow().len() {
            return;
        }
        self.active.set(index);
        let url = self.tabs.borrow()[index].url.clone();
        *self.url.borrow_mut() = url;
        self.activate();
        self.persist_session();
    }

    fn next_tab(&self) {
        let len = self.tabs.borrow().len();
        if len > 1 {
            self.switch_tab((self.active_index() + 1) % len);
        }
    }

    fn previous_tab(&self) {
        let len = self.tabs.borrow().len();
        if len > 1 {
            self.switch_tab((self.active_index() + len - 1) % len);
        }
    }

    fn toggle_pin(&self, index: usize) {
        let active_id = self.active_tab_id();
        {
            let mut tabs = self.tabs.borrow_mut();
            if index >= tabs.len() {
                return;
            }
            let mut tab = tabs.remove(index);
            tab.pinned = !tab.pinned;
            if tab.pinned {
                tabs.insert(0, tab);
            } else {
                let pinned = tabs.iter().filter(|tab| tab.pinned).count();
                tabs.insert(pinned, tab);
            }
        }
        if let Some(position) = self
            .tabs
            .borrow()
            .iter()
            .position(|tab| tab.id == active_id)
        {
            self.active.set(position);
        }
        self.persist();
        self.push();
    }

    /// Removes one bookmark from the bar and from the local index.
    fn remove_bookmark(&self, url: &str) {
        let removed = {
            let mut bookmarks = self.bookmarks.borrow_mut();
            match bookmarks.iter().position(|bookmark| bookmark == url) {
                Some(index) => {
                    bookmarks.remove(index);
                    true
                }
                None => false,
            }
        };
        if removed {
            self.index.borrow_mut().forget_bookmark(url);
            self.save_index();
            self.persist();
            self.push();
        }
    }

    /// Native context menu for one bookmark on the bar.
    fn open_bookmark_menu(&self, url: &str) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW,
            SetForegroundWindow, TrackPopupMenu, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD,
            TPM_TOPALIGN, WM_NULL,
        };
        let Some(hwnd) = self.window.get() else {
            return;
        };
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let language = self.language.get();
        let entries: [(String, usize); 2] = [
            (
                ui_text(
                    language,
                    "Ouvrir dans un nouvel onglet",
                    "Open in a new tab",
                ),
                1,
            ),
            (
                ui_text(language, "Retirer des favoris", "Remove bookmark"),
                2,
            ),
        ];
        for (label, id) in &entries {
            let label: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                AppendMenuW(menu, MF_STRING, *id, label.as_ptr());
            }
        }
        let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut point);
            SetForegroundWindow(hwnd);
        }
        let selected = unsafe {
            TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
                point.x,
                point.y,
                0,
                hwnd,
                std::ptr::null(),
            )
        };
        unsafe {
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
        match selected {
            1 => self.open_tab(url),
            2 => self.remove_bookmark(url),
            _ => {}
        }
    }

    fn toggle_bookmark(&self) {
        let url = self.url.borrow().clone();
        if !url.starts_with("http") {
            return;
        }
        let removed = {
            let mut bookmarks = self.bookmarks.borrow_mut();
            match bookmarks.iter().position(|bookmark| *bookmark == url) {
                Some(index) => {
                    bookmarks.remove(index);
                    true
                }
                None => {
                    bookmarks.push(url.clone());
                    false
                }
            }
        };
        if removed {
            self.index.borrow_mut().forget_bookmark(&url);
        } else {
            self.index.borrow_mut().record_bookmark(&url);
        }
        self.save_index();
        self.persist();
        self.push();
    }

    fn session_tabs(&self) -> Vec<SessionTab> {
        self.tabs
            .borrow()
            .iter()
            .map(|tab| SessionTab {
                url: tab.url.clone(),
                pinned: tab.pinned,
                group: tab.group.clone(),
            })
            .collect()
    }

    /// Writes only the history (a late page title must not rewrite the index).
    fn persist_history(&self) {
        if self.private {
            return;
        }
        let _ = self.store.save_history(&self.history.borrow());
    }

    /// Writes only the session: tab switches must stay cheap, while the full
    /// [`App::persist`] also rewrites the search index.
    fn persist_session(&self) {
        if self.private {
            return;
        }
        let session = Session::from_tabs(&self.session_tabs(), self.active_index());
        let _ = self.store.save_session(&session);
    }

    /// Writes prefs, history, bookmarks and the session (never in private mode).
    fn persist(&self) {
        if self.private {
            return;
        }
        self.persist_prefs();
        if !self.downloads.borrow().is_empty() {
            self.remember_downloads();
        }
        let _ = self.store.save_history(&self.history.borrow());
        let _ = self.store.save_bookmarks(&self.bookmarks.borrow());
        let session = Session::from_tabs(&self.session_tabs(), self.active_index());
        let _ = self.store.save_session(&session);
        let _ = self.store.save_search_index(&self.index.borrow());
    }

    /// Writes only the preferences (zoom changes must not rewrite the index).
    fn persist_prefs(&self) {
        if self.private {
            return;
        }
        let mut prefs = self.store.load_prefs();
        prefs.language = language_code(self.language.get()).to_owned();
        prefs.search_engine = self.engine.borrow().clone();
        prefs.prefer_safe_view = self.safe_view.get();
        prefs.strict_tracking = self.protection.get();
        prefs.https_only = self.https_only.get();
        prefs.restore_session = self.restore_session.get();
        prefs.show_bookmarks_bar = self.bookmarks_bar.get();
        prefs.vertical_tabs = self.vertical_tabs.get();
        prefs.password_autosave = self.autosave.get();
        prefs.default_zoom = self.zoom.get();
        if let Err(error) = self.store.save_prefs(&prefs) {
            eprintln!("[store] prefs: {error}");
        }
    }

    /// Runs `action` against the active tab's controller.
    fn with_active_controller(&self, action: impl FnOnce(&Controller)) {
        let tab_id = self.active_tab_id();
        if let Some(index) = self.view_index(tab_id) {
            let views = self.views.borrow();
            if let Some(view) = views.get(index) {
                action(&view.controller);
            }
        }
    }

    fn zoom(&self, delta: f64) {
        let factor = (self.zoom.get() + delta).clamp(0.25, 5.0);
        self.zoom.set(factor);
        self.apply_zoom(factor);
        self.persist_prefs();
    }

    /// Applies one zoom level to every open renderer, so the chip and the
    /// visible page never disagree after a tab switch.
    fn apply_zoom(&self, factor: f64) {
        for view in self.views.borrow().iter() {
            let _ = view.controller.set_zoom_factor(factor);
        }
    }

    fn reset_zoom(&self) {
        self.zoom.set(1.0);
        self.apply_zoom(1.0);
        self.persist_prefs();
    }

    fn find(&self, text: &str, backwards: bool) {
        if text.is_empty() {
            return;
        }
        let Some(view) = self.content_view.borrow().as_ref().cloned() else {
            return;
        };
        let needle = serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned());
        let script =
            format!("window.find({needle}, false, {backwards}, true, false, false, false)");
        let app = self.clone();
        let _ = view.execute_script(&script, move |result| {
            let found = result
                .map(|value| value.trim().trim_matches('"') == "true")
                .unwrap_or(false);
            app.push_message(serde_json::json!({ "type": "findresult", "found": found }));
        });
    }

    fn open_find_bar(&self) {
        if let Some(view) = self.chrome_view.borrow().as_ref() {
            let _ = view.execute_script(
                "window.__kittenOpenFind && window.__kittenOpenFind()",
                |_| {},
            );
        }
    }

    fn focus_address(&self) {
        if let Some(view) = self.chrome_view.borrow().as_ref() {
            let _ = view.execute_script(
                "(function(){var u=document.getElementById('url');u.focus();u.select()})()",
                |_| {},
            );
        }
    }

    fn reload(&self) {
        let tab_id = self.active_tab_id();
        {
            let mut tabs = self.tabs.borrow_mut();
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == tab_id) {
                tab.blocked = 0;
            }
        }
        let url = self.url.borrow().clone();
        if url.starts_with("kitten://") {
            self.internal(&url);
            return;
        }
        if self.safe_view.get() {
            if url.starts_with("http") {
                self.start_safe_view(tab_id, &url);
            }
        } else if let Some(view) = self.content_view.borrow().as_ref() {
            let _ = view.reload();
        }
        self.push();
    }

    fn go_home(&self) {
        self.navigate("kitten://home");
    }

    /// Shields effective for a URL: the global switch and the site override.
    fn shields_for_url(&self, url: &str) -> bool {
        self.protection.get() && self.site_shields.borrow().enabled_for(url)
    }

    /// `true` when JavaScript must be blocked for a URL (site switch + global).
    fn scripts_blocked_for(&self, url: &str) -> bool {
        self.protection.get() && self.site_shields.borrow().scripts_blocked_for(url)
    }

    fn save_shields(&self) {
        if !self.private {
            let _ = self.store.save_shields(&self.site_shields.borrow());
        }
    }

    /// Loads a web address into one tab's renderer, with the site's script
    /// rule applied. Does nothing when that tab has no renderer.
    fn load_web(&self, tab_id: usize, target: &str) {
        let Some(view) = self.view_for(tab_id) else {
            return;
        };
        set_view_scripts(&view, !self.scripts_blocked_for(target));
        match view.navigate(target) {
            Ok(()) => stage("navigate accepted"),
            Err(error) => eprintln!("[navigate] {target} failed: {error:?}"),
        }
    }

    /// HTTPS-Only: the HTTPS address to load instead of this plain HTTP one.
    /// `None` when the mode is off, the URL is already secure, or the user
    /// allowed this host over HTTP for the session.
    fn upgraded_target(&self, url: &str) -> Option<String> {
        if !self.https_only.get() {
            return None;
        }
        let upgraded = upgrade_to_https(url)?;
        if let Some(host) = site_host(&upgraded) {
            if self.http_exempt.borrow().contains(&host) {
                return None;
            }
        }
        Some(upgraded)
    }

    /// Upgrades an address for loading and remembers the host as upgraded, so
    /// a failed secure load can offer the HTTP fallback.
    fn upgrade_for_load(&self, url: &str) -> Option<String> {
        let upgraded = self.upgraded_target(url)?;
        if let Some(host) = site_host(&upgraded) {
            self.https_upgrades.borrow_mut().insert(host);
        }
        Some(upgraded)
    }

    /// The shield button: on a web page it flips shields for that site only
    /// (Brave model) and reloads the page; on an internal page it flips the
    /// global switch.
    fn toggle_shields(&self) {
        let url = self.url.borrow().clone();
        if let Some(host) = site_host(&url) {
            let enabled = self.site_shields.borrow_mut().toggle(&host);
            stage(&format!(
                "shields for {host}: {}",
                if enabled { "on" } else { "off" }
            ));
            self.save_shields();
            self.reload();
        } else {
            self.protection.set(!self.protection.get());
            self.persist();
            self.push();
        }
    }

    /// Blocks or allows JavaScript for the current site only (menu item).
    fn toggle_site_scripts(&self) {
        let url = self.url.borrow().clone();
        let Some(host) = site_host(&url) else {
            return;
        };
        let blocked = {
            let mut shields = self.site_shields.borrow_mut();
            shields.toggle_scripts(&host);
            // Shields off for the site keep scripts allowed: report what runs.
            shields.scripts_blocked(&host)
        };
        stage(&format!(
            "scripts for {host}: {}",
            if blocked { "blocked" } else { "allowed" }
        ));
        self.save_shields();
        self.reload();
    }

    fn toggle_safe_view(&self) {
        self.safe_view.set(!self.safe_view.get());
        self.persist();
        let url = self.url.borrow().clone();
        if url.starts_with("http") {
            self.navigate(&url);
        }
        self.push();
    }

    fn spawn_private() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--private").spawn();
        }
    }

    /// Native context menu for one tab: pin, duplicate, close the others, close.
    fn open_tab_menu(&self, index: usize) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW,
            SetForegroundWindow, TrackPopupMenu, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN,
            TPM_RETURNCMD, TPM_TOPALIGN, WM_NULL,
        };
        let Some(tab) = self.tabs.borrow().get(index).cloned() else {
            return;
        };
        let Some(hwnd) = self.window.get() else {
            return;
        };
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        let language = self.language.get();
        let text = |french: &str, english: &str| ui_text(language, french, english);
        let mut entries: Vec<(String, usize)> = vec![
            (
                if tab.pinned {
                    text("Détacher l’onglet", "Unpin tab")
                } else {
                    text("Épingler l’onglet", "Pin tab")
                },
                1,
            ),
            (text("Dupliquer l’onglet", "Duplicate tab"), 2),
            (text("Fermer les autres onglets", "Close other tabs"), 3),
        ];
        if index != self.active_index() && self.view_index(tab.id).is_some() && !tab.sleeping {
            entries.push((text("Mettre l’onglet en veille", "Put tab to sleep"), 5));
        }
        entries.push((String::new(), 0));
        for (position, color) in chrome::GROUP_COLORS.iter().enumerate() {
            entries.push((chrome::group_label(language, color), 10 + position));
        }
        if !tab.group.is_empty() {
            entries.push((text("Retirer du groupe", "Remove from group"), 20));
        }
        entries.push((String::new(), 0));
        entries.push((text("Fermer l’onglet", "Close tab"), 4));
        for (label, id) in &entries {
            let label: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let (flags, command) = if *id == 0 {
                (MF_SEPARATOR, 0)
            } else {
                (MF_STRING, *id)
            };
            unsafe {
                AppendMenuW(menu, flags, command, label.as_ptr());
            }
        }
        let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        unsafe {
            GetCursorPos(&mut point);
            SetForegroundWindow(hwnd);
        }
        let selected = unsafe {
            TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
                point.x,
                point.y,
                0,
                hwnd,
                std::ptr::null(),
            )
        };
        unsafe {
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
        match selected {
            1 => self.toggle_pin(index),
            2 => self.duplicate_tab(index),
            3 => self.close_other_tabs(index),
            4 => self.close_tab(index),
            5 => {
                self.discard_tab(tab.id);
                self.push();
            }
            10..=14 => {
                let color = chrome::GROUP_COLORS[(selected - 10) as usize];
                self.set_tab_group(index, color);
            }
            20 => self.set_tab_group(index, ""),
            _ => {}
        }
    }

    /// Assigns a tab to a colour group. An empty or unknown id removes it.
    fn set_tab_group(&self, index: usize, group: &str) {
        let group = if chrome::GROUP_COLORS.contains(&group) {
            group
        } else {
            ""
        };
        if let Some(tab) = self.tabs.borrow_mut().get_mut(index) {
            tab.group = group.to_owned();
        }
        self.persist_session();
        self.push();
    }

    fn layout_browser_menu(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_TOP, SWP_NOACTIVATE};
        if !self.menu_open.get() {
            return;
        }
        let Some((hwnd, controller)) = self.browser_menu.borrow().as_ref()
            .map(|menu| (menu.hwnd, menu.controller.clone())) else {
            return;
        };
        let (width, height) = self.measured_size();
        let top = chrome::TABS_HEIGHT + chrome::TOOLBAR_HEIGHT;
        let menu_width = (width - 16).clamp(1, 370);
        let menu_height = (height - top - 8).clamp(1, 580);
        unsafe {
            SetWindowPos(hwnd, HWND_TOP, (width - menu_width - 8).max(0), top,
                menu_width, menu_height, SWP_NOACTIVATE);
        }
        let _ = controller.set_bounds(0, 0, menu_width, menu_height);
    }

    fn close_browser_menu(&self) {
        if !self.menu_open.replace(false) {
            return;
        }
        let hwnd = self.browser_menu.borrow().as_ref().map(|menu| menu.hwnd);
        if let Some(hwnd) = hwnd {
            unsafe { ShowWindow(hwnd, SW_HIDE); }
        }
    }

    fn create_browser_menu(&self) -> Option<BrowserMenu> {
        let parent = self.window.get()?;
        let environment = self.environment.borrow();
        let environment = environment.as_ref()?;
        let hwnd = create_child(parent, &self.class.borrow(), 0, 0, 1, 1);
        if hwnd.is_null() {
            return None;
        }
        // As with tab views, WebView2 must see a visible host at creation
        // time or it can navigate without ever painting its contents.
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
        }
        let result: windows_webview::Result<BrowserMenu> = (|| {
            let controller = unsafe { environment.create_controller_with_options_for_hwnd(
                hwnd,
                &ControllerOptions::new().profile_name("OpenKittenChrome")
                    .default_background_color(Color { r: 0x19, g: 0x19, b: 0x2b, a: 255 }),
            ) }?;
            let view = controller.webview()?;
            let settings = view.settings()?;
            settings.set_default_context_menus_enabled(false)?;
            settings.set_dev_tools_enabled(false)?;
            let document_pending = Rc::new(Cell::new(false));
            let navigation = restrict_chrome_navigation(&view, &document_pending)?;
            let app = self.clone();
            let message = view.on_web_message_received(move |args| {
                if args.source() != "about:blank" {
                    return;
                }
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&args.web_message_as_json()) else {
                    return;
                };
                if !app.menu_open.get() {
                    return;
                }
                match value.get("action").and_then(|action| action.as_str()) {
                    Some("ready") => {
                        let controller = app.browser_menu.borrow().as_ref()
                            .map(|menu| menu.controller.clone());
                        if let Some(controller) = controller {
                            let _ = controller.move_focus(windows_webview::MoveFocusReason::Programmatic);
                        }
                    }
                    Some("close") => app.close_browser_menu(),
                    Some("select") => {
                        app.close_browser_menu();
                        let index = value.get("index").and_then(|index| index.as_u64())
                            .and_then(|index| usize::try_from(index).ok());
                        if let Some(index) = index {
                            let entries = menu_entries(app.language.get(), &app.accounts.borrow().active_account().name);
                            if let Some(MenuEntry::Item(command, _)) = entries.get(index) {
                                app.enqueue(BrowserAction::Menu(*command));
                            }
                        }
                    }
                    _ => {}
                }
            })?;
            let app = self.clone();
            let lost_focus = controller.on_lost_focus(move || app.close_browser_menu())?;
            Ok(BrowserMenu { hwnd, controller: Rc::new(controller), view, document_pending,
                _events: vec![navigation, message, lost_focus] })
        })();
        match result {
            Ok(menu) => Some(menu),
            Err(error) => {
                eprintln!("[menu] could not initialize menu: {error:?}");
                unsafe { DestroyWindow(hwnd); }
                None
            }
        }
    }

    fn open_menu(&self) {
        if self.menu_open.get() {
            self.close_browser_menu();
            return;
        }
        if self.browser_menu.borrow().is_none() {
            let Some(menu) = self.create_browser_menu() else { return };
            *self.browser_menu.borrow_mut() = Some(menu);
        }
        let entries = menu_entries(self.language.get(), &self.accounts.borrow().active_account().name);
        let rows: Vec<_> = entries.iter().enumerate().map(|(index, entry)| {
            let action = matches!(entry, MenuEntry::Item(..)).then_some(index);
            (action, entry.label())
        }).collect();
        let renderer = self.browser_menu.borrow().as_ref()
            .map(|menu| (menu.hwnd, menu.view.clone(), menu.document_pending.clone()));
        if let Some((hwnd, view, document_pending)) = renderer {
            self.menu_open.set(true);
            self.layout_browser_menu();
            unsafe {
                ShowWindow(hwnd, SW_SHOW);
            }
            document_pending.set(true);
            if view.navigate_to_string(&chrome::menu_html(&rows)).is_err() {
                document_pending.set(false);
                self.close_browser_menu();
            }
        }
    }

    /// Handles one command posted by the chrome view.
    fn command(&self, value: &serde_json::Value) {
        let command = value.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        let text = value.get("text").and_then(|v| v.as_str()).unwrap_or("");
        let backwards = value.get("back").and_then(|v| v.as_bool()).unwrap_or(false);
        let index = value.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        match command {
            "navigate" => {
                let input = value.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let resolved = resolve_input(input, &self.engine.borrow());
                self.navigate(&resolved);
            }
            "back" => {
                if let Some(view) = self.content_view.borrow().as_ref() {
                    let _ = view.go_back();
                }
            }
            "forward" => {
                if let Some(view) = self.content_view.borrow().as_ref() {
                    let _ = view.go_forward();
                }
            }
            "reload" => self.reload(),
            "home" => self.go_home(),
            "newtab" => self.open_tab("kitten://home"),
            "closetab" => self.close_tab(index),
            "switchtab" => self.switch_tab(index),
            "pintab" => self.toggle_pin(index),
            "star" => self.toggle_bookmark(),
            "shield" => {
                self.toggle_shields();
                let url = self.url.borrow().clone();
                if url.starts_with("kitten://privacy") {
                    let html = privacy_page(self.language.get());
                    self.show("kitten://privacy", &html);
                }
            }
            "openbookmark" => {
                let url = value.get("url").and_then(|v| v.as_str()).unwrap_or("");
                self.navigate(url);
            }
            "openbookmarknew" => {
                let url = value.get("url").and_then(|v| v.as_str()).unwrap_or("");
                self.open_tab(url);
            }
            "find" => self.find(text, backwards),
            // Closing the find bar must not re-enable scripting on a Safe View page.
            "findclose" => {}
            "ready" => self.push(),
            "downloads" => self.show_downloads(),
            "menu" => self.open_menu(),
            "windowminimize" => {
                if let Some(hwnd) = self.window.get() {
                    window_control(hwnd, WindowAction::Minimize);
                }
            }
            "windowmaximize" => {
                if let Some(hwnd) = self.window.get() {
                    window_control(hwnd, WindowAction::ToggleMaximize);
                }
            }
            "windowdrag" => {
                if let Some(hwnd) = self.window.get() {
                    window_control(hwnd, WindowAction::Drag);
                }
            }
            "windowclose" => {
                if let Some(hwnd) = self.window.get() {
                    window_control(hwnd, WindowAction::Close);
                }
            }
            "zoomreset" => self.reset_zoom(),
            "reopen" => self.reopen_closed_tab(),
            "duplicatetab" => self.duplicate_tab(index),
            "closeothers" => self.close_other_tabs(index),
            "tabmenu" => self.open_tab_menu(index),
            "togglegroup" => {
                let group = value.get("group").and_then(|v| v.as_str()).unwrap_or("");
                if chrome::GROUP_COLORS.contains(&group) {
                    {
                        let mut collapsed = self.collapsed_groups.borrow_mut();
                        if !collapsed.remove(group) {
                            collapsed.insert(group.to_owned());
                        }
                    }
                    self.push();
                }
            }
            "movetab" => {
                let from = value.get("from").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                let to = value.get("to").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                self.move_tab(from, to);
            }
            "copyurl" => self.copy_address(),
            "bookmarkmenu" => {
                let url = value.get("url").and_then(|v| v.as_str()).unwrap_or("");
                self.open_bookmark_menu(url);
            }
            _ => {}
        }
    }
}

/// What one item of the browser menu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MenuCommand {
    Accounts,
    NewTab,
    ReopenClosedTab,
    DuplicateTab,
    PrivateWindow,
    History,
    Downloads,
    Bookmarks,
    LocalIndex,
    TabSearch,
    DownloadFolder,
    Privacy,
    BlockScripts,
    SitePermissions,
    CopyAddress,
    Settings,
    ZoomReset,
    ImportBookmarks,
    About,
    Quit,
}

impl MenuCommand {
    fn run(self, app: &App) {
        match self {
            Self::Accounts => app.show_accounts(),
            Self::NewTab => app.open_tab("kitten://home"),
            Self::ReopenClosedTab => app.reopen_closed_tab(),
            Self::DuplicateTab => app.duplicate_tab(app.active_index()),
            Self::PrivateWindow => App::spawn_private(),
            Self::History => app.show_history(),
            Self::Downloads => app.show_downloads(),
            Self::Bookmarks => app.show_bookmarks(),
            Self::LocalIndex => app.show_index(),
            Self::TabSearch => app.show_tabs(),
            Self::DownloadFolder => {
                open_path(&download_dir().to_string_lossy());
            }
            Self::Privacy => {
                let html = privacy_page(app.language.get());
                app.show("kitten://privacy", &html);
            }
            Self::BlockScripts => app.toggle_site_scripts(),
            Self::SitePermissions => app.show_permissions(),
            Self::CopyAddress => app.copy_address(),
            Self::Settings => app.show_settings(),
            Self::ZoomReset => app.reset_zoom(),
            Self::ImportBookmarks => app.import_bookmarks(),
            Self::About => app.open_tab("kitten://about"),
            Self::Quit => quit(),
        }
    }
}

/// One line of the browser menu: a separator, the disabled account header, or
/// an item that runs a [`MenuCommand`].
enum MenuEntry {
    Separator,
    Header(String),
    Item(MenuCommand, String),
}

impl MenuEntry {
    /// The displayed text, or an empty string for a separator.
    fn label(&self) -> &str {
        match self {
            Self::Separator => "",
            Self::Header(label) | Self::Item(_, label) => label,
        }
    }
}

/// The browser menu in display order.
fn menu_entries(language: UiLanguage, account: &str) -> Vec<MenuEntry> {
    let text = |french: &str, english: &str| ui_text(language, french, english);
    vec![
        MenuEntry::Header(format!("{} \u{00b7} {account}", text("Compte", "Account"))),
        MenuEntry::Item(
            MenuCommand::Accounts,
            text("Gérer les comptes…", "Manage accounts…"),
        ),
        MenuEntry::Separator,
        MenuEntry::Item(
            MenuCommand::NewTab,
            format!("{}\tCtrl+T", text("Nouvel onglet", "New tab")),
        ),
        MenuEntry::Item(
            MenuCommand::ReopenClosedTab,
            format!(
                "{}\tCtrl+Maj+T",
                text("Rouvrir l’onglet fermé", "Reopen closed tab")
            ),
        ),
        MenuEntry::Item(
            MenuCommand::DuplicateTab,
            text("Dupliquer l’onglet", "Duplicate tab"),
        ),
        MenuEntry::Item(
            MenuCommand::PrivateWindow,
            format!(
                "{}\tCtrl+Maj+N",
                text("Nouvelle fenêtre privée", "New private window")
            ),
        ),
        MenuEntry::Separator,
        MenuEntry::Item(
            MenuCommand::History,
            format!("{}\tCtrl+H", text("Historique", "History")),
        ),
        MenuEntry::Item(
            MenuCommand::Downloads,
            format!("{}\tCtrl+J", text("Téléchargements", "Downloads")),
        ),
        MenuEntry::Item(MenuCommand::Bookmarks, text("Favoris", "Bookmarks")),
        MenuEntry::Item(MenuCommand::LocalIndex, text("Index local", "Local index")),
        MenuEntry::Item(
            MenuCommand::TabSearch,
            format!(
                "{}\tCtrl+Maj+A",
                text("Rechercher un onglet…", "Search tabs…")
            ),
        ),
        MenuEntry::Item(
            MenuCommand::DownloadFolder,
            text("Dossier des téléchargements", "Downloads folder"),
        ),
        MenuEntry::Item(MenuCommand::Privacy, text("Bouclier", "Shields")),
        MenuEntry::Item(
            MenuCommand::BlockScripts,
            text(
                "Bloquer les scripts sur ce site",
                "Block scripts on this site",
            ),
        ),
        MenuEntry::Item(
            MenuCommand::SitePermissions,
            text("Permissions des sites…", "Site permissions…"),
        ),
        MenuEntry::Item(
            MenuCommand::CopyAddress,
            format!("{}\tCtrl+Maj+C", text("Copier l’adresse", "Copy address")),
        ),
        MenuEntry::Separator,
        MenuEntry::Item(MenuCommand::Settings, text("Paramètres", "Settings")),
        MenuEntry::Item(
            MenuCommand::ZoomReset,
            format!("{}\tCtrl+0", text("Zoom 100 %", "Zoom 100%")),
        ),
        MenuEntry::Item(
            MenuCommand::ImportBookmarks,
            text("Importer des favoris…", "Import bookmarks…"),
        ),
        MenuEntry::Separator,
        MenuEntry::Item(
            MenuCommand::About,
            text("\u{00c0} propos d'Open Kitten", "About Open Kitten"),
        ),
        MenuEntry::Item(MenuCommand::Quit, text("Quitter", "Quit")),
    ]
}

/// Installs every per-tab event handler on one tab's renderer.
fn install_tab_handlers(
    app: &App,
    tab_id: usize,
    view: &WebView,
    controller: &Controller,
) -> Vec<EventRegistration> {
    let mut registrations = Vec::new();

    // Navigation policy: shields, HTTPS downgrades and internal pages.
    {
        let app = app.clone();
        let renderer = view.clone();
        if let Ok(registration) =
            view.on_navigation_starting(move |args: NavigationStartingArgs| {
                let target = args.uri();
                if target.is_empty()
                    || target.eq_ignore_ascii_case("about:blank")
                    || target.starts_with("data:text/html")
                {
                    return;
                }
                if !args.is_redirected() {
                    if let Some(upgraded) = app.upgrade_for_load(&target) {
                        // HTTPS-Only: cancel the plain HTTP load and re-issue it
                        // over HTTPS once this callback has returned.
                        let _ = args.set_cancel(true);
                        app.enqueue(BrowserAction::Navigate(tab_id, upgraded));
                        return;
                    }
                }
                let current = app.tab(tab_id).map(|tab| tab.url).unwrap_or_default();
                let shields_on = app.shields_for_url(&target);
                match evaluate_navigation_with(
                    bundled_shields(),
                    &target,
                    &current,
                    args.is_redirected(),
                    shields_on,
                ) {
                    NavigationDecision::Allow => {
                        app.set_local_token(tab_id, None);
                        app.set_tab_url(tab_id, &target);
                        app.index_visit(&target, "");
                        app.history.borrow_mut().record(
                            &target,
                            &app.title.borrow(),
                            &now_timestamp(),
                        );
                        if app.safe_view.get() {
                            let _ = args.set_cancel(true);
                            app.start_safe_view(tab_id, &target);
                        } else {
                            // Leaving a Safe View page: turn scripting back on for
                            // the web page, unless this site blocks scripts.
                            set_view_scripts(&renderer, !app.scripts_blocked_for(&target));
                        }
                        if tab_id == app.active_tab_id() {
                            app.push();
                        }
                    }
                    NavigationDecision::Block => {
                        app.set_local_token(tab_id, None);
                        let _ = args.set_cancel(true);
                        let html = error_page(
                            app.language.get(),
                            "Adresse bloquée par le bouclier Open Kitten.",
                            &target,
                        );
                        app.set_tab_url(tab_id, &target);
                        if let Some(target_view) = app.view_for(tab_id) {
                            let _ = target_view.navigate_to_string(&html);
                        }
                        if tab_id == app.active_tab_id() {
                            app.push();
                        }
                    }
                    NavigationDecision::Internal(_) => {
                        // Web content cannot dispatch native commands through
                        // navigation. Trusted pages use the authenticated bridge.
                        let _ = args.set_cancel(true);
                    }
                }
            })
        {
            registrations.push(registration);
        }
    }

    // Shields: refuse tracker and ad sub-resources with the bundled filter
    // list, using the page host and resource type, and count them per tab.
    {
        let app = app.clone();
        if let Ok(registration) =
            view.on_web_resource_requested("*", move |request: WebResourceRequest| {
                let uri = request.uri();
                let page_url = app.tab(tab_id).map(|tab| tab.url).unwrap_or_default();
                // The policy ignores non-web schemes and allows everything when
                // shields are off for this page.
                let shields_on = app.shields_for_url(&page_url);
                if evaluate_resource_with(bundled_shields(), &uri, &page_url, shields_on) {
                    return None;
                }
                app.count_blocked(tab_id);
                Some(WebResourceResponse::new(Vec::<u8>::new()).status(204, "No Content"))
            })
        {
            registrations.push(registration);
        }
    }

    // Downloads land in the user's Downloads folder.
    {
        let app = app.clone();
        if let Ok(registration) = view.on_download_starting(move |args: DownloadStartingArgs| {
            let Ok(operation) = args.download_operation() else {
                return;
            };
            let directory = download_dir();
            let name = downloads::safe_file_name(&operation.uri());
            let path = downloads::unique_path(&directory, &name);
            let _ = args.set_result_file_path(&path.to_string_lossy());
            let _ = args.set_handled(true);
            app.downloads.borrow_mut().push(DownloadItem {
                url: operation.uri(),
                path: path.to_string_lossy().to_string(),
                operation,
            });
            if app.url.borrow().starts_with("kitten://downloads") {
                app.show_downloads();
            }
            app.push();
        }) {
            registrations.push(registration);
        }
    }

    // Site permissions always ask.
    {
        let app = app.clone();
        if let Ok(registration) =
            view.on_permission_requested(move |args: PermissionRequestedArgs| {
                let _ = args.set_state(PermissionState::Deny);
                if args.is_user_initiated() && permission_key(args.kind()).is_some() {
                    if let Ok(deferral) = args.defer() {
                        app.enqueue(BrowserAction::Permission(tab_id, args, deferral));
                    }
                }
            })
        {
            registrations.push(registration);
        }
    }

    // `target="_blank"` and window.open become new tabs.
    {
        let app = app.clone();
        if let Ok(registration) =
            view.on_new_window_requested(move |args: NewWindowRequestedArgs| {
                let target = args.uri();
                let _ = args.set_handled(true);
                if args.is_user_initiated() && kitten_engine::is_safe_web_url(&target) {
                    app.enqueue(BrowserAction::OpenTab(target));
                }
            })
        {
            registrations.push(registration);
        }
    }

    // Page titles feed the tab strip.
    {
        let app = app.clone();
        if let Ok(registration) = view.on_document_title_changed(move |title: String| {
            if !title.is_empty() {
                app.set_tab_title(tab_id, &title);
            }
        }) {
            registrations.push(registration);
        }
    }

    // A crashed renderer reloads instead of showing a blank tab.
    {
        let app = app.clone();
        if let Ok(registration) = view.on_process_failed(move |args| {
            if args.kind() == ProcessFailedKind::RenderProcessExited {
                if let Some(target) = app.view_for(tab_id) {
                    let _ = target.reload();
                }
            }
        }) {
            registrations.push(registration);
        }
    }

    // Internal pages ask for a local search through a message, so the default
    // engine works even if a custom scheme cannot be navigated to directly.
    {
        let app = app.clone();
        if let Ok(registration) =
            view.on_web_message_received(move |args: WebMessageReceivedArgs| {
                let source = args.source();
                if source != "about:blank" {
                    return;
                }
                if let Ok(message) = serde_json::from_str(&args.web_message_as_json()) {
                    if app.authorizes_local_message(tab_id, &source, &message) {
                        app.enqueue(BrowserAction::Local { tab_id, source, message });
                    }
                }
            })
        {
            registrations.push(registration);
        }
    }

    // Keyboard: only Ctrl combinations and function keys, never bare letters.
    {
        let app = app.clone();
        if let Ok(registration) =
            controller.on_accelerator_key_pressed(move |args: AcceleratorKeyPressedArgs| {
                let kind = args.key_event_kind();
                if kind != KeyEventKind::KeyDown && kind != KeyEventKind::SystemKeyDown {
                    return;
                }
                let key = args.virtual_key();
                let ctrl = ctrl_down();
                let handled = match (ctrl, key) {
                    (false, 0x74) => {
                        app.reload();
                        true
                    }
                    (false, 0x7B) => {
                        if let Some(target) = app.view_for(tab_id) {
                            let _ = target.open_dev_tools_window();
                        }
                        true
                    }
                    (false, 0x7A) => {
                        use windows_sys::Win32::UI::WindowsAndMessaging::{
                            IsZoomed, SW_MAXIMIZE, SW_RESTORE,
                        };
                        if let Some(hwnd) = app.window.get() {
                            unsafe {
                                let maximized = IsZoomed(hwnd) != 0;
                                let _ = ShowWindow(
                                    hwnd,
                                    if maximized { SW_RESTORE } else { SW_MAXIMIZE },
                                );
                            }
                        }
                        true
                    }
                    (true, 0x4C) => {
                        app.focus_address();
                        true
                    }
                    (true, 0x46) => {
                        app.open_find_bar();
                        true
                    }
                    (true, 0x54) => {
                        if shift_down() {
                            app.enqueue(BrowserAction::ReopenTab);
                        } else {
                            app.enqueue(BrowserAction::OpenTab("kitten://home".to_owned()));
                        }
                        true
                    }
                    (true, 0x57) => {
                        app.enqueue(BrowserAction::CloseTab);
                        true
                    }
                    (true, 0x09) => {
                        app.enqueue(BrowserAction::CycleTab(shift_down()));
                        true
                    }
                    (true, 0x31..=0x39) => {
                        app.enqueue(BrowserAction::SelectTab((key - 0x30) as usize));
                        true
                    }
                    (true, 0x42) => {
                        app.bookmarks_bar.set(!app.bookmarks_bar.get());
                        app.layout();
                        app.persist();
                        true
                    }
                    (true, 0x4F) => {
                        app.show_bookmarks();
                        true
                    }
                    (true, 0xBC) => {
                        app.show_settings();
                        true
                    }
                    (false, 0x72) => {
                        app.open_find_bar();
                        true
                    }
                    (true, 0x49) => {
                        if shift_down() {
                            if let Some(target) = app.view_for(tab_id) {
                                let _ = target.open_dev_tools_window();
                            }
                            true
                        } else {
                            false
                        }
                    }
                    (true, 0x43) => {
                        if shift_down() {
                            app.copy_address();
                            true
                        } else {
                            false
                        }
                    }
                    (true, 0x41) => {
                        if shift_down() {
                            app.show_tabs();
                            true
                        } else {
                            false
                        }
                    }
                    (true, 0x2E) if shift_down() => {
                        app.enqueue(BrowserAction::ClearHistory);
                        true
                    }
                    (true, 0x4E) => {
                        App::spawn_private();
                        true
                    }
                    (true, 0x44) => {
                        app.toggle_bookmark();
                        true
                    }
                    (true, 0x48) => {
                        app.show_history();
                        true
                    }
                    (true, 0x4A) => {
                        app.show_downloads();
                        true
                    }
                    (true, 0x45) => {
                        app.toggle_safe_view();
                        true
                    }
                    (true, 0x50) => {
                        if let Some(target) = app.view_for(tab_id) {
                            let _ = target.execute_script("window.print()", |_| {});
                        }
                        true
                    }
                    (true, 0x52) => {
                        app.reload();
                        true
                    }
                    (true, 0xBB) | (true, 0x6B) => {
                        app.zoom(0.1);
                        true
                    }
                    (true, 0xBD) | (true, 0x6D) => {
                        app.zoom(-0.1);
                        true
                    }
                    (true, 0x30) => {
                        app.reset_zoom();
                        true
                    }
                    _ => false,
                };
                if handled {
                    let _ = args.set_handled(true);
                }
            })
        {
            registrations.push(registration);
        }
    }

    // Index the page text for the local engine, and end smoke runs.
    {
        let app = app.clone();
        if let Ok(registration) = view.on_navigation_completed(move |args| {
            if let Some(result) = &app.smoke {
                complete_smoke_navigation(result, SMOKE_CONTENT, "content", args.is_success());
                return;
            }
            let Some(renderer) = app.view_for(tab_id) else {
                return;
            };
            let url = app.tab(tab_id).map(|tab| tab.url).unwrap_or_default();
            if !app.safe_view.get() && app.shields_for_url(&url) {
                apply_cosmetic_filters(&renderer, &url);
            }
            // An HTTPS-Only upgrade that failed offers the HTTP fallback; a
            // plain HTTPS failure keeps the normal error page.
            let upgraded = site_host(&url)
                .is_some_and(|host| app.https_upgrades.borrow_mut().remove(&host));
            if upgraded
                && !args.is_success()
                && url.starts_with("https://")
                && app.https_only.get()
                && !app.safe_view.get()
            {
                app.enqueue(BrowserAction::HttpsWarning(tab_id, url.clone()));
            }
            if app.private || !url.starts_with("http") {
                return;
            }
            let app = app.clone();
            let _ = renderer.execute_script(EXTRACT_PAGE_SCRIPT, move |result| {
                if let Some((title, text)) = parse_extraction(result) {
                    app.index_page(&url, &title, &text);
                }
            });
        }) {
            registrations.push(registration);
        }
    }

    registrations
}

fn restore_tabs(store: &Store, prefs: &kitten_shell::Preferences, private: bool) -> Vec<Tab> {
    let mut next_id = 0usize;
    let mut make = |url: String, pinned: bool, group: String| {
        next_id += 1;
        let mut tab = Tab::new(next_id, url);
        tab.pinned = pinned;
        tab.group = group;
        tab
    };
    if private || !prefs.restore_session {
        return vec![make("kitten://home".to_owned(), false, String::new())];
    }
    let restored: Vec<Tab> = store
        .load_session()
        .restored_tabs()
        .into_iter()
        .filter(|tab| !tab.url.trim().is_empty())
        .map(|tab| make(tab.url, tab.pinned, tab.group))
        .collect();
    if restored.is_empty() {
        vec![make("kitten://home".to_owned(), false, String::new())]
    } else {
        restored
    }
}

const SMOKE_CHROME: u8 = 0b01;
const SMOKE_CONTENT: u8 = 0b10;
const SMOKE_COMPLETE: u8 = SMOKE_CHROME | SMOKE_CONTENT;

fn complete_smoke_navigation(result: &Cell<u8>, completed: u8, name: &str, success: bool) {
    if !success {
        eprintln!("[smoke] {name} navigation failed");
        result.set(0);
        quit();
        return;
    }
    result.set(result.get() | completed);
    if result.get() == SMOKE_COMPLETE {
        quit();
    }
}

/// A WebView2 host for the chrome view: the environment, its controller, the
/// view and the profile folder the runtime actually accepted.
struct ChromeRenderer {
    environment: Environment,
    controller: Controller,
    view: WebView,
    profile_dir: PathBuf,
}

/// Creates the chrome renderer, trying every profile root until WebView2
/// accepts one.
///
/// A folder that looks writable can still be refused by the runtime (security
/// policy, restricted token, corrupt profile), and the failure only shows up
/// when the controller is created, so the controller itself is the test.
fn start_chrome_renderer(hwnd: Hwnd, profile_dir_name: &str) -> Option<ChromeRenderer> {
    for root in data_dir_candidates() {
        let Ok(profile_dir) = kitten_shell::accounts::checked_profile_dir(&root, profile_dir_name) else {
            continue;
        };
        if let Err(error) = std::fs::create_dir_all(&profile_dir) {
            eprintln!(
                "[profile] {} could not be created: {error}",
                profile_dir.display()
            );
            continue;
        }
        let language = Store::open(&profile_dir).load_prefs().language;
        let environment = match Environment::with_options(
            &EnvironmentOptions::new()
                .user_data_folder(profile_dir.to_string_lossy().as_ref())
                .language(&language),
        ) {
            Ok(environment) => environment,
            Err(error) => {
                eprintln!(
                    "[profile] WebView2 rejected {}: {error:?}",
                    profile_dir.display()
                );
                continue;
            }
        };
        let controller = unsafe {
            environment.create_controller_with_options_for_hwnd(
                hwnd,
                &ControllerOptions::new()
                    .profile_name("OpenKittenChrome")
                    .default_background_color(Color {
                        r: 0x1b,
                        g: 0x1d,
                        b: 0x24,
                        a: 255,
                    }),
            )
        };
        let controller = match controller {
            Ok(controller) => controller,
            Err(error) => {
                eprintln!(
                    "[profile] WebView2 could not use {}: {error:?}",
                    profile_dir.display()
                );
                continue;
            }
        };
        match controller.webview() {
            Ok(view) => {
                stage(&format!(
                    "chrome renderer ready on {}",
                    profile_dir.display()
                ));
                return Some(ChromeRenderer {
                    environment,
                    controller,
                    view,
                    profile_dir,
                });
            }
            Err(error) => {
                eprintln!(
                    "[profile] no chrome view on {}: {error:?}",
                    profile_dir.display()
                );
            }
        }
    }
    None
}

fn restrict_chrome_navigation(view: &WebView, pending: &Rc<Cell<bool>>) -> windows_webview::Result<EventRegistration> {
    let pending = pending.clone();
    view.on_navigation_starting(move |args| {
        let target = args.uri();
        if target.is_empty() || target == "about:blank" {
            return;
        }
        // NavigateToString emits a synthetic data URL when navigation starts,
        // while messages from the finished document report about:blank.
        if !target.starts_with("data:text/html") || !pending.replace(false) {
            let _ = args.set_cancel(true);
        }
    })
}

fn render_engine_home(width: u32) -> kitten_engine::Canvas {
    let html = home_page(UiLanguage::English, false, "kitten", Index::bundled().len(), &[]);
    // The preview has no CSS variables, gradients or interactive widgets.
    let html = html.replacen(
        "</style>",
        "body { background:#0b0c1a; color:#fbfaff } h1 { color:#c6b0ff }
         .sub, .tile span, .langs a { color:#c1c3d6 }
         .tile { color:#fbfaff } button { background:#c6b0ff } input { display:none }
         </style>",
        1,
    );
    kitten_engine::render_document(&html, width)
}

fn preview_engine() -> windows_webview::Result<()> {
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, EndPaint, StretchDIBits, BITMAPINFO, BI_RGB, DIB_RGB_COLORS, PAINTSTRUCT,
        SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::WM_PAINT;

    let canvas = render_engine_home(900);
    let (width, height) = (canvas.width() as i32, canvas.height() as i32);
    let pixels = kitten_shell::presenter::to_dib_bottom_up(&canvas);
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
    info.bmiHeader.biWidth = width;
    info.bmiHeader.biHeight = height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;

    let _window = Window::new("Open Kitten - Engine Preview")
        .size(960, 720)
        .on_message(move |hwnd, message, _, _| {
            if message != WM_PAINT {
                return None;
            }
            let (client_width, client_height) = client_size(hwnd);
            let scale = (client_width as f64 / width as f64)
                .min(client_height as f64 / height as f64);
            unsafe {
                let mut paint: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut paint);
                StretchDIBits(
                    dc, 0, 0, (width as f64 * scale) as i32, (height as f64 * scale) as i32,
                    0, 0, width, height, pixels.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY,
                );
                EndPaint(hwnd, &paint);
            }
            Some(0)
        })
        .create()?;
    run();
    Ok(())
}

fn main() -> windows_webview::Result<()> {
    let arguments: Vec<String> = std::env::args().collect();
    if let Some(output) = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--engine-render="))
    {
        let canvas = render_engine_home(1200);
        if let Err(error) = std::fs::write(output, canvas.to_png()) {
            eprintln!("could not write engine render {}: {error}", output);
            std::process::exit(1);
        }
        println!(
            "kitten-engine rendered {}x{} to {}",
            canvas.width(),
            canvas.height(),
            output
        );
        return Ok(());
    }
    if arguments.iter().any(|argument| argument == "--self-test") {
        std::process::exit(selfcheck::run());
    }
    if arguments
        .iter()
        .any(|argument| argument == "--version" || argument == "-V")
    {
        println!("Open Kitten {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if arguments
        .iter()
        .any(|argument| argument == "--help" || argument == "-h")
    {
        println!(
            "Open Kitten {}\n\
             \n\
             Usage: open-kitten [options]\n\
             \n\
             Options:\n\
             \t--private             open a private window\n\
             \t--search=<query>      open a local Kitten Search result page\n\
             \t--engine              show a static native Kitten Engine preview\n\
             \t--native-frame        use the Windows title bar and Snap Layouts\n\
             \t--engine-render=<png> render the local home page with kitten-engine and exit\n\
             \t--self-test           run the headless checks and exit\n\
             \t--ui-smoke-test       open the browser and exit after the first page\n\
             \t--private-smoke-test  same, in private mode\n\
             \t-V, --version         print the version\n\
             \t-h, --help            print this help\n",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    if arguments.iter().any(|argument| argument == "--engine") {
        return preview_engine();
    }
    // Accounts decide which profile folder is used; the first account keeps the
    // historical `Default` folder, so existing data stays where it was.
    let ui_smoke = arguments.iter().any(|argument| argument == "--ui-smoke-test");
    let private_smoke = arguments.iter().any(|argument| argument == "--private-smoke-test");
    let private = private_smoke || arguments.iter().any(|argument| argument == "--private");
    let root = data_dir();
    let accounts = if private { Accounts::load_read_only(&root) } else { Accounts::load(&root) };
    let account = accounts.active_account().clone();
    let preferred_profile = root.join(&account.dir);
    stage(&format!(
        "account {} — preferred profile {}",
        account.name,
        preferred_profile.display()
    ));

    // Without per-monitor DPI awareness the shell measures the window in scaled
    // units while WebView2 renders at the real scale, which crops the chrome.
    let dpi = unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        )
    };
    stage(&format!("per-monitor DPI awareness = {dpi}"));
    let smoke = (ui_smoke || private_smoke).then(|| Rc::new(Cell::new(0)));
    if smoke.is_some() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(30));
            eprintln!("[smoke] the browser did not complete startup within 30 seconds");
            std::process::exit(1);
        });
    }

    // WebView2 must be created on a single-threaded apartment (STA). The window
    // crate does not initialize COM for us, so do it before any WebView2 call.
    let com = unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        )
    };
    if std::env::var_os("OPEN_KITTEN_DEBUG").is_some() {
        eprintln!("[stage] CoInitializeEx(STA) = 0x{com:08X}");
    }

    let chrome_height = chrome::height(
        kitten_shell::accounts::checked_profile_dir(&root, &account.dir)
            .map(|path| Store::open(&path).load_prefs())
            .unwrap_or_default()
            .show_bookmarks_bar,
    );
    let app_slot: Rc<RefCell<Option<App>>> = Rc::new(RefCell::new(None));
    let (screen_width, screen_height) = work_area();
    let (window_width, window_height) = fitted_window_size(screen_width, screen_height);
    stage(&format!(
        "work area {screen_width}x{screen_height} — window {window_width}x{window_height}"
    ));
    let custom_frame = std::env::var_os("OPEN_KITTEN_NATIVE_FRAME").is_none()
        && !arguments.iter().any(|argument| argument == "--native-frame");
    let window = Window::new("Open Kitten")
        .size(window_width, window_height)
        .on_message(move |hwnd, message, wparam, lparam| {
            if custom_frame {
                custom_frame_message(hwnd, message, wparam, lparam)
            } else {
                None
            }
        })
        .on_resize({
            let app_slot = app_slot.clone();
            move |width, height| {
                if let Some(app) = app_slot.borrow().as_ref() {
                    app.size.set((width, height));
                    app.layout();
                    app.push();
                }
            }
        })
        .create()?;
    let window_hwnd = window.hwnd();
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            LoadIconW, SendMessageW, ICON_BIG, WM_SETICON,
        };
        let instance = GetModuleHandleW(std::ptr::null());
        // Resource ID 1 matches assets/icon.rc.
        let icon = LoadIconW(instance, 1_usize as *const u16);
        if !icon.is_null() {
            SendMessageW(window_hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
        }
    }
    // The browser paints its own title bar.
    if custom_frame {
        remove_system_title_bar(window_hwnd);
    }
    stage("window created");
    let (width, height) = client_size(window_hwnd);
    stage(&format!("client area {width}x{height}"));
    let class = register_child_class(window_hwnd);
    let chrome_hwnd = create_child(window_hwnd, &class, 0, 0, width, chrome_height);
    unsafe {
        let _ = ShowWindow(chrome_hwnd, SW_SHOW);
    }
    stage("chrome child created");

    let Some(renderer) = start_chrome_renderer(chrome_hwnd, &account.dir) else {
        let message = "Open Kitten could not start WebView2. Check that the Microsoft Edge WebView2 Evergreen Runtime is installed and the Open Kitten data folder is writable.";
        eprintln!("[startup] {message}");
        if smoke.is_none() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
            let message: Vec<u16> = message.encode_utf16().chain([0]).collect();
            let title: Vec<u16> = "Open Kitten".encode_utf16().chain([0]).collect();
            unsafe {
                MessageBoxW(window_hwnd, message.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
            }
        }
        std::process::exit(1);
    };
    let ChromeRenderer {
        environment,
        controller: chrome_controller,
        view: chrome_view,
        profile_dir,
    } = renderer;
    stage(&format!("profile {} ready", profile_dir.display()));
    let _ = chrome_controller.set_bounds(0, 0, width, chrome_height);

    // Preferences and the session follow the folder the runtime accepted.
    let store = Store::open(&profile_dir);
    let prefs = store.load_prefs();
    let tabs = restore_tabs(&store, &prefs, private);
    let active = store.load_session().active_index(tabs.len());
    let last_id = tabs.iter().map(|tab| tab.id).max().unwrap_or(1);
    let first_url = tabs[active].url.clone();
    let chrome_document_pending = Rc::new(Cell::new(true));
    let mut registrations = vec![restrict_chrome_navigation(&chrome_view, &chrome_document_pending)?];
    if let Some(result) = smoke.clone() {
        registrations.push(chrome_view.on_navigation_completed(move |args| {
            complete_smoke_navigation(&result, SMOKE_CHROME, "toolbar", args.is_success());
        })?);
    }
    chrome_view.navigate_to_string(&chrome::html_for(
        private,
        search_engine_name(&normalized_search_engine(&prefs.search_engine)),
        language_from_code(&prefs.language),
        prefs.vertical_tabs,
    ))?;
    unsafe {
        let _ = ShowWindow(chrome_hwnd, SW_SHOW);
    }

    let app = App {
        store: store.clone(),
        private,
        smoke: smoke.clone(),
        tabs: Rc::new(RefCell::new(tabs)),
        views: Rc::new(RefCell::new(Vec::new())),
        next_id: Rc::new(Cell::new(last_id)),
        active: Rc::new(Cell::new(active)),
        environment: Rc::new(RefCell::new(Some(environment))),
        chrome_view: Rc::new(RefCell::new(Some(chrome_view.clone()))),
        chrome_document_pending,
        content_view: Rc::new(RefCell::new(None)),
        chrome_controller: Rc::new(RefCell::new(Some(chrome_controller))),
        window: Rc::new(Cell::new(Some(window_hwnd))),
        chrome_hwnd: Rc::new(Cell::new(Some(chrome_hwnd))),
        browser_menu: Rc::new(RefCell::new(None)),
        menu_open: Rc::new(Cell::new(false)),
        pending_actions: Rc::new(RefCell::new(VecDeque::new())),
        class: Rc::new(RefCell::new(class)),
        size: Rc::new(Cell::new((width, height))),
        url: Rc::new(RefCell::new(first_url)),
        title: Rc::new(RefCell::new("Open Kitten".to_owned())),
        protection: Rc::new(Cell::new(prefs.strict_tracking)),
        https_only: Rc::new(Cell::new(prefs.https_only)),
        http_exempt: Rc::new(RefCell::new(BTreeSet::new())),
        https_upgrades: Rc::new(RefCell::new(BTreeSet::new())),
        vertical_tabs: Rc::new(Cell::new(prefs.vertical_tabs)),
        collapsed_groups: Rc::new(RefCell::new(BTreeSet::new())),
        site_shields: Rc::new(RefCell::new(if private {
            ShieldSettings::default()
        } else {
            store.load_shields()
        })),
        safe_view: Rc::new(Cell::new(prefs.prefer_safe_view)),
        restore_session: Rc::new(Cell::new(prefs.restore_session)),
        bookmarks_bar: Rc::new(Cell::new(prefs.show_bookmarks_bar)),
        autosave: Rc::new(Cell::new(prefs.password_autosave)),
        language: Rc::new(Cell::new(language_from_code(&prefs.language))),
        engine: Rc::new(RefCell::new(normalized_search_engine(&prefs.search_engine))),
        history: Rc::new(RefCell::new(if private { History::default() } else { store.load_history() })),
        bookmarks: Rc::new(RefCell::new(store.load_bookmarks())),
        downloads: Rc::new(RefCell::new(Vec::new())),
        saved_downloads: Rc::new(RefCell::new(if private { Vec::new() } else { store.load_saved_downloads() })),
        closed: Rc::new(RefCell::new(Vec::new())),
        permissions: Rc::new(RefCell::new(if private { Permissions::default() } else { Permissions::load(&profile_dir) })),
        last_index_save: Rc::new(Cell::new(None)),
        index: Rc::new(RefCell::new(
            if private { Index::bundled() } else { store.load_search_index().merged_with_bundled() },
        )),
        accounts: Rc::new(RefCell::new(accounts)),
        root: Rc::new(
            profile_dir
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| root.clone()),
        ),
        zoom: Rc::new(Cell::new(normalized_zoom(prefs.default_zoom))),
    };

    // Chrome ⇄ Rust bridge.
    {
        let app = app.clone();
        registrations.push(chrome_view.on_web_message_received(
            move |args: WebMessageReceivedArgs| {
                if args.source() != "about:blank" {
                    return;
                }
                let message = args.web_message_as_json();
                stage(&format!("web message: {message}"));
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&message) {
                    app.enqueue(BrowserAction::Chrome(value));
                }
            },
        )?);
    }

    *app_slot.borrow_mut() = Some(app.clone());

    app.activate();
    stage("first tab activated");

    app.layout();
    app.push();

    // `--search=query` opens a local result page, which also makes the engine
    // verifiable from a script.
    if let Some(query) = arguments
        .iter()
        .find_map(|argument| argument.strip_prefix("--search="))
    {
        let address = search_url("kitten", query);
        app.navigate(&address);
    }

    // WebView2 serializes its callbacks. Creating a view (or running a
    // modal window loop) from one would wait for that callback to return.
    windows_window::run_with(|| {
        let next = app.pending_actions.borrow_mut().pop_front();
        if let Some(action) = next {
            match action {
                BrowserAction::Chrome(value) => app.command(&value),
                BrowserAction::Menu(command) => command.run(&app),
                BrowserAction::Local { tab_id, source, message } => {
                    app.local_message(tab_id, &source, &message);
                }
                BrowserAction::OpenTab(target) => app.open_tab(&target),
                BrowserAction::Navigate(tab_id, target) => {
                    if tab_id == app.active_tab_id() {
                        app.navigate(&target);
                    } else if app.tab(tab_id).is_some() {
                        // A background tab upgraded by HTTPS-Only: keep the
                        // secure address; a sleeping tab loads it on wake.
                        app.set_tab_url(tab_id, &target);
                        app.load_web(tab_id, &target);
                    }
                }
                BrowserAction::HttpsWarning(tab_id, url) => {
                    if tab_id == app.active_tab_id() {
                        let html = https_warning_page(app.language.get(), &url);
                        app.show("kitten://https-warning", &html);
                    }
                }
                BrowserAction::ReopenTab => app.reopen_closed_tab(),
                BrowserAction::CloseTab => app.close_tab(app.active_index()),
                BrowserAction::CycleTab(true) => app.previous_tab(),
                BrowserAction::CycleTab(false) => app.next_tab(),
                BrowserAction::SelectTab(position) => app.select_tab(position),
                BrowserAction::ClearHistory => app.clear_history(),
                BrowserAction::Permission(tab_id, args, deferral) => {
                    app.handle_permission(tab_id, &args);
                    let _ = deferral.complete();
                }
            }
            app.push();
        }
        Ok(!app.pending_actions.borrow().is_empty())
    })?;
    drop(registrations);
    app.menu_open.set(false);
    app.browser_menu.borrow_mut().take();
    if let Some(result) = smoke {
        if result.get() != SMOKE_COMPLETE {
            eprintln!("[smoke] browser closed before both views finished loading");
            std::process::exit(1);
        }
        println!("[smoke] toolbar and first tab loaded ({})", if private { "private" } else { "standard" });
    }
    app.persist();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraction_parses_the_json_encoded_webview_result() {
        let payload = r#"{"title":"Exemple","text":"Bonjour le monde"}"#;
        let raw = serde_json::to_string(payload).unwrap();
        let parsed = parse_extraction::<()>(Ok(raw)).expect("a page payload");
        assert_eq!(parsed.0, "Exemple");
        assert_eq!(parsed.1, "Bonjour le monde");
        assert!(parse_extraction::<()>(Ok("\"null\"".to_owned())).is_none());
        assert!(parse_extraction::<()>(Err(())).is_none());
    }

    #[test]
    fn the_menu_is_localized_and_lists_every_action_once() {
        let french = menu_entries(UiLanguage::French, "Principal");
        assert!(french.iter().any(
            |entry| matches!(entry, MenuEntry::Header(label) if label.contains("Compte \u{00b7} Principal"))
        ));
        assert!(french.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item(MenuCommand::Accounts, label) if label.contains("Gérer les comptes")
        )));
        assert!(french.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item(MenuCommand::NewTab, label) if label.starts_with("Nouvel onglet\tCtrl+T")
        )));
        assert!(french
            .iter()
            .any(|entry| matches!(entry, MenuEntry::Separator)));

        let english = menu_entries(UiLanguage::English, "Work");
        assert!(english.iter().any(|entry| matches!(
            entry,
            MenuEntry::Item(MenuCommand::Accounts, label) if label.contains("Manage accounts")
        )));
        assert!(english.iter().any(
            |entry| matches!(entry, MenuEntry::Header(label) if label.contains("Account \u{00b7} Work"))
        ));

        // A popup maps its id back to an entry, so no action may be listed twice.
        let mut actions: Vec<MenuCommand> = french
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(command, _) => Some(*command),
                _ => None,
            })
            .collect();
        let total = actions.len();
        actions.sort();
        actions.dedup();
        assert_eq!(total, actions.len(), "each action is listed once");
    }

    #[test]
    fn a_creatable_folder_is_detected_as_writable() {
        let dir = std::env::current_dir()
            .expect("a current directory")
            .join(format!("open-kitten-writable-{}", std::process::id()));
        assert!(is_writable_dir(&dir));
        assert!(dir.is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn candidate_roots_end_with_a_relative_last_resort() {
        let candidates = data_dir_candidates();
        assert!(candidates.len() >= 3, "{candidates:?}");
        assert!(candidates.last().is_some_and(|path| path.is_relative()));
    }

    #[test]
    fn the_resolved_profile_is_writable() {
        let dir = data_dir();
        assert!(is_writable_dir(&dir), "{} is not writable", dir.display());
    }
}
