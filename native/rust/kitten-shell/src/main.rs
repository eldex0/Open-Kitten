//! Open Kitten — pure-Rust Win32 + WebView2 browser shell.
//!
//! Every tab owns its own WebView2 controller, child window and JavaScript
//! context, so switching tabs keeps scroll position and back/forward history.
//! An HTML "chrome" view draws the tab strip, toolbar, shields, bookmarks bar
//! and find bar, and talks to Rust through JSON messages. Persistence is local
//! JSON in the profile directory — there is no telemetry.

mod safeview_async;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use kitten_shell::{
    accounts_page, bookmarks_page, chrome, downloads, error_page, evaluate_navigation,
    evaluate_resource, extract_urls, history_page, home_page, human_size, import_bookmarks,
    language_code, language_from_code, local_search::Index, normalized_search_engine,
    normalized_zoom, privacy_page, resolve_input, search_engine_name, search_page, search_url,
    selfcheck, settings_page, ui_text, Accounts, DownloadRow, History, NavigationDecision, Session,
    SessionTab, Store, UiLanguage,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, MoveWindow, ShowWindow, SW_HIDE, SW_SHOW,
};
use windows_webview::{
    AcceleratorKeyPressedArgs, Color, Controller, ControllerOptions, DownloadOperation,
    DownloadStartingArgs, Environment, EnvironmentOptions, EventRegistration, KeyEventKind,
    NavigationStartingArgs, NewWindowRequestedArgs, PermissionKind, PermissionRequestedArgs,
    PermissionState, ProcessFailedKind, WebMessageReceivedArgs, WebResourceRequest,
    WebResourceResponse, WebView,
};
use windows_window::{quit, run, Window};

type Hwnd = *mut core::ffi::c_void;

/// A tab's browsing state. Its renderer lives in [`TabView`], keyed by `id`.
#[derive(Clone, Debug)]
struct Tab {
    id: usize,
    url: String,
    title: String,
    pinned: bool,
    blocked: u32,
}

/// One per-tab renderer: child window, controller, view and event registrations.
struct TabView {
    tab_id: usize,
    hwnd: Hwnd,
    controller: Controller,
    view: WebView,
    loaded: bool,
    _registrations: Vec<EventRegistration>,
}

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
    smoke: bool,
    tabs: Rc<RefCell<Vec<Tab>>>,
    views: Rc<RefCell<Vec<TabView>>>,
    next_id: Rc<Cell<usize>>,
    active: Rc<Cell<usize>>,
    environment: Rc<RefCell<Option<Environment>>>,
    chrome_view: Rc<RefCell<Option<WebView>>>,
    content_view: Rc<RefCell<Option<WebView>>>,
    chrome_controller: Rc<RefCell<Option<Controller>>>,
    window: Rc<Cell<Option<Hwnd>>>,
    chrome_hwnd: Rc<Cell<Option<Hwnd>>>,
    class: Rc<RefCell<Vec<u16>>>,
    size: Rc<Cell<(i32, i32)>>,
    url: Rc<RefCell<String>>,
    title: Rc<RefCell<String>>,
    protection: Rc<Cell<bool>>,
    safe_view: Rc<Cell<bool>>,
    restore_session: Rc<Cell<bool>>,
    bookmarks_bar: Rc<Cell<bool>>,
    autosave: Rc<Cell<bool>>,
    language: Rc<Cell<UiLanguage>>,
    engine: Rc<RefCell<String>>,
    history: Rc<RefCell<History>>,
    bookmarks: Rc<RefCell<Vec<String>>>,
    downloads: Rc<RefCell<Vec<DownloadItem>>>,
    index: Rc<RefCell<Index>>,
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

