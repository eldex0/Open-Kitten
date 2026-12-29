//! Download handling: destination naming and the `kitten://downloads` page.
//!
//! WebView2 reports each download before it starts; the shell picks a path in
//! the user's Downloads folder and keeps the `DownloadOperation` so the page can
//! show live state and progress without polling the network.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::localization::{ui_text, UiLanguage};
use crate::pages::html_escape;

/// Maximum length kept for a generated file name.
const MAX_NAME: usize = 120;

/// Windows device names that cannot be used as a file stem.
const RESERVED_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// `true` when the stem is a reserved Windows device name.
fn is_reserved(stem: &str) -> bool {
    RESERVED_NAMES
        .iter()
        .any(|name| stem.eq_ignore_ascii_case(name))
}

/// Keeps only characters that are safe in a Windows file name.
fn sanitize_component(text: &str, cap: usize) -> String {
    let mut output = String::new();
    for character in text.chars() {
        let mapped = if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
            character
        } else {
            '_'
        };
        output.push(mapped);
        if output.chars().count() >= cap {
            break;
        }
    }
    output
}

/// Derives a safe file name from a download URL.
///
/// The stem and the extension are sanitized separately so a long name keeps a
/// usable `.<ext>` suffix, and Windows device names (`CON`, `NUL`, …) become
/// writable instead of failing at creation time.
pub fn safe_file_name(url: &str) -> String {
    let without_suffix = url.split(['?', '#']).next().unwrap_or(url);
    let last = without_suffix
        .rsplit('/')
        .find(|segment| !segment.is_empty())
        .unwrap_or("")
        .trim_end_matches(['.', ' ']);
    let (raw_stem, raw_extension) = match last.rsplit_once('.') {
        Some((stem, extension))
            if !stem.is_empty() && !extension.is_empty() && extension.chars().count() <= 12 =>
        {
            (stem, sanitize_component(extension, 12))
        }
        _ => (last, String::new()),
    };
    let extension = if raw_extension.trim_matches('_').is_empty() {
        String::new()
    } else {
        format!(".{raw_extension}")
    };
    let room = MAX_NAME.saturating_sub(extension.chars().count()).max(1);
    let mut stem = sanitize_component(raw_stem, room)
        .trim_start_matches(['.', '_'])
        .trim_end_matches(['.', ' ', '_'])
        .to_owned();
    if stem.is_empty() {
        stem = "telechargement".to_owned();
    }
    if is_reserved(&stem) {
        stem = format!("_{stem}");
    }
    let mut name = format!("{stem}{extension}");
    if name.chars().count() > MAX_NAME {
        let keep = MAX_NAME.saturating_sub(extension.chars().count());
        let stem: String = stem.chars().take(keep).collect();
        name = format!("{stem}{extension}");
    }
    name
}

/// Returns a path in `directory` that does not collide with an existing file.
pub fn unique_path(directory: &Path, file_name: &str) -> PathBuf {
    let candidate = directory.join(file_name);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, extension) = match file_name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem.to_owned(), format!(".{extension}")),
        _ => (file_name.to_owned(), String::new()),
    };
    for counter in 1..1000 {
        let candidate = directory.join(format!("{stem} ({counter}){extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    directory.join(format!("{stem}-{}{extension}", std::process::id()))
}

/// Localized label for a WebView2 download state (reported as a debug name).
pub fn download_state_label(language: UiLanguage, state: &str) -> String {
    let lower = state.to_ascii_lowercase();
    let (french, english) = if lower.contains("completed") {
        ("Terminé", "Completed")
    } else if lower.contains("pause") {
        ("En pause", "Paused")
    } else if lower.contains("progress") {
        ("En cours", "In progress")
    } else if lower.contains("interrupt") || lower.contains("fail") {
        ("Interrompu", "Interrupted")
    } else {
        (state, state)
    };
    ui_text(language, french, english)
}

/// Human-readable size for a downloaded byte count.
pub fn human_size(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 o".to_owned();
    }
    let value = bytes as f64;
    if value < 1024.0 {
        return format!("{bytes} o");
    }
    if value < 1024.0 * 1024.0 {
        return format!("{:.0} Kio", value / 1024.0);
    }
    if value < 1024.0 * 1024.0 * 1024.0 {
        return format!("{:.1} Mio", value / (1024.0 * 1024.0));
    }
    format!("{:.2} Gio", value / (1024.0 * 1024.0 * 1024.0))
}

/// One download kept in the profile so the list survives a restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDownload {
    pub url: String,
    pub path: String,
    pub state: String,
}

/// One row of the downloads page: file name, source URL, state label and the
/// controls the live WebView2 download currently accepts.
pub struct DownloadRow {
    pub name: String,
    pub url: String,
    pub state: String,
    /// The download is running and can be paused.
    pub can_pause: bool,
    /// The download is paused or interrupted and can be resumed.
    pub can_resume: bool,
}

