//! Download handling: destination naming and the `kitten://downloads` page.
//!
//! WebView2 reports each download before it starts; the shell picks a path in
//! the user's Downloads folder and keeps the `DownloadOperation` so the page can
//! show live state and progress without polling the network.

use std::path::{Path, PathBuf};

use crate::localization::{ui_text, UiLanguage};
use crate::pages::html_escape;

/// Maximum length kept for a generated file name.
const MAX_NAME: usize = 120;

/// Derives a safe file name from a download URL.
pub fn safe_file_name(url: &str) -> String {
    let without_suffix = url.split(['?', '#']).next().unwrap_or(url);
    let last = without_suffix
        .rsplit('/')
        .find(|segment| !segment.is_empty())
        .unwrap_or("");
    let mut name = String::new();
    for character in last.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
            name.push(character);
        } else if character == '+' {
            name.push('_');
        } else if !character.is_ascii() {
            name.push('_');
        } else {
            name.push('_');
        }
        if name.len() >= MAX_NAME {
            break;
        }
    }
    let trimmed = name.trim_matches(['.', '_']).to_owned();
    if trimmed.is_empty() {
        "telechargement".to_owned()
    } else {
        trimmed
    }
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

/// One row of the downloads page: file name, source URL, state label.
pub struct DownloadRow {
    pub name: String,
    pub url: String,
    pub state: String,
}

/// Builds the `kitten://downloads` page.
pub fn downloads_page(language: UiLanguage, rows: &[DownloadRow]) -> String {
    let title = ui_text(language, "Téléchargements", "Downloads");
    let mut body = String::new();
    for row in rows {
        body.push_str(&format!(
            "<div class='row'><div class='head'><span class='name'>{}</span><span class='state'>{}</span></div>\
             <a class='url' href='{}'>{}</a></div>",
            html_escape(&row.name),
            html_escape(&row.state),
            html_escape(&row.url),
            html_escape(&row.url),
        ));
    }
    if body.is_empty() {
        body = format!(
            "<p class='empty'>{}</p>",
            html_escape(&ui_text(
                language,
                "Aucun téléchargement pendant cette session.",
                "No downloads in this session.",
            ))
        );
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
</style></head><body><main><a class="back" href="kitten://home">← Open Kitten</a><h1>{title}</h1>{body}<p class="note">{note}</p></main></body></html>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn sizes_are_humanized() {
        assert_eq!(human_size(0), "0 o");
        assert_eq!(human_size(512), "512 o");
        assert_eq!(human_size(2048), "2 Kio");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 Mio");
    }

    #[test]
    fn page_lists_rows_and_escapes_them() {
        let rows = vec![DownloadRow {
            name: "a<b".to_owned(),
            url: "https://example.org/a".to_owned(),
            state: "Terminé".to_owned(),
        }];
        let page = downloads_page(UiLanguage::French, &rows);
        assert!(page.contains("a&lt;b"));
        assert!(page.contains("kitten://home"));
        assert!(downloads_page(UiLanguage::French, &[]).contains("Aucun téléchargement"));
    }
}
