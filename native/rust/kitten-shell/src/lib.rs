//! Pure-Rust browser shell for Open Kitten.
//!
//! Replaces the C++/Qt shell. The modules below are the platform-independent
//! core; the Win32/WebView2 presentation layer lives in `src/main.rs`.

pub mod accounts;
pub mod chrome;
pub mod downloads;
pub mod fetch;
pub mod history;
pub mod local_search;
pub mod localization;
pub mod net;
pub mod pages;
pub mod permissions;
pub mod policy;
pub mod presenter;
pub mod prefs;
pub mod profile;
pub mod reader;
pub mod safe_view;
pub mod search;
pub mod security;
pub mod selfcheck;
pub mod session;
pub mod shields;
pub mod store;
pub mod tab;
pub mod url_input;

pub use accounts::{Account, Accounts, ACCOUNTS_FILE, FIRST_DIR, MAX_ACCOUNTS};
pub use downloads::{
    downloads_page, human_size, safe_file_name, unique_path, DownloadRow, SavedDownload,
};
pub use fetch::{
    evaluate_redirect, is_supported_content_type, page_too_large, validate_page, FetchError,
    RedirectDecision, MAX_PAGE_BYTES, MAX_REDIRECTS,
};
pub use history::{History, HistoryEntry, MAX_HISTORY_ENTRIES};
pub use local_search::{
    fold, terms_for_text, tokenize, Document, Hit, Index, Origin, Stats, MAX_BODY_CHARS,
    MAX_RESULTS,
};
pub use localization::{language_code, language_from_code, language_name, ui_text, UiLanguage};
pub use net::{fetch_safe_view, resolve_redirect_target};
pub use pages::{
    accounts_page, bookmarks_page, error_page, history_page, home_page, https_warning_page,
    index_page, permissions_page, privacy_page, search_page, settings_page, tabs_page,
};
pub use permissions::{PermissionEntry, Permissions};
pub use presenter::{bitmap_info_header, to_bgra_top_down, to_dib_bottom_up};
pub use policy::{
    evaluate_navigation, evaluate_navigation_with, evaluate_resource, evaluate_resource_with,
    resource_kind, upgrade_to_https, NavigationDecision,
};
pub use prefs::{normalized_zoom, Preferences, ZOOM_CHOICES};
pub use profile::{
    extract_urls, import_bookmarks, merge_bookmarks, ExportedPreferences, ExportedProfile,
    PROFILE_FORMAT, PROFILE_VERSION,
};
pub use reader::reader_html;
pub use safe_view::{collect_css, simplify, SafeViewPage};
pub use search::{
    normalized_search_engine, percent_decode, percent_encode, search_endpoint, search_engine_name,
    search_url, ENGINES, KITTEN_SEARCH_ENDPOINT,
};
pub use security::{clean_url, is_tracking_host};
pub use session::{Session, SessionTab, MAX_RESTORED_TABS};
pub use shields::{ShieldSettings, SiteShield};
pub use store::Store;
pub use tab::NavigationHistory;
pub use url_input::resolve_input;