/// Builds the `kitten://downloads` page.
pub fn downloads_page(language: UiLanguage, rows: &[DownloadRow]) -> String {
    let title = ui_text(language, "Téléchargements", "Downloads");
    let mut body = String::new();
    for (position, row) in rows.iter().enumerate() {
        let mut control = String::new();
        if row.can_pause {
            control.push_str(&format!(
                "<a href='kitten://downloads/pause/{position}'>{}</a>",
                html_escape(&ui_text(language, "Mettre en pause", "Pause"))
            ));
        }
        if row.can_resume {
            control.push_str(&format!(
                "<a href='kitten://downloads/resume/{position}'>{}</a>",
                html_escape(&ui_text(language, "Reprendre", "Resume"))
            ));
        }
        body.push_str(&format!(
            "<div class='row'><div class='head'><span class='name'>{}</span><span class='state'>{}</span></div>\
             <a class='url' href='{}'>{}</a>\
             <div class='acts'>{control}<a href='kitten://downloads/open/{position}'>{open}</a>\
             <a href='kitten://downloads/reveal/{position}'>{folder}</a></div></div>",
            html_escape(&row.name),
            html_escape(&row.state),
            html_escape(&row.url),
            html_escape(&row.url),
            open = html_escape(&ui_text(language, "Ouvrir", "Open")),
            folder = html_escape(&ui_text(language, "Dossier", "Folder")),
        ));
    }
    let count = ui_text(language, "%1 téléchargements", "%1 downloads")
        .replace("%1", &rows.len().to_string());
    if body.is_empty() {
        body = format!(
            "<p class='empty'>{}</p>",
            html_escape(&ui_text(
                language,
                "Aucun téléchargement pendant cette session.",
                "No downloads in this session.",
            ))
        );
    } else {
        body.push_str(&format!(
            "<p class='clear'><a href='kitten://downloads/clear'>{}</a></p>",
            html_escape(&ui_text(language, "Vider la liste", "Clear the list")),
        ));
    }
    let note = ui_text(
        language,
        "Les fichiers sont enregistrés dans votre dossier Téléchargements. Aucun historique de téléchargement n'est envoyé nulle part.",
        "Files are saved to your Downloads folder. No download history is ever sent anywhere.",
    );
    format!(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title><style>
:root{{color-scheme:dark}}body{{margin:0;background:#101116;color:#e8eaed;font-family:"Segoe UI",Arial,sans-serif;padding:3vh 6vw;max-width:780px}}
h1{{font-size:24px;margin:12px 0}}.back{{color:#aab1ff;text-decoration:none}}
.row{{border-bottom:1px solid #262a34;padding:12px 0}}.head{{display:flex;justify-content:space-between;gap:12px}}
.name{{font-weight:600}}.state{{color:#8b93a7;font-size:12px;white-space:nowrap}}
.url{{display:block;color:#8b93a7;text-decoration:none;font-size:12.5px;word-break:break-all;margin-top:3px}}
.url:hover{{color:#aab1ff}}.empty{{color:#8b93a7}}.note{{margin-top:22px;color:#7d8494;font-size:12px;line-height:1.5}}
.acts{{display:flex;gap:8px;margin-top:7px}}.acts a{{font-size:12px;color:#aab1ff;padding:3px 9px;border:1px solid #333a4d;border-radius:7px}}
.acts a:hover{{border-color:#6b6bff;text-decoration:none}}.clear{{margin:14px 0 0;font-size:12.5px}}
.count{{color:#8b93a7;font-size:12px;margin:6px 0 0}}
</style></head><body><main><a class="back" href="kitten://home">← Open Kitten</a><h1>{title}</h1><p class="count">{count}</p>{body}<p class="note">{note}</p></main></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_device_names_and_trailing_dots_are_neutralised() {
        assert_eq!(safe_file_name("https://example.org/CON"), "_CON");
        assert_eq!(safe_file_name("https://example.org/nul.txt"), "_nul.txt");
        assert_eq!(safe_file_name("https://example.org/report."), "report");
        assert_eq!(safe_file_name("https://example.org/report. "), "report");
    }

    #[test]
    fn long_names_keep_their_extension() {
        let long = format!("https://example.org/{}.tar.gz", "a".repeat(300));
        let name = safe_file_name(&long);
        assert_eq!(
            safe_file_name("https://example.org/archive.tar.gz"),
            "archive.tar.gz"
        );
        assert!(name.len() <= MAX_NAME, "{} chars", name.len());
        assert!(name.ends_with(".gz"), "{name}");
    }

    #[test]
    fn derives_readable_names_from_urls() {
        assert_eq!(
            safe_file_name("https://example.org/files/kitten-setup.exe?token=1#x"),
            "kitten-setup.exe"
        );
        assert_eq!(safe_file_name("https://example.org/"), "example.org");
        assert_eq!(safe_file_name("https://example.org/a%20b.zip"), "a_20b.zip");
        assert_eq!(safe_file_name("https://example.org/.."), "telechargement");
        assert!(!safe_file_name("https://example.org/../../etc/passwd").contains('/'));
    }

    fn scratch_dir(name: &str) -> std::path::PathBuf {
        // Stay inside the crate's target directory: it is writable in every
        // environment this project builds in, unlike some redirects of %TEMP%.
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("test-scratch")
            .join(format!("{name}-{}", std::process::id()))
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let dir = scratch_dir("downloads");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_path(&dir, "file.zip");
        assert_eq!(first.file_name().unwrap(), "file.zip");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_path(&dir, "file.zip");
        assert_eq!(second.file_name().unwrap(), "file (1).zip");
        std::fs::write(&second, b"x").unwrap();
        assert_eq!(
            unique_path(&dir, "file.zip").file_name().unwrap(),
            "file (2).zip"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_states_are_labelled_in_the_ui_language() {
        assert_eq!(
            download_state_label(UiLanguage::French, "Completed"),
            "Terminé"
        );
        assert_eq!(
            download_state_label(UiLanguage::English, "InProgress"),
            "In progress"
        );
        assert_eq!(
            download_state_label(UiLanguage::French, "Paused"),
            "En pause"
        );
        assert_eq!(download_state_label(UiLanguage::French, "Odd"), "Odd");
    }

    #[test]
    fn sizes_are_humanized() {
        assert_eq!(human_size(0), "0 o");
        assert_eq!(human_size(512), "512 o");
        assert_eq!(human_size(2048), "2 Kio");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 Mio");
    }

    #[test]
    fn saved_downloads_round_trip_through_json() {
        let saved = SavedDownload {
            url: "https://example.org/a.zip".to_owned(),
            path: "C:\\Downloads\\a.zip".to_owned(),
            state: "Completed".to_owned(),
        };
        let json = serde_json::to_string(&saved).unwrap();
        assert_eq!(serde_json::from_str::<SavedDownload>(&json).unwrap(), saved);
    }

    #[test]
    fn page_offers_open_reveal_and_clear_actions() {
        let rows = vec![DownloadRow {
            name: "archive.zip".to_owned(),
            url: "https://example.org/archive.zip".to_owned(),
            state: "Terminé".to_owned(),
            can_pause: false,
            can_resume: false,
        }];
        let page = downloads_page(UiLanguage::French, &rows);
        assert!(page.contains("kitten://downloads/open/0"));
        assert!(page.contains("kitten://downloads/reveal/0"));
        assert!(page.contains("kitten://downloads/clear"));
        assert!(page.contains("1 téléchargement"));
    }

    #[test]
    fn live_downloads_offer_pause_and_resume_only_when_allowed() {
        let rows = vec![
            DownloadRow {
                name: "big.iso".to_owned(),
                url: "https://example.org/big.iso".to_owned(),
                state: "En cours".to_owned(),
                can_pause: true,
                can_resume: false,
            },
            DownloadRow {
                name: "paused.iso".to_owned(),
                url: "https://example.org/paused.iso".to_owned(),
                state: "En pause".to_owned(),
                can_pause: false,
                can_resume: true,
            },
            DownloadRow {
                name: "done.zip".to_owned(),
                url: "https://example.org/done.zip".to_owned(),
                state: "Terminé".to_owned(),
                can_pause: false,
                can_resume: false,
            },
        ];
        let page = downloads_page(UiLanguage::English, &rows);
        assert!(page.contains("kitten://downloads/pause/0"));
        assert!(!page.contains("kitten://downloads/pause/1"));
        assert!(!page.contains("kitten://downloads/pause/2"));
        assert!(page.contains("kitten://downloads/resume/1"));
        assert!(!page.contains("kitten://downloads/resume/0"));
        assert!(page.contains(">Pause<"));
        assert!(page.contains(">Resume<"));
        let french = downloads_page(
            UiLanguage::French,
            &[DownloadRow {
                name: "a".to_owned(),
                url: "https://example.org/a".to_owned(),
                state: "En pause".to_owned(),
                can_pause: false,
                can_resume: true,
            }],
        );
        assert!(french.contains("Reprendre"));
    }

    #[test]
    fn page_lists_rows_and_escapes_them() {
        let rows = vec![DownloadRow {
            name: "a<b".to_owned(),
            url: "https://example.org/a".to_owned(),
            state: "Terminé".to_owned(),
            can_pause: false,
            can_resume: false,
        }];
        let page = downloads_page(UiLanguage::French, &rows);
        assert!(page.contains("a&lt;b"));
        assert!(page.contains("kitten://home"));
        assert!(downloads_page(UiLanguage::French, &[]).contains("Aucun téléchargement"));
    }
}
