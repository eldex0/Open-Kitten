//! Off-thread Kitten Safe View fetching.
//!
//! Fetching a page must never block the WebView2 event thread, so the request
//! runs on a worker thread and a Win32 timer polls for the result on the UI
//! thread. When the HTML is ready it is rendered with scripting disabled.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use kitten_shell::{error_page, fetch_safe_view, reader_html, UiLanguage};
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
use windows_webview::WebView;

type Hwnd = *mut core::ffi::c_void;

/// Timer id used for the polling loop.
const TIMER_ID: usize = 0x0C01;
/// How often the UI thread checks for a finished fetch.
const POLL_MS: u32 = 60;

struct Pending {
    receiver: Receiver<Result<(String, String), String>>,
    timer: usize,
    hwnd: Hwnd,
    view: Rc<RefCell<Option<WebView>>>,
    language: UiLanguage,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// Starts a Safe View fetch, cancelling any fetch already in flight.
pub fn start(
    view: Rc<RefCell<Option<WebView>>>,
    hwnd: Option<Hwnd>,
    url: &str,
    protection: bool,
    language: UiLanguage,
) {
    let Some(hwnd) = hwnd else {
        return;
    };
    let target = url.to_owned();
    let (sender, receiver) = channel();
    std::thread::spawn(move || {
        let result = match fetch_safe_view(&target, protection) {
            Ok(page) => {
                let html = reader_html(&page.document, &page.url);
                Ok((page.url, html))
            }
            Err(error) => Err(format!("{error:?}")),
        };
        let _ = sender.send(result);
    });

    PENDING.with(|slot| {
        if let Some(previous) = slot.borrow().as_ref() {
            unsafe {
                KillTimer(previous.hwnd, previous.timer);
            }
        }
        let timer = unsafe { SetTimer(hwnd, TIMER_ID, POLL_MS, Some(on_timer)) };
        *slot.borrow_mut() = Some(Pending {
            receiver,
            timer,
            hwnd,
            view,
            language,
        });
    });
}

unsafe extern "system" fn on_timer(_hwnd: Hwnd, _message: u32, _id: usize, _time: u32) {
    PENDING.with(|slot| {
        let finished = {
            let pending = slot.borrow();
            let Some(pending) = pending.as_ref() else {
                return;
            };
            match pending.receiver.try_recv() {
                Ok(result) => Some((result, pending.view.clone(), pending.language, pending.hwnd, pending.timer)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => None,
            }
        };
        let Some((result, view, language, hwnd, timer)) = finished else {
            return;
        };
        unsafe {
            KillTimer(hwnd, timer);
        }
        *slot.borrow_mut() = None;

        let Some(webview) = view.borrow().as_ref().cloned() else {
            return;
        };
        match result {
            Ok((url, html)) => {
                // Safe View documents never run scripts.
                if let Ok(settings) = webview.settings() {
                    let _ = settings.set_script_enabled(false);
                }
                let _ = webview.navigate_to_string(&html);
                let _ = url;
            }
            Err(reason) => {
                let html = error_page(
                    language,
                    &format!("Lecture isolée impossible ({reason})."),
                    "",
                );
                let _ = webview.navigate_to_string(&html);
            }
        }
    });
}
