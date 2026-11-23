//! Built-in pages: new tab, shields panel, settings, history, errors.
//!
//! Every page is a complete document rendered into the content view. Pages only
//! use `kitten://` links the shell understands, so they work without any remote
//! script or stylesheet.

use crate::localization::{ui_text, UiLanguage};
use crate::search::{search_endpoint, search_engine_name};

/// Escapes the four HTML metacharacters.
pub(crate) fn html_escape(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '&' => output.push_str("&amp;"),
            '"' => output.push_str("&quot;"),
            '\'' => output.push_str("&#39;"),
            _ => output.push(character),
        }
    }
    output
}

fn escape(value: &str) -> String {
    html_escape(value)
}

/// Replaces `%TOKEN%` placeholders once each.
fn template(source: &str, values: &[(&str, String)]) -> String {
    let mut output = source.to_owned();
    for (token, value) in values {
        output = output.replace(token, value);
    }
    output
}

const PAGE_STYLE: &str = r#":root{color-scheme:dark}
*{box-sizing:border-box}
body{margin:0;background:#101116;color:#eef0f6;font-family:"Segoe UI",Inter,Arial,sans-serif;line-height:1.5}
a{color:#aab1ff;text-decoration:none}a:hover{text-decoration:underline}
.wrap{width:min(820px,92vw);margin:0 auto;padding:32px 0 64px}
.back{color:#8f97ab;font-size:13px}
h1{font-size:26px;margin:14px 0 4px;letter-spacing:-.4px}
.lead{color:#a7aec0;margin:0 0 22px;font-size:14px}
.card{background:#191c24;border:1px solid #2b3040;border-radius:14px;padding:18px 20px;margin:12px 0}
.card h2{font-size:14px;margin:0 0 10px;color:#cdd3e2;text-transform:uppercase;letter-spacing:.6px}
.card p{margin:0;color:#aeb5c6;font-size:13.5px}
.opt{display:inline-flex;align-items:center;gap:6px;margin:3px 6px 3px 0;padding:7px 12px;border-radius:9px;
background:#20242e;color:#dfe3ec;border:1px solid #2f3546;font-size:13px}
.opt:hover{border-color:#4c5378;text-decoration:none}
.opt.on{background:#2a2f52;border-color:#6b6bff;color:#fff}
.tag{font-size:10px;font-weight:700;letter-spacing:.5px;color:#0f1015;background:#8b93ff;border-radius:999px;padding:2px 6px}
.server{font-size:12px;color:#7f879b;word-break:break-all}"#;

/// Builds the new-tab page. The selected engine is the hero of the page.
pub fn home_page(
    language: UiLanguage,
    private_mode: bool,
    search_engine: &str,
    _logo_source: &str,
) -> String {
    let provider = search_engine_name(search_engine);
    let endpoint = escape(search_endpoint(search_engine));
    let prompt = ui_text(language, "Rechercher avec %1", "Search with %1").replace("%1", provider);
    let button = ui_text(language, "Rechercher", "Search");
    let tagline = ui_text(
        language,
        "Navigateur Rust, sans télémétrie. Recherche propulsée par %1.",
        "Rust browser, no telemetry. Search powered by %1.",
    )
    .replace("%1", provider);
    let mode = if private_mode {
        ui_text(language, "Fenêtre privée", "Private window")
    } else {
        ui_text(language, "Navigation protégée", "Protected browsing")
    };
    let links = [
        (
            endpoint.clone(),
            ui_text(language, "Recherche Kitten", "Kitten Search"),
            ui_text(language, "Moteur du projet", "Project engine"),
        ),
        (
            "https://github.com/eldex0/Open-Kitten".to_owned(),
            "GitHub".to_owned(),
            ui_text(language, "Code source", "Source code"),
        ),
        (
            "kitten://privacy".to_owned(),
            ui_text(language, "Bouclier", "Shields"),
            ui_text(language, "Ce qui est bloqué", "What is blocked"),
        ),
        (
            "kitten://settings".to_owned(),
            ui_text(language, "Paramètres", "Settings"),
            ui_text(
                language,
                "Moteur, langue, options",
                "Engine, language, options",
            ),
        ),
        (
            "kitten://history".to_owned(),
            ui_text(language, "Historique", "History"),
            ui_text(language, "Local uniquement", "Local only"),
        ),
        (
            "kitten://downloads".to_owned(),
            ui_text(language, "Téléchargements", "Downloads"),
            ui_text(language, "Cette session", "This session"),
        ),
    ];
    let mut cards = String::new();
    for (href, title, description) in links {
        cards.push_str(&format!(
            "<a class='tile' href='{}'><strong>{}</strong><span>{}</span></a>",
            escape(&href),
            escape(&title),
            escape(&description),
        ));
    }

    let private_card = if private_mode {
        ui_text(
            language,
            "Fenêtre privée : historique, favoris et session ne sont pas enregistrés.",
            "Private window: history, bookmarks and session are not saved.",
        )
    } else {
        ui_text(
            language,
            "Aucune télémétrie : zéro requête sortante en dehors de vos navigations et de vos recherches.",
            "No telemetry: zero outbound requests beyond your own navigations and searches.",
        )
    };

    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>Open Kitten</title><style>
:root{color-scheme:dark}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;background:#0e0f14;color:#f3f5fb;font-family:"Segoe UI",Inter,Arial,sans-serif;overflow:auto}
body:before{content:"";position:fixed;inset:0;pointer-events:none;
background:radial-gradient(60% 45% at 50% -8%,rgba(107,107,255,.28),transparent 70%),
radial-gradient(38% 32% at 88% 88%,rgba(251,84,43,.12),transparent 70%)}
.page{position:relative;min-height:100vh;display:flex;flex-direction:column;align-items:center;padding:11vh 6vw 4vh}
h1{font-size:34px;letter-spacing:-1.2px;margin:0}
.sub{margin:6px 0 30px;color:#a6adc0;font-size:14px;text-align:center;max-width:660px}
form{width:min(700px,92vw);display:flex;gap:8px;background:#1b1e27;border:1px solid #3b3f52;border-radius:16px;padding:6px 6px 6px 18px;box-shadow:0 20px 50px rgba(0,0,0,.4)}
input{flex:1;background:transparent;border:0;outline:0;color:#fff;font-size:16px;padding:12px 4px}
input::placeholder{color:#8d94a7}
button{border:0;border-radius:11px;background:#6b6bff;color:#fff;font-weight:700;font-size:14px;padding:12px 20px;cursor:pointer}
button:hover{background:#7f7fff}
.grid{display:grid;grid-template-columns:repeat(3,minmax(150px,1fr));gap:11px;width:min(700px,92vw);margin-top:26px}
.tile{display:flex;flex-direction:column;gap:3px;padding:14px 16px;border-radius:13px;background:rgba(26,29,38,.9);
border:1px solid #2b3040;color:#eef0f6;font-size:13.5px}
.tile:hover{border-color:#6b6bff;text-decoration:none;transform:translateY(-1px)}
.tile strong{font-weight:650}
.tile span{color:#969eb2;font-size:12px}
.note{width:min(700px,92vw);margin-top:auto;padding-top:34px;color:#7e869a;font-size:12px;text-align:center}
.note b{color:#aab1ff;font-weight:600}
@media(max-width:640px){.grid{grid-template-columns:1fr 1fr}h1{font-size:28px}}
</style></head><body><main class="page">
<h1>Open Kitten</h1>
<p class="sub">%TAGLINE%</p>
<form action="%ENDPOINT%" method="get"><input name="q" autofocus autocomplete="off" placeholder="%PROMPT%"><button type="submit">%BUTTON%</button></form>
<div class="grid">%CARDS%</div>
<p class="note">%CARD% · %MODE% · Rust + WebView2</p>
</main></body></html>"#,
        &[
            ("%TAGLINE%", escape(&tagline)),
            ("%ENDPOINT%", endpoint),
            ("%PROMPT%", escape(&prompt)),
            ("%BUTTON%", escape(&button)),
            ("%CARDS%", cards),
            ("%CARD%", escape(&private_card)),
            ("%MODE%", escape(&mode)),
        ],
    )
}

/// Builds the shields page (`kitten://privacy`).
pub fn privacy_page(language: UiLanguage) -> String {
    let title = ui_text(language, "Bouclier Open Kitten", "Open Kitten Shields");
    let lead = ui_text(
        language,
        "Une protection locale, visible et désactivable par onglet.",
        "Local protection you can see and switch off per tab.",
    );
    let blocks = [
        (
            ui_text(language, "Traqueurs bloqués", "Trackers blocked"),
            ui_text(
                language,
                "Les requêtes vers les hôtes de pistage connus (doubleclick.net, google-analytics.com, googletagmanager.com, googlesyndication.com, facebook.net) sont refusées avant de quitter le navigateur. Le compteur de la barre d’outils est propre à chaque onglet.",
                "Requests to known tracking hosts (doubleclick.net, google-analytics.com, googletagmanager.com, googlesyndication.com, facebook.net) are refused before leaving the browser. The toolbar counter is per tab.",
            ),
        ),
        (
            ui_text(language, "Paramètres de pistage retirés", "Tracking parameters removed"),
            ui_text(
                language,
                "utm_*, fbclid, gclid, dclid, msclkid, mc_cid, mc_eid, igshid et identifiants similaires sont supprimés des adresses en mode lecture isolée.",
                "utm_*, fbclid, gclid, dclid, msclkid, mc_cid, mc_eid, igshid and similar identifiers are removed from addresses in isolated reading mode.",
            ),
        ),
        (
            ui_text(language, "Redirections dangereuses", "Unsafe redirects"),
            ui_text(
                language,
                "Une redirection HTTPS vers HTTP est refusée, y compris pendant une lecture isolée. Les erreurs de certificat restent visibles.",
                "An HTTPS-to-HTTP redirect is refused, including during isolated reading. Certificate errors stay visible.",
            ),
        ),
        (
            ui_text(language, "Safe View sans JavaScript", "Safe View without JavaScript"),
            ui_text(
                language,
                "Le mode lecture isolée réécrit la page en HTML statique puis désactive JavaScript dans le moteur. Aucun script, iframe ou image distante n’est chargé.",
                "Isolated reading rewrites the page as static HTML and then disables JavaScript in the engine. No script, iframe or remote image is loaded.",
            ),
        ),
        (
            ui_text(language, "Aucune télémétrie", "No telemetry"),
            ui_text(
                language,
                "Open Kitten n’envoie ni statistiques, ni identifiant, ni rapport de plantage. Les seules connexions sont vos navigations et vos recherches.",
                "Open Kitten sends no statistics, identifier or crash report. The only connections are your navigations and searches.",
            ),
        ),
    ];
    let mut sections = String::new();
    for (heading, body) in blocks {
        sections.push_str(&format!(
            "<section class='card'><h2>{}</h2><p>{}</p></section>",
            escape(&heading),
            escape(&body),
        ));
    }
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%</style></head>
<body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1><p class="lead">%LEAD%</p>%SECTIONS%</main></body></html>"#,
        &[
            ("%TITLE%", escape(&title)),
            ("%LEAD%", escape(&lead)),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%SECTIONS%", sections),
        ],
    )
}

/// Builds a complete error document.
pub fn error_page(language: UiLanguage, message: &str, url: &str) -> String {
    let title = ui_text(language, "Page indisponible", "Page unavailable");
    let hint = ui_text(
        language,
        "L’adresse a été refusée par le bouclier ou n’a pas pu être chargée.",
        "The address was refused by the shields or could not be loaded.",
    );
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%</style></head>
<body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>
<p class="lead">%HINT%</p><section class="card"><h2>%MESSAGE%</h2><p class="server">%URL%</p></section></main></body></html>"#,
        &[
            ("%TITLE%", escape(&title)),
            ("%HINT%", escape(&hint)),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%MESSAGE%", escape(message)),
            ("%URL%", escape(url)),
        ],
    )
}

/// Builds the settings page (`kitten://settings`). Changes are applied by
/// navigating to `kitten://lang/<code>`, `kitten://search/<engine>`,
/// `kitten://toggle/<key>` or `kitten://action/<name>`.
pub fn settings_page(
    language: UiLanguage,
    search_engine: &str,
    prefer_safe_view: bool,
    strict_tracking: bool,
    restore_session: bool,
    show_bookmarks_bar: bool,
    password_autosave: bool,
) -> String {
    use crate::localization::{language_code, language_name, SUPPORTED_LANGUAGES};

    let mut languages = String::new();
    for candidate in SUPPORTED_LANGUAGES {
        let active = candidate == language;
        languages.push_str(&format!(
            "<a href='kitten://lang/{}' class='opt{}'>{}{}</a>",
            language_code(candidate),
            if active { " on" } else { "" },
            escape(language_name(candidate)),
            if active { " ✔" } else { "" },
        ));
    }

    let mut engines = String::new();
    for engine in ["kitten", "brave", "qwant", "duckduckgo"] {
        let active = engine == search_engine;
        let tag = if engine == "kitten" {
            " <span class='tag'>PROJET</span>"
        } else {
            ""
        };
        engines.push_str(&format!(
            "<a href='kitten://search/{engine}' class='opt{}'>{}{}{}</a>",
            if active { " on" } else { "" },
            escape(search_engine_name(engine)),
            tag,
            if active { " ✔" } else { "" },
        ));
    }

    let toggle = |key: &str, french: &str, english: &str, value: bool| {
        format!(
            "<a href='kitten://toggle/{key}' class='opt{}'>{} {}</a>",
            if value { " on" } else { "" },
            if value { "☑" } else { "☐" },
            escape(&ui_text(language, french, english)),
        )
    };
    let toggles = format!(
        "{}<br>{}<br>{}<br>{}<br>{}",
        toggle(
            "safeview",
            "Mode lecture isolée (Safe View) par défaut",
            "Default to isolated Safe View",
            prefer_safe_view
        ),
        toggle(
            "strict",
            "Bouclier actif (blocage des traqueurs)",
            "Shields on (tracker blocking)",
            strict_tracking
        ),
        toggle(
            "restore",
            "Restaurer la session au démarrage",
            "Restore session on startup",
            restore_session
        ),
        toggle(
            "bookmarks",
            "Afficher la barre de favoris",
            "Show the bookmarks bar",
            show_bookmarks_bar
        ),
        toggle(
            "autosave",
            "Enregistrer les mots de passe (WebView2)",
            "Save passwords (WebView2)",
            password_autosave
        ),
    );

    let engine_endpoint = escape(search_endpoint(search_engine));

    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
.two{display:flex;flex-wrap:wrap;gap:10px}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>
<p class="lead">%LEAD%</p>
<section class="card"><h2>%ENGINES%</h2><div class="two">%ENGINE_LIST%</div><p class="server">%ENDPOINT%</p></section>
<section class="card"><h2>%LANGUAGE%</h2><div class="two">%LANG_LIST%</div></section>
<section class="card"><h2>%OPTIONS%</h2><div>%TOGGLES%</div></section>
<section class="card"><h2>%TOOLS%</h2><div class="two"><a class="opt" href="kitten://action/private">%PRIVATE%</a><a class="opt" href="kitten://downloads">%DOWNLOADS%</a><a class="opt" href="kitten://import">%IMPORT%</a><a class="opt" href="kitten://action/clearhistory">%CLEAR%</a></div></section>
<section class="card"><h2>%PRIVACY%</h2><p>%PRIVACY_TEXT%</p></section>
</main></body></html>"#,
        &[
            ("%TITLE%", escape(&ui_text(language, "Paramètres", "Settings"))),
            (
                "%LEAD%",
                escape(&ui_text(
                    language,
                    "Tout reste sur cet ordinateur. Aucune donnée n’est envoyée à Open Kitten.",
                    "Everything stays on this computer. No data is sent to Open Kitten.",
                )),
            ),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            (
                "%ENGINES%",
                escape(&ui_text(language, "Moteur de recherche", "Search engine")),
            ),
            ("%ENGINE_LIST%", engines),
            ("%ENDPOINT%", engine_endpoint),
            (
                "%LANGUAGE%",
                escape(&ui_text(language, "Langue", "Language")),
            ),
            ("%LANG_LIST%", languages),
            (
                "%OPTIONS%",
                escape(&ui_text(language, "Options", "Options")),
            ),
            ("%TOGGLES%", toggles),
            (
                "%TOOLS%",
                escape(&ui_text(language, "Actions", "Actions")),
            ),
            (
                "%PRIVATE%",
                escape(&ui_text(
                    language,
                    "Nouvelle fenêtre privée",
                    "New private window"
                )),
            ),
            (
                "%DOWNLOADS%",
                escape(&ui_text(language, "Téléchargements", "Downloads")),
            ),
            (
                "%IMPORT%",
                escape(&ui_text(
                    language,
                    "Importer des favoris…",
                    "Import bookmarks…"
                )),
            ),
            (
                "%CLEAR%",
                escape(&ui_text(
                    language,
                    "Effacer l’historique",
                    "Clear history"
                )),
            ),
            (
                "%PRIVACY%",
                escape(&ui_text(language, "Confidentialité", "Privacy")),
            ),
            (
                "%PRIVACY_TEXT%",
                escape(&ui_text(
                    language,
                    "Aucune télémétrie, aucun compte, aucune synchronisation distante. Le blocage des traqueurs, l’historique et les favoris sont stockés dans un fichier JSON de votre profil, et le mode lecture isolée désactive JavaScript.",
                    "No telemetry, no account, no remote sync. Tracker blocking, history and bookmarks live in a JSON file in your profile, and isolated reading disables JavaScript.",
                )),
            ),
        ],
    )
}

/// Builds the bookmarks page (`kitten://bookmarks`).
pub fn bookmarks_page(language: UiLanguage, bookmarks: &[String]) -> String {
    let title = ui_text(language, "Favoris", "Bookmarks");
    let mut rows = String::new();
    for bookmark in bookmarks {
        rows.push_str(&format!(
            "<div class='row'><a class='title' href='{}'>{}</a></div>",
            escape(bookmark),
            escape(bookmark),
        ));
    }
    if rows.is_empty() {
        rows = format!(
            "<p class='empty'>{}</p>",
            escape(&ui_text(
                language,
                "Aucun favori. Appuyez sur Ctrl+D sur une page pour l’ajouter.",
                "No bookmarks yet. Press Ctrl+D on a page to add one."
            ))
        );
    }
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
.row{border-bottom:1px solid #242936;padding:11px 0}.title{font-size:13.5px;word-break:break-all}
.empty{color:#8d95a9}</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>%ROWS%</main></body></html>"#,
        &[
            ("%TITLE%", escape(&title)),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%ROWS%", rows),
        ],
    )
}

/// Builds the history page (`kitten://history`).
pub fn history_page(language: UiLanguage, entries: &[crate::history::HistoryEntry]) -> String {
    let mut rows = String::new();
    for entry in entries.iter().rev() {
        rows.push_str(&format!(
            "<div class='row'><div class='title'>{}</div><a class='url' href='{}'>{}</a></div>",
            escape(&entry.title),
            escape(&entry.url),
            escape(&entry.url),
        ));
    }
    if rows.is_empty() {
        rows = format!(
            "<p class='empty'>{}</p>",
            escape(&ui_text(language, "Aucun historique", "No history yet"))
        );
    }
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
input{width:100%;padding:10px 14px;border-radius:10px;border:1px solid #2f3546;background:#191c24;color:#eef0f6;font-size:13.5px;margin:14px 0}
input::placeholder{color:#6f7789}.row{border-bottom:1px solid #242936;padding:11px 0}
.title{font-weight:600;font-size:13.5px}.url{display:block;color:#8d95a9;font-size:12.5px;word-break:break-all}
.empty{color:#8d95a9}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>
<input id="q" type="text" placeholder="%PLACEHOLDER%" oninput="var v=this.value.toLowerCase();document.querySelectorAll('.row').forEach(function(r){r.style.display=r.textContent.toLowerCase().indexOf(v)>-1?'':'none'})">
%ROWS%</main></body></html>"#,
        &[
            (
                "%TITLE%",
                escape(&ui_text(language, "Historique", "History")),
            ),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            (
                "%PLACEHOLDER%",
                escape(&ui_text(
                    language,
                    "Rechercher dans l’historique",
                    "Search history",
                )),
            ),
            ("%ROWS%", rows),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaping_covers_every_metacharacter() {
        assert_eq!(html_escape("a<b>&\"c'"), "a&lt;b&gt;&amp;&quot;c&#39;");
    }

    #[test]
    fn home_page_puts_the_selected_engine_first() {
        let page = home_page(UiLanguage::French, false, "kitten", "");
        assert!(page.contains("Rechercher avec Kitten Search"));
        assert!(page.contains("https://kitten-search.aichramale.chatgpt.site/"));
        assert!(page.contains("Recherche Kitten"));
        for token in ["%TAGLINE%", "%ENDPOINT%", "%CARDS%", "%STYLE%"] {
            assert!(!page.contains(token), "unexpanded token {token}");
        }
    }

    #[test]
    fn home_page_follows_the_engine_choice() {
        let page = home_page(UiLanguage::English, true, "qwant", "");
        assert!(page.contains("Search with Qwant"));
        assert!(page.contains("https://www.qwant.com/"));
        assert!(page.contains("Private window"));
    }

    #[test]
    fn privacy_page_documents_shields_without_telemetry() {
        let page = privacy_page(UiLanguage::English);
        assert!(page.contains("Open Kitten Shields"));
        assert!(page.contains("No telemetry"));
        assert!(!page.to_lowercase().contains("c++"));
    }

    #[test]
    fn error_page_is_a_complete_document() {
        let page = error_page(UiLanguage::French, "bloqué", "https://x.example/");
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("bloqué"));
        assert!(page.contains("https://x.example/"));
    }

    #[test]
    fn settings_expose_every_real_option() {
        let page = settings_page(UiLanguage::French, "kitten", false, true, true, true, true);
        for token in [
            "kitten://lang/fr",
            "kitten://search/kitten",
            "kitten://search/brave",
            "kitten://toggle/safeview",
            "kitten://toggle/strict",
            "kitten://toggle/restore",
            "kitten://toggle/bookmarks",
            "kitten://toggle/autosave",
            "kitten://action/private",
            "kitten://downloads",
        ] {
            assert!(page.contains(token), "missing {token}");
        }
        assert!(page.contains("Aucune télémétrie"));
    }

    #[test]
    fn bookmarks_page_lists_links_or_an_empty_state() {
        let page = bookmarks_page(
            UiLanguage::French,
            &["https://example.org/?a=1&b=2".to_owned()],
        );
        assert!(page.contains("https://example.org/?a=1&amp;b=2"));
        assert!(bookmarks_page(UiLanguage::French, &[]).contains("Aucun favori"));
    }

    #[test]
    fn history_lists_newest_first_and_escapes() {
        let entries = vec![
            crate::history::HistoryEntry {
                url: "https://a.example/".to_owned(),
                title: "A".to_owned(),
                visited: "1".to_owned(),
            },
            crate::history::HistoryEntry {
                url: "https://b.example/?x=<y>".to_owned(),
                title: "B".to_owned(),
                visited: "2".to_owned(),
            },
        ];
        let page = history_page(UiLanguage::French, &entries);
        let b = page.find("b.example").unwrap();
        let a = page.find("a.example").unwrap();
        assert!(b < a, "newest entry must come first");
        assert!(page.contains("&lt;y&gt;"));
        assert!(history_page(UiLanguage::French, &[]).contains("Aucun historique"));
    }
}