/// `true` when Ctrl is physically down (WebView2 does not report modifiers).
fn ctrl_down() -> bool {
    unsafe { GetAsyncKeyState(VK_CONTROL as i32) < 0 }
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

/// Short label for a tab before the page reports its title.
fn display_title(url: &str) -> String {
    let lower = url.to_ascii_lowercase();
    for (prefix, label) in [
        ("kitten://home", "Nouvel onglet"),
        ("kitten://privacy", "Bouclier"),
        ("kitten://settings", "Paramètres"),
        ("kitten://history", "Historique"),
        ("kitten://downloads", "Téléchargements"),
        ("kitten://bookmarks", "Favoris"),
        ("kitten://accounts", "Comptes"),
    ] {
        if lower.starts_with(prefix) {
            return label.to_owned();
        }
    }
    if let Ok(parsed) = url::Url::parse(url) {
        if let Some(host) = parsed.host_str() {
            return host.trim_start_matches("www.").chars().take(30).collect();
        }
    }
    if url.trim().is_empty() {
        "Nouvel onglet".to_owned()
    } else {
        url.chars().take(30).collect()
    }
}

/// Native Yes/No dialog for a site permission.
fn prompt_permission(hwnd: Hwnd, site: &str, permission: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONQUESTION, MB_YESNO,
    };
    let message: Vec<u16> = format!("{site} souhaite utiliser {permission}. Autoriser ?")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let caption: Vec<u16> = "Permission du site"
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

fn permission_label(kind: PermissionKind) -> &'static str {
    match kind {
        PermissionKind::Microphone => "le microphone",
        PermissionKind::Camera => "la caméra",
        PermissionKind::Geolocation => "votre position",
        PermissionKind::Notifications => "les notifications",
        PermissionKind::ClipboardRead => "le presse-papiers",
        PermissionKind::MultipleAutomaticDownloads => "plusieurs téléchargements automatiques",
        PermissionKind::FileReadWrite => "vos fichiers",
        _ => "une permission sensible",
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
        {
            let mut tabs = self.tabs.borrow_mut();
            if let Some(tab) = tabs.iter_mut().find(|tab| tab.id == id) {
                tab.title = title.to_owned();
            }
        }
        if id == self.active_tab_id() {
            *self.title.borrow_mut() = title.to_owned();
        }
        // A meaningful title makes the page findable in the local engine.
        if let Some(url) = self.tab(id).map(|tab| tab.url) {
            self.index_title(&url, title);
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
        let engine = search_engine_name(&self.engine.borrow()).to_owned();
        let account = self.accounts.borrow().active_account().name.clone();
        let active_id = self.active_tab_id();
        let views: Vec<chrome::TabView> = {
            let tabs = self.tabs.borrow();
            tabs.iter()
                .map(|tab| chrome::TabView {
                    title: if tab.title.is_empty() {
                        display_title(&tab.url)
                    } else {
                        tab.title.clone()
                    },
                    pinned: tab.pinned,
                    active: tab.id == active_id,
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
        chrome::state_json(&chrome::ChromeState {
            tabs: &views,
            url: &url,
            bookmarked: bookmarks.iter().any(|bookmark| *bookmark == url),
            protection: self.protection.get(),
            blocked,
            bookmarks: &bookmarks,
            safe_view: self.safe_view.get(),
            engine: &engine,
            private: self.private,
            downloads: self.downloads.borrow().len(),
            account: &account,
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
            let enabled = self.autosave.get();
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
        let (width, height) = self.measured_size();
        let chrome_height = self.chrome_height();
        let content_height = (height - chrome_height).max(0);
        let hwnd = create_child(parent, &class, 0, chrome_height, width, content_height);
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
    fn activate(&self) {
        let tab_id = self.active_tab_id();
        if !self.ensure_view(tab_id) {
            return;
        }
        let (width, height) = self.measured_size();
        let chrome_height = self.chrome_height();
        let content_height = (height - chrome_height).max(0);
        let mut active_view = None;
        {
            let views = self.views.borrow();
            for view in views.iter() {
                let _ = view.controller.set_bounds(0, 0, width, content_height);
                unsafe {
                    let _ = MoveWindow(view.hwnd, 0, chrome_height, width, content_height, 1);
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
        self.load_tab(tab_id);
        self.apply_autosave();
        self.push();
    }

    fn layout(&self) {
        let (width, height) = self.measured_size();
        let chrome_height = self.chrome_height();
        let content_height = (height - chrome_height).max(0);
        if let Some(hwnd) = self.chrome_hwnd.get() {
            unsafe {
                let _ = MoveWindow(hwnd, 0, 0, width, chrome_height, 1);
            }
        }
        if let Some(controller) = self.chrome_controller.borrow().as_ref() {
            let _ = controller.set_bounds(0, 0, width, chrome_height);
        }
        for view in self.views.borrow().iter() {
            unsafe {
                let _ = MoveWindow(view.hwnd, 0, chrome_height, width, content_height, 1);
            }
            let _ = view.controller.set_bounds(0, 0, width, content_height);
        }
    }

    fn show(&self, page_url: &str, html: &str) {
        let tab_id = self.active_tab_id();
        self.set_tab_url(tab_id, page_url);
        self.mark_loaded(tab_id);
        match self.content_view.borrow().as_ref() {
            Some(view) => match view.navigate_to_string(html) {
                Ok(()) => stage(&format!("internal page {page_url}: {} bytes", html.len())),
                Err(error) => eprintln!("[show] {page_url} failed: {error:?}"),
            },
            None => eprintln!("[show] {page_url}: no content view"),
        }
        self.set_scripts(true);
        self.push();
    }

    fn show_settings(&self) {
        let account = self.accounts.borrow().active_account().name.clone();
        let html = settings_page(
            self.language.get(),
            &self.engine.borrow(),
            self.safe_view.get(),
            self.protection.get(),
            self.restore_session.get(),
            self.bookmarks_bar.get(),
            self.autosave.get(),
            &account,
            self.zoom.get(),
        );
        self.show("kitten://settings", &html);
    }

    fn show_accounts(&self) {
        let html = accounts_page(self.language.get(), &self.accounts.borrow());
        self.show("kitten://accounts", &html);
    }

    /// Makes `id` the active account and reopens the browser on its profile.
    fn switch_account(&self, id: &str) {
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
        let question = format!(
            "Supprimer le compte « {name} » et toutes ses données ?\n\
             Historique, favoris, session et index de recherche seront perdus."
        );
        if !confirm(hwnd, &question) {
            return;
        }
        let mut accounts = self.accounts.borrow_mut();
        let Some(removed) = accounts.remove(id) else {
            return;
        };
        let _ = accounts.save(&self.root);
        drop(accounts);
        let _ = std::fs::remove_dir_all(self.root.join(&removed.dir));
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
            let _ = view.navigate_to_string(&chrome::html(
                self.private,
                search_engine_name(&self.engine.borrow()),
                self.language.get(),
            ));
        }
        self.push();
    }

    fn show_downloads(&self) {
        let rows = self.download_rows();
        let html = downloads::downloads_page(self.language.get(), &rows);
        self.show("kitten://downloads", &html);
    }

    fn show_history(&self) {
        let html = history_page(self.language.get(), &self.history.borrow().entries);
        self.show("kitten://history", &html);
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

    /// Saves the index after a change (never in a private window).
    fn save_index(&self) {
        if self.private {
            return;
        }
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
        self.downloads
            .borrow()
            .iter()
            .map(|item| {
                let name = Path::new(&item.path)
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| item.path.clone());
                let received = item.operation.bytes_received();
                let total = item.operation.total_bytes_to_receive();
                let state = if total > 0 {
                    format!(
                        "{} / {} · {:?}",
                        human_size(received),
                        human_size(total),
                        item.operation.state()
                    )
                } else {
                    format!("{} · {:?}", human_size(received), item.operation.state())
                };
                DownloadRow {
                    name,
                    url: item.url.clone(),
                    state,
                }
            })
            .collect()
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
        if !imported.is_empty() {
            self.bookmarks.borrow_mut().extend(imported);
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
            let html = home_page(language, self.private, &self.engine.borrow(), indexed);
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
        if lower == "kitten://action/clearhistory" {
            self.history.borrow_mut().entries.clear();
            self.persist();
            self.show_history();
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
                self.persist();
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
        if let Some(key) = lower.strip_prefix("kitten://toggle/") {
            match key {
                "safeview" => self.safe_view.set(!self.safe_view.get()),
                "strict" => self.protection.set(!self.protection.get()),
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
            self.protection.get(),
            self.language.get(),
        );
        self.mark_loaded(tab_id);
    }

    /// Navigates the active tab.
    fn navigate(&self, target: &str) {
        if target.is_empty() {
            return;
        }
        let tab_id = self.active_tab_id();
        if !self.ensure_view(tab_id) {
            return;
        }
        if self.internal(target) {
            return;
        }
        stage(&format!("navigate tab {tab_id} -> {target}"));
        self.set_tab_url(tab_id, target);
        self.mark_loaded(tab_id);
        if self.safe_view.get() {
            self.start_safe_view(tab_id, target);
        } else if let Some(view) = self.content_view.borrow().as_ref() {
            // A tab that showed a Safe View page keeps scripting off until the
            // next normal navigation re-enables it.
            set_view_scripts(view, true);
            match view.navigate(target) {
                Ok(()) => stage("navigate accepted"),
                Err(error) => eprintln!("[navigate] {target} failed: {error:?}"),
            }
        }
        self.push();
    }

    /// Opens `target` in a new tab and focuses it.
    fn open_tab(&self, target: &str) {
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
        self.tabs.borrow_mut().push(Tab {
            id,
            url: target.clone(),
            title: String::new(),
            pinned: false,
            blocked: 0,
        });
        let index = self.tabs.borrow().len() - 1;
        self.active.set(index);
        *self.url.borrow_mut() = target.clone();
        self.activate();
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
        let id = self.tabs.borrow()[index].id;
        self.destroy_view(id);
        if len == 1 {
            let new_id = {
                let id = self.next_id.get() + 1;
                self.next_id.set(id);
                id
            };
            self.tabs.borrow_mut()[0] = Tab {
                id: new_id,
                url: "kitten://home".to_owned(),
                title: String::new(),
                pinned: false,
                blocked: 0,
            };
            self.active.set(0);
            *self.url.borrow_mut() = "kitten://home".to_owned();
            self.activate();
            return;
        }
        self.tabs.borrow_mut().remove(index);
        let new_index = self.active.get().min(self.tabs.borrow().len() - 1);
        self.active.set(new_index);
        let url = self.tabs.borrow()[new_index].url.clone();
        *self.url.borrow_mut() = url;
        self.activate();
        self.persist();
    }

    fn switch_tab(&self, index: usize) {
        if index >= self.tabs.borrow().len() {
            return;
        }
        self.active.set(index);
        let url = self.tabs.borrow()[index].url.clone();
        *self.url.borrow_mut() = url;
        self.activate();
    }

    fn next_tab(&self) {
        let len = self.tabs.borrow().len();
        if len > 1 {
            self.switch_tab((self.active_index() + 1) % len);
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

    fn toggle_bookmark(&self) {
        let url = self.url.borrow().clone();
        if !url.starts_with("http") {
            return;
        }
        {
            let mut bookmarks = self.bookmarks.borrow_mut();
            match bookmarks.iter().position(|bookmark| *bookmark == url) {
                Some(index) => {
                    bookmarks.remove(index);
                }
                None => bookmarks.push(url.clone()),
            }
        }
        self.index.borrow_mut().record_bookmark(&url);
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
                group: String::new(),
            })
            .collect()
    }

    /// Writes prefs, history, bookmarks and the session (never in private mode).
    fn persist(&self) {
        if self.private {
            return;
        }
        let mut prefs = self.store.load_prefs();
        prefs.language = language_code(self.language.get()).to_owned();
        prefs.search_engine = self.engine.borrow().clone();
        prefs.prefer_safe_view = self.safe_view.get();
        prefs.strict_tracking = self.protection.get();
        prefs.restore_session = self.restore_session.get();
        prefs.show_bookmarks_bar = self.bookmarks_bar.get();
        prefs.password_autosave = self.autosave.get();
        prefs.default_zoom = self.zoom.get();
        if let Err(error) = self.store.save_prefs(&prefs) {
            eprintln!("[store] prefs: {error}");
        }
        let _ = self.store.save_history(&self.history.borrow());
        let _ = self.store.save_bookmarks(&self.bookmarks.borrow());
        let session = Session::from_tabs(&self.session_tabs(), self.active_index());
        let _ = self.store.save_session(&session);
        let _ = self.store.save_search_index(&self.index.borrow());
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
        self.with_active_controller(|controller| {
            let factor = (controller.zoom_factor() + delta).clamp(0.25, 5.0);
            let _ = controller.set_zoom_factor(factor);
        });
    }

    fn reset_zoom(&self) {
        self.with_active_controller(|controller| {
            let _ = controller.set_zoom_factor(1.0);
        });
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
        if self.safe_view.get() {
            let url = self.url.borrow().clone();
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

    fn toggle_shields(&self) {
        self.protection.set(!self.protection.get());
        self.persist();
        self.push();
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

    /// Labels and ids of the browser menu. It is drawn as a native popup, so it
    /// can never be clipped by the chrome strip; `0` is a separator and
    /// `u32::MAX` the disabled account header.
    ///
    /// Kept outside [`App`] so the labels are testable without a window.
    fn menu_entries(language: UiLanguage, account: &str) -> Vec<(u32, String)> {
        let text = |french: &str, english: &str| ui_text(language, french, english);
        vec![
            (
                u32::MAX,
                format!("{} \u{00b7} {}", text("Compte", "Account"), account),
            ),
            (1, text("Gérer les comptes…", "Manage accounts…")),
            (0, String::new()),
            (2, format!("{}\tCtrl+T", text("Nouvel onglet", "New tab"))),
            (
                3,
                format!(
                    "{}\tCtrl+Maj+N",
                    text("Nouvelle fenêtre privée", "New private window")
                ),
            ),
            (0, String::new()),
            (4, format!("{}\tCtrl+H", text("Historique", "History"))),
            (
                5,
                format!("{}\tCtrl+J", text("Téléchargements", "Downloads")),
            ),
            (6, text("Favoris", "Bookmarks")),
            (0, String::new()),
            (7, text("Paramètres", "Settings")),
            (8, text("Importer des favoris…", "Import bookmarks…")),
            (0, String::new()),
            (
                9,
                text("\u{00c0} propos d'Open Kitten", "About Open Kitten"),
            ),
            (10, text("Quitter", "Quit")),
        ]
    }

    /// Shows the browser menu as a native popup under the mouse pointer.
    fn open_menu(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW,
            SetForegroundWindow, TrackPopupMenu, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN,
            TPM_RETURNCMD, TPM_TOPALIGN, WM_NULL,
        };
        let Some(hwnd) = self.window.get() else {
            return;
        };
        let account = self.accounts.borrow().active_account().name.clone();
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return;
        }
        for (id, label) in Self::menu_entries(self.language.get(), &account) {
            let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let flags = match id {
                0 => MF_SEPARATOR,
                u32::MAX => MF_STRING | MF_GRAYED,
                _ => MF_STRING,
            };
            unsafe {
                AppendMenuW(menu, flags, id as usize, wide.as_ptr());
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
            // Standard menu dismissal: keeps the owner window responsive.
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
        self.run_menu_action(selected as u32);
    }

    /// Runs the action chosen in the native menu.
    fn run_menu_action(&self, id: u32) {
        match id {
            1 => self.show_accounts(),
            2 => self.open_tab("kitten://home"),
            3 => Self::spawn_private(),
            4 => self.show_history(),
            5 => self.show_downloads(),
            6 => self.show_bookmarks(),
            7 => self.show_settings(),
            8 => self.import_bookmarks(),
            9 => self.about(),
            10 => quit(),
            _ => {}
        }
    }

    fn about(&self) {
        if let Some(hwnd) = self.window.get() {
            let message: Vec<u16> =
                "Open Kitten 2.0 — navigateur Rust, un moteur de rendu par onglet.\n\
                 Aucune télémétrie, aucune synchronisation distante.\n\
                 Comptes locaux : chaque profil garde ses données sur ce disque.\n\
                 Recherche : Kitten Search par défaut."
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
            let caption: Vec<u16> = "À propos d'Open Kitten"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            unsafe {
                let _ = windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    hwnd,
                    message.as_ptr(),
                    caption.as_ptr(),
                    0,
                );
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
            "menu" => {
                let action = value.get("action").and_then(|v| v.as_str()).unwrap_or("");
                match action {
                    "open" => self.open_menu(),
                    "newtab" => self.open_tab("kitten://home"),
                    "private" => Self::spawn_private(),
                    "history" => self.show_history(),
                    "downloads" => self.show_downloads(),
                    "bookmarks" => self.show_bookmarks(),
                    "accounts" => self.show_accounts(),
                    "settings" => self.show_settings(),
                    "import" => self.import_bookmarks(),
                    "about" => self.about(),
                    "quit" => quit(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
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
                let current = app.tab(tab_id).map(|tab| tab.url).unwrap_or_default();
                match evaluate_navigation(
                    &target,
                    &current,
                    args.is_redirected(),
                    app.protection.get(),
                ) {
                    NavigationDecision::Allow => {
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
                            // Leaving a Safe View page: the reader document turned
                            // scripting off, so turn it back on for the web page.
                            set_view_scripts(&renderer, true);
                        }
                        if tab_id == app.active_tab_id() {
                            app.push();
                        }
                    }
                    NavigationDecision::Block => {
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
                    NavigationDecision::Internal(page) => {
                        let _ = args.set_cancel(true);
                        if tab_id == app.active_tab_id() {
                            app.internal(&page);
                        }
                    }
                }
            })
        {
            registrations.push(registration);
        }
    }

    // Shields: refuse tracker sub-resources and count them per tab.
    {
        let app = app.clone();
        if let Ok(registration) =
            view.on_web_resource_requested("*", move |request: WebResourceRequest| {
                let uri = request.uri();
                if app.protection.get() && !evaluate_resource(&uri, true) {
                    app.count_blocked(tab_id);
                    return Some(
                        WebResourceResponse::new(Vec::<u8>::new()).status(204, "No Content"),
                    );
                }
                None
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
                if !args.is_user_initiated() {
                    let _ = args.set_state(PermissionState::Deny);
                    return;
                }
                let site = url::Url::parse(&args.uri())
                    .ok()
                    .and_then(|url| url.host_str().map(str::to_owned))
                    .unwrap_or_else(|| args.uri());
                let allowed = prompt_permission(
                    app.window.get().unwrap_or(std::ptr::null_mut()),
                    &site,
                    permission_label(args.kind()),
                );
                let _ = args.set_state(if allowed {
                    PermissionState::Allow
                } else {
                    PermissionState::Deny
                });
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
                if target.is_empty() {
                    return;
                }
                let _ = args.set_handled(true);
                app.open_tab(&target);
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
                let current = app.tab(tab_id).map(|tab| tab.url).unwrap_or_default();
                if !current.starts_with("kitten://") || tab_id != app.active_tab_id() {
                    return;
                }
                let Ok(value) =
                    serde_json::from_str::<serde_json::Value>(&args.web_message_as_json())
                else {
                    return;
                };
                match value.get("cmd").and_then(|field| field.as_str()) {
                    Some("search") => {
                        let query = value
                            .get("q")
                            .and_then(|field| field.as_str())
                            .unwrap_or("");
                        app.run_local_search(query);
                    }
                    Some("account") => {
                        if value.get("action").and_then(|field| field.as_str()) == Some("create") {
                            let name = value
                                .get("name")
                                .and_then(|field| field.as_str())
                                .unwrap_or("");
                            app.create_account(name);
                        }
                    }
                    _ => {}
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
                        app.open_tab("kitten://home");
                        true
                    }
                    (true, 0x57) => {
                        app.close_tab(app.active_index());
                        true
                    }
                    (true, 0x09) => {
                        app.next_tab();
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
        if let Ok(registration) = view.on_navigation_completed(move |_| {
            if app.smoke {
                quit();
                return;
            }
            let Some(renderer) = app.view_for(tab_id) else {
                return;
            };
            let url = app.tab(tab_id).map(|tab| tab.url).unwrap_or_default();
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
    let mut make = |url: String, pinned: bool| {
        next_id += 1;
        Tab {
            id: next_id,
            url,
            title: String::new(),
            pinned,
            blocked: 0,
        }
    };
    if private || !prefs.restore_session {
        return vec![make("kitten://home".to_owned(), false)];
    }
    let restored: Vec<Tab> = store
        .load_session()
        .restored_tabs()
        .into_iter()
        .filter(|tab| !tab.url.trim().is_empty())
        .map(|tab| make(tab.url, tab.pinned))
        .collect();
    if restored.is_empty() {
        vec![make("kitten://home".to_owned(), false)]
    } else {
        restored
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
        let profile_dir = root.join(profile_dir_name);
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

fn main() -> windows_webview::Result<()> {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.iter().any(|argument| argument == "--self-test") {
        std::process::exit(selfcheck::run());
    }
    // Accounts decide which profile folder is used; the first account keeps the
    // historical `Default` folder, so existing data stays where it was.
    let root = data_dir();
    let accounts = Accounts::load(&root);
    let _ = accounts.save(&root);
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
    let ui_smoke = arguments
        .iter()
        .any(|argument| argument == "--ui-smoke-test");
    let private_smoke = arguments
        .iter()
        .any(|argument| argument == "--private-smoke-test");
    let private = private_smoke || arguments.iter().any(|argument| argument == "--private");
    let smoke = ui_smoke || private_smoke;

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
        Store::open(&preferred_profile)
            .load_prefs()
            .show_bookmarks_bar,
    );
    let app_slot: Rc<RefCell<Option<App>>> = Rc::new(RefCell::new(None));
    let window = Window::new("Open Kitten")
        .size(1200, 800)
        .on_resize({
            let app_slot = app_slot.clone();
            move |width, height| {
                if let Some(app) = app_slot.borrow().as_ref() {
                    app.size.set((width, height));
                    app.layout();
                }
            }
        })
        .create()?;
    let window_hwnd = window.hwnd();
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
        eprintln!(
            "[startup] WebView2 could not open any profile folder. \
             Set OPEN_KITTEN_DATA_DIR to a writable folder and retry."
        );
        return Ok(());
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
    let _ = chrome_view.navigate_to_string(&chrome::html(
        private,
        search_engine_name(&normalized_search_engine(&prefs.search_engine)),
        language_from_code(&prefs.language),
    ));
    unsafe {
        let _ = ShowWindow(chrome_hwnd, SW_SHOW);
    }

    let app = App {
        store: store.clone(),
        private,
        smoke,
        tabs: Rc::new(RefCell::new(tabs)),
        views: Rc::new(RefCell::new(Vec::new())),
        next_id: Rc::new(Cell::new(last_id)),
        active: Rc::new(Cell::new(active)),
        environment: Rc::new(RefCell::new(Some(environment))),
        chrome_view: Rc::new(RefCell::new(Some(chrome_view.clone()))),
        content_view: Rc::new(RefCell::new(None)),
        chrome_controller: Rc::new(RefCell::new(Some(chrome_controller))),
        window: Rc::new(Cell::new(Some(window_hwnd))),
        chrome_hwnd: Rc::new(Cell::new(Some(chrome_hwnd))),
        class: Rc::new(RefCell::new(class)),
        size: Rc::new(Cell::new((width, height))),
        url: Rc::new(RefCell::new(first_url)),
        title: Rc::new(RefCell::new("Open Kitten".to_owned())),
        protection: Rc::new(Cell::new(prefs.strict_tracking)),
        safe_view: Rc::new(Cell::new(prefs.prefer_safe_view)),
        restore_session: Rc::new(Cell::new(prefs.restore_session)),
        bookmarks_bar: Rc::new(Cell::new(prefs.show_bookmarks_bar)),
        autosave: Rc::new(Cell::new(prefs.password_autosave)),
        language: Rc::new(Cell::new(language_from_code(&prefs.language))),
        engine: Rc::new(RefCell::new(normalized_search_engine(&prefs.search_engine))),
        history: Rc::new(RefCell::new(store.load_history())),
        bookmarks: Rc::new(RefCell::new(store.load_bookmarks())),
        downloads: Rc::new(RefCell::new(Vec::new())),
        index: Rc::new(RefCell::new(
            store.load_search_index().merged_with_bundled(),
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

    let mut registrations = Vec::new();

    // Chrome ⇄ Rust bridge.
    {
        let app = app.clone();
        registrations.push(chrome_view.on_web_message_received(
            move |args: WebMessageReceivedArgs| {
                let message = args.web_message_as_json();
                stage(&format!("web message: {message}"));
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(&message) {
                    app.command(&value);
                }
                app.push();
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

    run();
    drop(registrations);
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
    fn the_menu_is_localized_and_keeps_stable_ids() {
        let french = App::menu_entries(UiLanguage::French, "Principal");
        assert!(french
            .iter()
            .any(|(_, label)| label.contains("Gérer les comptes")));
        assert!(french
            .iter()
            .any(|(_, label)| label.starts_with("Nouvel onglet\tCtrl+T")));
        assert!(french
            .iter()
            .any(|(_, label)| label.contains("Compte · Principal")));
        let english = App::menu_entries(UiLanguage::English, "Work");
        assert!(english
            .iter()
            .any(|(_, label)| label.contains("Manage accounts")));
        assert!(english
            .iter()
            .any(|(_, label)| label.contains("Account · Work")));
        let mut ids: Vec<u32> = french
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| *id != 0)
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, u32::MAX]);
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
