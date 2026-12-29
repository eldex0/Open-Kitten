//! Built-in pages: new tab, shields panel, settings, history, errors.
//!
//! Every page is a complete document rendered into the content view. Pages only
//! use `kitten://` links the shell understands, so they work without any remote
//! script or stylesheet.

use crate::accounts::Accounts;
use crate::localization::{ui_text, UiLanguage};
use crate::prefs::ZOOM_CHOICES;
use crate::search::{search_endpoint, search_engine_name, search_parameter, ENGINES};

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

/// Makes a search form ask the shell for a local search, so the default engine
/// works even when a custom-scheme form navigation is refused.
const SEARCH_FORM_SCRIPT: &str = r#"<script>
(function(){var f=document.querySelector('form');
if(!f||!window.__kittenPost)return;
f.addEventListener('submit',function(e){var i=f.querySelector('input[name=q]');
if(!i)return;e.preventDefault();window.__kittenPost({cmd:'search',q:i.value})})})();
</script>"#;

const PAGE_STYLE: &str = r#":root{color-scheme:dark;--bg:#0b0c1a;--surface:#19192b;--text:#fbfaff;
--muted:#c1c3d6;--border:rgba(222,219,255,.17);--purple:#9164ed;--bright:#c6b0ff;--orange:#ffb567;
--green:#a4ffdc;
--glass:linear-gradient(135deg,rgba(184,164,250,.14),rgba(207,220,247,.05) 42%,rgba(114,223,201,.09));
--edge:inset 0 1px 0 rgba(250,246,255,.24),inset 0 -1px 0 rgba(163,232,223,.09);
--shadow:0 24px 70px rgba(3,5,16,.32)}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;color:var(--text);line-height:1.5;
font-family:Geist,ui-sans-serif,system-ui,"Segoe UI",sans-serif;
background:
radial-gradient(ellipse at 87% 14%,rgba(78,196,177,.20),transparent 32rem),
radial-gradient(ellipse at 14% 0%,rgba(138,82,226,.31),transparent 44rem),
radial-gradient(ellipse at 11% 61%,rgba(107,66,192,.19),transparent 52rem),
linear-gradient(150deg,#161129,var(--bg) 42%,#101c27)}
a{color:var(--bright);text-decoration:none}a:hover{text-decoration:underline}
a:focus-visible,button:focus-visible,input:focus-visible{outline:2px solid var(--green);outline-offset:3px}
.wrap{width:min(820px,92vw);margin:0 auto;padding:40px 0 64px}
.back{color:var(--muted);font-size:13px;font-weight:650}
h1{font-size:30px;margin:14px 0 6px;letter-spacing:-.05em;
background:linear-gradient(109deg,#e1ccff 3%,#baa6ff 49%,#aaf2da 100%);
-webkit-background-clip:text;background-clip:text;color:transparent}
.lead{color:var(--muted);margin:0 0 22px;font-size:14.5px}
.card{background:var(--glass),rgba(17,18,35,.63);border:1px solid var(--border);border-radius:22px;
padding:20px 22px;margin:14px 0;box-shadow:var(--edge),var(--shadow);
-webkit-backdrop-filter:blur(22px) saturate(135%);backdrop-filter:blur(22px) saturate(135%)}
.card h2{font-size:12px;margin:0 0 10px;color:var(--bright);text-transform:uppercase;letter-spacing:.13em}
.card p{margin:0;color:var(--muted);font-size:13.5px}
.opt{display:inline-flex;align-items:center;gap:6px;margin:3px 6px 3px 0;padding:8px 14px;border-radius:999px;
background:rgba(255,255,255,.04);color:var(--text);border:1px solid var(--border);font-size:13px;
transition:border-color .2s ease,background .2s ease}
.opt:hover{border-color:rgba(198,176,255,.5);background:rgba(198,176,255,.1);text-decoration:none}
.opt.on{background:rgba(145,100,237,.2);border-color:var(--purple);color:#fff}
.tag{font-size:10px;font-weight:800;letter-spacing:.04em;color:#201733;background:var(--bright);border-radius:999px;padding:2px 7px}
.server{font-size:12px;color:var(--muted);word-break:break-all}
.row{padding:12px 0;border-bottom:1px solid rgba(222,219,255,.1)}
.row:last-child{border-bottom:0}
.hint{font-size:12px;color:rgba(193,195,214,.72)}
.new{display:flex;gap:8px;margin-top:4px}
.new input{flex:1;background:var(--bg);border:1px solid var(--border);border-radius:999px;color:#fff;
padding:10px 16px;font-size:13px;outline:0}
.new input:focus{border-color:var(--purple)}
.new button{border:0;border-radius:999px;color:#201733;font-weight:780;font-size:13px;padding:10px 18px;
cursor:pointer;background:linear-gradient(145deg,#efe5ff,#c0a7f2 65%,#a5e3d8);
box-shadow:var(--edge),0 10px 24px rgba(126,91,214,.28)}
.langs{display:flex;flex-wrap:wrap;gap:6px;justify-content:center;width:min(700px,92vw);margin-top:24px}
.langs a{font-size:12px;color:var(--muted);padding:4px 11px;border-radius:999px;border:1px solid var(--border);
background:rgba(255,255,255,.03)}
.langs a:hover{color:#fff;border-color:rgba(198,176,255,.48);text-decoration:none}
.langs a.on{color:#fff;border-color:var(--purple);background:rgba(145,100,237,.22)}"#;

/// Builds the new-tab page. The selected engine is the hero of the page.
pub fn home_page(
    language: UiLanguage,
    private_mode: bool,
    search_engine: &str,
    indexed: usize,
    recent: &[(String, String)],
) -> String {
    let provider = search_engine_name(search_engine);
    let local = search_engine == "kitten";
    let endpoint = escape(search_endpoint(search_engine));
    let prompt = ui_text(language, "Rechercher avec %1", "Search with %1").replace("%1", provider);
    let button = ui_text(language, "Rechercher", "Search");
    let tagline = if local {
        ui_text(
            language,
            "Navigateur Rust, sans télémétrie. Kitten Search tourne ici : %1 sites indexés, aucune requête ne quitte cet ordinateur.",
            "Rust browser, no telemetry. Kitten Search runs here: %1 indexed sites, no query leaves this computer.",
        )
        .replace("%1", &indexed.to_string())
    } else {
        ui_text(
            language,
            "Navigateur Rust, sans télémétrie. Recherche propulsée par %1.",
            "Rust browser, no telemetry. Search powered by %1.",
        )
        .replace("%1", provider)
    };
    let mode = if private_mode {
        ui_text(language, "Fenêtre privée", "Private window")
    } else {
        ui_text(language, "Navigation protégée", "Protected browsing")
    };
    let kitten_description = if local {
        ui_text(language, "Moteur local, %1 sites", "Local engine, %1 sites")
            .replace("%1", &indexed.to_string())
    } else {
        ui_text(language, "Moteur du projet", "Project engine").to_owned()
    };
    let links = [
        (
            endpoint.clone(),
            ui_text(language, "Recherche Kitten", "Kitten Search"),
            kitten_description,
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
            "kitten://index".to_owned(),
            ui_text(language, "Index local", "Local index"),
            ui_text(
                language,
                "Ce que le moteur connaît",
                "What the engine knows",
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
        (
            "kitten://accounts".to_owned(),
            ui_text(language, "Comptes", "Accounts"),
            ui_text(language, "Profils locaux", "Local profiles"),
        ),
    ];
    let mut languages = String::new();
    for candidate in crate::localization::SUPPORTED_LANGUAGES {
        languages.push_str(&format!(
            "<a class='{}' href='kitten://lang/{}' title='{}'>{}</a>",
            if candidate == language { "on" } else { "" },
            crate::localization::language_code(candidate),
            escape(crate::localization::language_name(candidate)),
            escape(crate::localization::language_name(candidate)),
        ));
    }

    let mut recents = String::new();
    for (title, url) in recent.iter().take(6) {
        recents.push_str(&format!(
            "<a class='recent' href='{}' title='{}'>{}</a>",
            escape(url),
            escape(url),
            escape(title),
        ));
    }
    let recent_block = if recents.is_empty() || private_mode {
        String::new()
    } else {
        format!(
            "<div class='recent-wrap'><span class='recent-title'>{}</span><div class='recent-list'>{}</div></div>",
            escape(&ui_text(language, "Récemment", "Recent")),
            recents,
        )
    };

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
:root{color-scheme:dark;--bg:#0b0c1a;--text:#fbfaff;--muted:#c1c3d6;--border:rgba(222,219,255,.17);
--purple:#9164ed;--bright:#c6b0ff;--orange:#ffb567;--green:#a4ffdc;
--glass:linear-gradient(135deg,rgba(184,164,250,.14),rgba(207,220,247,.05) 42%,rgba(114,223,201,.09));
--edge:inset 0 1px 0 rgba(250,246,255,.24),inset 0 -1px 0 rgba(163,232,223,.09);
--shadow:0 24px 70px rgba(3,5,16,.32)}
*{box-sizing:border-box}
body{margin:0;min-height:100vh;color:var(--text);overflow:auto;line-height:1.5;
font-family:Geist,ui-sans-serif,system-ui,"Segoe UI",sans-serif;
background:
radial-gradient(ellipse at 87% 14%,rgba(78,196,177,.20),transparent 32rem),
radial-gradient(ellipse at 14% 0%,rgba(138,82,226,.31),transparent 44rem),
radial-gradient(ellipse at 11% 61%,rgba(107,66,192,.19),transparent 52rem),
linear-gradient(150deg,#161129,var(--bg) 42%,#101c27)}
.page{position:relative;min-height:100vh;display:flex;flex-direction:column;align-items:center;padding:11vh 6vw 4vh}
h1{font-size:38px;letter-spacing:-.06em;margin:0;font-weight:780;
background:linear-gradient(109deg,#e1ccff 3%,#baa6ff 49%,#aaf2da 100%);
-webkit-background-clip:text;background-clip:text;color:transparent}
.sub{margin:8px 0 30px;color:var(--muted);font-size:14px;text-align:center;max-width:660px}
form{width:min(700px,92vw);display:flex;gap:8px;border:1px solid var(--border);border-radius:999px;
padding:6px;background:var(--glass),rgba(17,18,35,.63);box-shadow:var(--edge),var(--shadow);
-webkit-backdrop-filter:blur(22px) saturate(135%);backdrop-filter:blur(22px) saturate(135%)}
form:focus-within{border-color:var(--purple);box-shadow:0 0 0 3px rgba(145,100,237,.2),var(--edge),var(--shadow)}
input{flex:1;background:transparent;border:0;outline:0;color:#fff;font-size:16px;padding:12px 18px}
input::placeholder{color:var(--muted)}
button{border:0;border-radius:999px;color:#201733;font-weight:780;font-size:14px;padding:12px 22px;
cursor:pointer;background:linear-gradient(145deg,#efe5ff,#c0a7f2 65%,#a5e3d8);
box-shadow:var(--edge),0 10px 24px rgba(126,91,214,.28);transition:transform .2s ease}
button:hover{transform:translateY(-1px)}
.grid{display:grid;grid-template-columns:repeat(3,minmax(150px,1fr));gap:12px;width:min(700px,92vw);margin-top:28px}
.tile{display:flex;flex-direction:column;gap:3px;padding:15px 17px;border-radius:18px;
background:rgba(25,25,43,.55);border:1px solid var(--border);color:var(--text);font-size:13.5px;
box-shadow:inset 0 1px 0 rgba(250,246,255,.06);
transition:transform .25s ease,border-color .25s ease,background .25s ease}
.tile:hover{border-color:rgba(198,176,255,.48);background:rgba(35,35,56,.75);text-decoration:none;
transform:translateY(-2px)}
.tile strong{font-weight:680}
.tile span{color:var(--muted);font-size:12px}
.note{width:min(700px,92vw);margin-top:auto;padding-top:34px;color:rgba(193,195,214,.72);
font-size:12px;text-align:center}
.note b{color:var(--bright);font-weight:650}
.recent-wrap{width:min(700px,92vw);margin-top:18px;display:flex;gap:10px;align-items:baseline;flex-wrap:wrap}
.recent-title{font-size:11px;letter-spacing:.13em;text-transform:uppercase;color:rgba(193,195,214,.7);
width:100%}
.recent{font-size:12px;color:var(--bright);background:rgba(145,100,237,.12);border:1px solid var(--border);
border-radius:999px;padding:5px 12px;max-width:220px;overflow:hidden;text-overflow:ellipsis;
white-space:nowrap}
.recent:hover{border-color:var(--purple);text-decoration:none}
.langs{display:flex;flex-wrap:wrap;gap:6px;justify-content:center;width:min(700px,92vw);margin-top:24px}
.langs a{font-size:12px;color:var(--muted);padding:4px 11px;border-radius:999px;
border:1px solid var(--border);background:rgba(255,255,255,.03)}
.langs a:hover{color:#fff;border-color:rgba(198,176,255,.48);text-decoration:none}
.langs a.on{color:#fff;border-color:var(--purple);background:rgba(145,100,237,.22)}
@media(max-width:640px){.grid{grid-template-columns:1fr 1fr}h1{font-size:30px}}
</style></head><body><main class="page">
<h1>Open Kitten</h1>
<p class="sub">%TAGLINE%</p>
<form action="%ENDPOINT%" method="get"><input name="%PARAMETER%" autofocus autocomplete="off" placeholder="%PROMPT%"><button type="submit">%BUTTON%</button></form>
<div class="grid">%CARDS%</div>
%RECENT%
<div class="langs">%LANGUAGES%</div>
<p class="note">%CARD% · %MODE% · Rust + WebView2</p>
%FORM%
</main></body></html>"#,
        &[
            ("%TAGLINE%", escape(&tagline)),
            ("%ENDPOINT%", endpoint),
            ("%PROMPT%", escape(&prompt)),
            ("%BUTTON%", escape(&button)),
            ("%CARDS%", cards),
            ("%RECENT%", recent_block),
            ("%LANGUAGES%", languages),
            ("%CARD%", escape(&private_card)),
            ("%MODE%", escape(&mode)),
            ("%PARAMETER%", search_parameter(search_engine).to_owned()),
            ("%FORM%", if local { SEARCH_FORM_SCRIPT.to_owned() } else { String::new() }),
        ],
    )
}

/// Builds the browser's About page with the shared internal theme.
pub fn about_page(language: UiLanguage) -> String {
    let text = |french, english| escape(&ui_text(language, french, english));
    template(
        r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>%TITLE%</title><style>%STYLE%
.about{animation:about-in 180ms ease-out both}
.about .tag{display:inline-block;font-size:12px;padding:4px 10px}
.about h1{font-size:clamp(34px,6vw,58px);letter-spacing:-.05em}
.about .card h2{color:var(--bright);font-size:15px;letter-spacing:normal;text-transform:none}
@keyframes about-in{from{opacity:.65;transform:translateY(6px)}to{opacity:1;transform:none}}
@media(prefers-reduced-motion:reduce){.about{animation:none}}
</style><main class="wrap about"><a class="back" href="kitten://home">← Open Kitten</a>
<h1>Open Kitten</h1><p><span class="tag">%VERSION%</span></p><p class="lead">%LEAD%</p>
<section class="card"><h2>%NEXT%</h2><p>%ROADMAP%</p></section>
<section class="card"><h2>Kitten Search</h2><p>%SEARCH%</p>
<p><a class="opt" href="kitten://settings">%SETTINGS%</a></p></section>
</main>"#,
        &[
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%TITLE%", text("À propos d’Open Kitten", "About Open Kitten")),
            ("%VERSION%", escape(env!("CARGO_PKG_VERSION"))),
            ("%LEAD%", text(
                "Un navigateur Windows écrit en Rust, sans télémétrie ni synchronisation distante. Les profils et leurs données restent sur cet ordinateur.",
                "A Windows browser written in Rust, with no telemetry or remote sync. Profiles and their data stay on this computer.",
            )),
            ("%NEXT%", text("Kitten Search 2.0 est en préparation", "Kitten Search 2.0 is in development")),
            ("%ROADMAP%", text(
                "La prochaine version de notre moteur de recherche local est en cours de développement.",
                "The next version of our local search engine is in development.",
            )),
            ("%SEARCH%", text(
                "Kitten Search est le moteur local par défaut. Si tu choisis un moteur externe, celui-ci reçoit les recherches que tu lui adresses.",
                "Kitten Search is the default local engine. If you choose an external provider, it receives the searches you send to it.",
            )),
            ("%SETTINGS%", text("Choisir un moteur de recherche", "Choose a search engine")),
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
            ui_text(language, "Filtres publicitaires et traqueurs", "Ad and tracker filters"),
            ui_text(
                language,
                "Une liste de filtres embarquée (syntaxe Adblock Plus : hôtes, exceptions, options $third-party, $domain et types de ressource) bloque les publicités et les traqueurs connus avant qu’ils ne quittent le navigateur. Le compteur de la barre d’outils est propre à chaque onglet.",
                "A bundled filter list (Adblock Plus syntax: hosts, exceptions, $third-party, $domain and resource-type options) blocks known ads and trackers before they leave the browser. The toolbar counter is per tab.",
            ),
        ),
        (
            ui_text(language, "Masquage d’éléments", "Element hiding"),
            ui_text(
                language,
                "Les règles de masquage (##sélecteur) cachent dans la page les blocs publicitaires restants ; une exception #@# garde l’élément visible.",
                "Element-hiding rules (##selector) hide the remaining ad blocks in the page; a #@# exception keeps the element visible.",
            ),
        ),
        (
            ui_text(language, "Bouclier par site", "Shields per site"),
            ui_text(
                language,
                "Le bouton bouclier de la barre d’outils agit sur le site affiché : un clic coupe ou rallume le bouclier pour ce site seulement, et son état est mémorisé. Le réglage des paramètres coupe le bouclier pour tous les sites.",
                "The toolbar shield button acts on the site you are viewing: one click turns shields off or on for that site only, and the state is remembered. The setting switch turns shields off for every site.",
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

/// Builds the HTTPS-Only warning page: the HTTPS load failed, and the user may
/// continue to the plain HTTP version for this session.
pub fn https_warning_page(language: UiLanguage, https_url: &str) -> String {
    let title = ui_text(language, "Connexion HTTPS impossible", "HTTPS connection failed");
    let lead = ui_text(
        language,
        "Le mode HTTPS-Only a remplacé l’adresse HTTP par HTTPS, mais le site n’a pas répondu en HTTPS.",
        "HTTPS-Only replaced the HTTP address with HTTPS, but the site did not answer over HTTPS.",
    );
    let detail = ui_text(
        language,
        "Vous pouvez réessayer, ou continuer vers la version HTTP non chiffrée pour cette session seulement.",
        "You can try again, or continue to the unencrypted HTTP version for this session only.",
    );
    let insecure = https_url
        .strip_prefix("https://")
        .map_or_else(|| https_url.to_owned(), |rest| format!("http://{rest}"));
    let continue_url = format!(
        "kitten://allowhttp/{}",
        crate::search::percent_encode(&insecure)
    );
    let actions = format!(
        "<a class='opt on' href='{}'>{}</a><a class='opt' href='{}'>{}</a><a class='opt' href='kitten://home'>{}</a>",
        escape(&continue_url),
        escape(&ui_text(language, "Continuer vers HTTP", "Continue to HTTP")),
        escape(https_url),
        escape(&ui_text(language, "Réessayer en HTTPS", "Try HTTPS again")),
        escape(&ui_text(language, "Retour à l’accueil", "Back to home")),
    );
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%</style></head>
<body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1><p class="lead">%LEAD%</p><section class="card"><p>%DETAIL%</p><p><code>%URL%</code></p><p class="actions">%ACTIONS%</p></section></main></body></html>"#,
        &[
            ("%TITLE%", escape(&title)),
            ("%LEAD%", escape(&lead)),
            ("%DETAIL%", escape(&detail)),
            ("%URL%", escape(https_url)),
            ("%ACTIONS%", actions),
            ("%STYLE%", PAGE_STYLE.to_owned()),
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
<p class="lead">%HINT%</p><section class="card"><h2>%MESSAGE%</h2><p class="server">%URL%</p>
<div class="retry"><a class="opt" href="%URL%">%RETRY%</a><a class="opt" href="kitten://home">%HOME%</a></div></section></main></body></html>"#,
        &[
            ("%TITLE%", escape(&title)),
            ("%HINT%", escape(&hint)),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%MESSAGE%", escape(message)),
            ("%URL%", escape(url)),
            (
                "%RETRY%",
                escape(&ui_text(language, "Réessayer", "Try again")),
            ),
            (
                "%HOME%",
                escape(&ui_text(language, "Retour à l’accueil", "Back to home")),
            ),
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
    https_only: bool,
    restore_session: bool,
    show_bookmarks_bar: bool,
    vertical_tabs: bool,
    password_autosave: bool,
    account: &str,
    default_zoom: f64,
    profile_dir: &str,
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
    for engine in ENGINES {
        let active = engine == search_engine;
        let tag = if engine == "kitten" {
            " <span class='tag'>LOCAL</span>"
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
        "{}<br>{}<br>{}<br>{}<br>{}<br>{}<br>{}",
        toggle(
            "safeview",
            "Mode lecture isolée (Safe View) par défaut",
            "Default to isolated Safe View",
            prefer_safe_view
        ),
        toggle(
            "strict",
            "Bouclier actif sur tous les sites",
            "Shields on for every site",
            strict_tracking
        ),
        toggle(
            "https",
            "Forcer HTTPS (HTTPS-Only)",
            "Force HTTPS (HTTPS-Only)",
            https_only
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
            "vertical",
            "Onglets verticaux (barre latérale)",
            "Vertical tabs (sidebar)",
            vertical_tabs
        ),
        toggle(
            "autosave",
            "Enregistrer les mots de passe (WebView2)",
            "Save passwords (WebView2)",
            password_autosave
        ),
    );

    let engine_endpoint = escape(search_endpoint(search_engine));

    let shortcuts: [(&str, &str, &str); 15] = [
        ("Ctrl+T", "Nouvel onglet", "New tab"),
        ("Ctrl+W", "Fermer l’onglet", "Close tab"),
        ("Ctrl+Maj+T", "Rouvrir l’onglet fermé", "Reopen closed tab"),
        ("Ctrl+Tab", "Onglet suivant", "Next tab"),
        ("Ctrl+1…9", "Aller à l’onglet", "Go to tab"),
        ("Ctrl+L", "Barre d’adresse", "Address bar"),
        ("Ctrl+F", "Rechercher dans la page", "Find in page"),
        ("Ctrl+D", "Ajouter aux favoris", "Bookmark page"),
        ("Ctrl+H", "Historique", "History"),
        ("Ctrl+J", "Téléchargements", "Downloads"),
        ("Ctrl+E", "Mode lecture isolée", "Isolated reading"),
        ("Ctrl+Maj+B", "Barre de favoris", "Bookmarks bar"),
        ("Ctrl+,", "Paramètres", "Settings"),
        ("F5", "Actualiser", "Reload"),
        ("F12", "Outils de développement", "Developer tools"),
    ];
    let mut key_rows = String::new();
    for (keys, french, english) in shortcuts {
        key_rows.push_str(&format!(
            "<div class='key'><kbd>{}</kbd><span>{}</span></div>",
            escape(keys),
            escape(&ui_text(language, french, english)),
        ));
    }

    let mut zooms = String::new();
    for choice in ZOOM_CHOICES {
        let percent = (choice * 100.0).round() as i64;
        let active = (choice - default_zoom).abs() < 0.001;
        zooms.push_str(&format!(
            "<a href='kitten://zoom/{percent}' class='opt{}'>{}%{}</a>",
            if active { " on" } else { "" },
            percent,
            if active { " ✔" } else { "" },
        ));
    }

    let account_text = ui_text(
        language,
        "Compte actif : %1. Chaque compte garde son historique, ses favoris, sa session et son index de recherche dans son propre dossier local.",
        "Active account: %1. Every account keeps its history, bookmarks, session and search index in its own local folder.",
    )
    .replace("%1", account);

    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
.two{display:flex;flex-wrap:wrap;gap:10px}
.keys{display:grid;grid-template-columns:1fr 1fr;gap:7px 22px;font-size:13px}
.key{display:flex;align-items:center;gap:10px;color:#aeb5c6}
.key kbd{min-width:78px;text-align:center;background:#12141b;border:1px solid #2f3546;border-bottom-width:2px;border-radius:6px;padding:2px 7px;font-family:inherit;font-size:11.5px;color:#dfe3ec}
.wrap{animation:settings-in 180ms ease-out both}
@keyframes settings-in{from{opacity:.65;transform:translateY(6px)}to{opacity:1;transform:none}}
@media(prefers-reduced-motion:reduce){.wrap{animation:none}}
@media(max-width:620px){.keys{grid-template-columns:1fr}}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>
<p class="lead">%LEAD%</p>
<section class="card"><h2>%ENGINES%</h2><div class="two">%ENGINE_LIST%</div><p class="server">%ENDPOINT%</p></section>
<section class="card"><h2>%LANGUAGE%</h2><div class="two">%LANG_LIST%</div></section>
<section class="card"><h2>%ZOOM%</h2><div class="two">%ZOOM_LIST%</div></section>
<section class="card"><h2>%ACCOUNTS%</h2><p>%ACCOUNT_TEXT%</p><div class="two"><a class="opt" href="kitten://accounts">%MANAGE_ACCOUNTS%</a></div></section>
        <section class="card"><h2>%OPTIONS%</h2><div>%TOGGLES%</div></section>
<section class="card"><h2>%SHORTCUTS%</h2><div class="keys">%KEY_LIST%</div></section>
<section class="card"><h2>%TOOLS%</h2><div class="two"><a class="opt" href="kitten://action/private">%PRIVATE%</a><a class="opt" href="kitten://downloads">%DOWNLOADS%</a><a class="opt" href="kitten://import">%IMPORT%</a><a class="opt" href="kitten://permissions">%PERMISSIONS%</a><a class="opt" href="kitten://action/clearhistory">%CLEAR%</a></div></section>
        <section class="card"><h2>%DATA%</h2><p class="server">%PROFILE_DIR%</p>
<div class="two"><a class="opt" href="kitten://action/opendata">%OPEN_DATA%</a><a class="opt" href="kitten://action/resetprefs">%RESET_PREFS%</a></div></section>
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
                "%ZOOM%",
                escape(&ui_text(
                    language,
                    "Zoom par défaut",
                    "Default zoom"
                )),
            ),
            ("%ZOOM_LIST%", zooms),
            (
                "%ACCOUNTS%",
                escape(&ui_text(language, "Comptes", "Accounts")),
            ),
            ("%ACCOUNT_TEXT%", escape(&account_text)),
            (
                "%MANAGE_ACCOUNTS%",
                escape(&ui_text(
                    language,
                    "Gérer les comptes",
                    "Manage accounts"
                )),
            ),
            (
                "%OPTIONS%",
                escape(&ui_text(language, "Options", "Options")),
            ),
            ("%TOGGLES%", toggles),
            (
                "%SHORTCUTS%",
                escape(&ui_text(language, "Raccourcis clavier", "Keyboard shortcuts")),
            ),
            ("%KEY_LIST%", key_rows),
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
                "%PERMISSIONS%",
                escape(&ui_text(
                    language,
                    "Permissions des sites",
                    "Site permissions"
                )),
            ),
            (
                "%DATA%",
                escape(&ui_text(language, "Données du profil", "Profile data")),
            ),
            ("%PROFILE_DIR%", escape(profile_dir)),
            (
                "%OPEN_DATA%",
                escape(&ui_text(
                    language,
                    "Ouvrir le dossier",
                    "Open the folder"
                )),
            ),
            (
                "%RESET_PREFS%",
                escape(&ui_text(
                    language,
                    "Réinitialiser les réglages",
                    "Reset settings"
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

/// Builds the accounts page (`kitten://accounts`). Creating, switching and
/// deleting accounts goes through the shell, which restarts on the new profile.
pub fn accounts_page(language: UiLanguage, accounts: &Accounts) -> String {
    let title = ui_text(language, "Comptes", "Accounts");
    let lead = ui_text(
        language,
        "Chaque compte a son propre dossier de profil : historique, favoris, session, réglages et index de recherche. Rien n’est synchronisé, rien n’est envoyé.",
        "Every account has its own profile folder: history, bookmarks, session, settings and search index. Nothing is synced, nothing is uploaded.",
    );
    let active = accounts.active_account();
    let mut rows = String::new();
    for account in &accounts.accounts {
        let current = account.id == active.id;
        let badge = if current {
            format!(
                " <span class='tag'>{}</span>",
                escape(&ui_text(language, "Actif", "Active"))
            )
        } else {
            String::new()
        };
        let action = if current {
            format!(
                "<span class='hint'>{}</span>",
                escape(&ui_text(language, "Compte utilisé", "In use"))
            )
        } else {
            format!(
                "<a class='opt' href='kitten://account/{}'>{}</a>",
                escape(&account.id),
                escape(&ui_text(language, "Ouvrir", "Open"))
            )
        };
        let delete = if current || accounts.accounts.len() <= 1 {
            String::new()
        } else {
            format!(
                "<a class='opt' href='kitten://account/delete/{}'>{}</a>",
                escape(&account.id),
                escape(&ui_text(language, "Supprimer", "Delete"))
            )
        };
        rows.push_str(&format!(
            "<div class='row'><div><strong>{}</strong>{}</div><div class='two'>{}{}</div></div>",
            escape(&account.name),
            badge,
            action,
            delete,
        ));
    }
    let form = format!(
        r#"<form id="new-account" class="new"><input id="account-name" maxlength="40" autocomplete="off" placeholder="{}"><button type="submit">{}</button></form>
<script>(function(){{var f=document.getElementById('new-account');if(!f)return;
f.addEventListener('submit',function(e){{e.preventDefault();var i=document.getElementById('account-name');
if(!i||!window.chrome||!window.chrome.webview)return;
window.__kittenPost?.({{cmd:'account',action:'create',name:i.value}});}});}})();</script>"#,
        escape(&ui_text(language, "Nom du compte", "Account name")),
        escape(&ui_text(language, "Créer", "Create")),
    );
    let limit = if accounts.accounts.len() >= crate::accounts::MAX_ACCOUNTS {
        ui_text(
            language,
            "Limite atteinte : %1 comptes au maximum.",
            "Limit reached: at most %1 accounts.",
        )
        .replace("%1", &crate::accounts::MAX_ACCOUNTS.to_string())
    } else {
        ui_text(
            language,
            "Le nouveau compte s’ouvre immédiatement ; vous pouvez revenir à l’autre compte depuis cette page.",
            "The new account opens right away; you can switch back from this page.",
        )
    };
    template(
        r#"<!doctype html><html lang="%LANG%"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%</style></head>
<body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1><p class="lead">%LEAD%</p>
<section class="card"><h2>%LIST%</h2>%ROWS%</section>
<section class="card"><h2>%NEW%</h2>%FORM%<p class="hint">%LIMIT%</p></section></main></body></html>"#,
        &[
            ("%TITLE%", escape(&title)),
            ("%LEAD%", escape(&lead)),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            (
                "%LANG%",
                crate::localization::language_code(language).to_owned(),
            ),
            (
                "%LIST%",
                escape(&ui_text(language, "Comptes locaux", "Local accounts")),
            ),
            ("%ROWS%", rows),
            (
                "%NEW%",
                escape(&ui_text(language, "Nouveau compte", "New account")),
            ),
            ("%FORM%", form),
            ("%LIMIT%", escape(&limit)),
        ],
    )
}

/// Builds the bookmarks page (`kitten://bookmarks`).
pub fn bookmarks_page(language: UiLanguage, bookmarks: &[String]) -> String {
    let title = ui_text(language, "Favoris", "Bookmarks");
    let mut rows = String::new();
    for (index, bookmark) in bookmarks.iter().enumerate() {
        rows.push_str(&format!(
            "<div class='row'><a class='title' href='{}'>{}</a>\
             <a class='del' href='kitten://bookmark/remove/{}' title='{}'>✕</a></div>",
            escape(bookmark),
            escape(bookmark),
            index,
            escape(&ui_text(
                language,
                "Retirer ce favori",
                "Remove this bookmark"
            )),
        ));
    }
    let count = if bookmarks.len() == 1 {
        ui_text(language, "1 favori", "1 bookmark")
    } else {
        ui_text(language, "%1 favoris", "%1 bookmarks").replace("%1", &bookmarks.len().to_string())
    };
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
    rows.push_str(&format!(
        "<p class='import-link'><a href='kitten://import'>{}</a></p>",
        escape(&ui_text(
            language,
            "Importer des favoris depuis un fichier…",
            "Import bookmarks from a file…"
        )),
    ));
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
.row{display:flex;align-items:center;gap:10px;border-bottom:1px solid #242936;padding:11px 0}
.title{font-size:13.5px;word-break:break-all;flex:1}.del{color:#7f879b;font-size:12px;padding:2px 7px;border-radius:6px;flex:none}
.del:hover{background:#2a1d22;color:#ff8a75;text-decoration:none}.count{color:#8d95a9;font-size:12px;margin:8px 0 0}
.import-link{margin:18px 0 0;font-size:12.5px}
.empty{color:#8d95a9}</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1><p class="count">%COUNT%</p>%ROWS%</main></body></html>"#,
        &[
            ("%TITLE%", escape(&title)),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%ROWS%", rows),
            ("%COUNT%", escape(&count)),
        ],
    )
}

/// Builds the history page (`kitten://history`).
pub fn history_page(language: UiLanguage, entries: &[crate::history::HistoryEntry]) -> String {
    let mut rows = String::new();
    let mut current_day = String::new();
    for (position, entry) in entries.iter().enumerate().rev() {
        let raw_day = crate::history::format_day(&entry.visited);
        if !raw_day.is_empty() && raw_day != current_day {
            rows.push_str(&format!("<div class='dayhead'>{}</div>", escape(&raw_day)));
            current_day = raw_day.clone();
        }
        rows.push_str(&format!(
            "<div class='row'><div class='text'><div class='title'>{}</div>\
             <a class='url' href='{}'>{}</a></div>\
             <a class='del' href='kitten://history/delete/{}' title='{}'>✕</a></div>",
            escape(&entry.title),
            escape(&entry.url),
            escape(&entry.url),
            position,
            escape(&ui_text(
                language,
                "Supprimer cette visite",
                "Delete this visit"
            )),
        ));
    }
    let count = if entries.len() == 1 {
        ui_text(language, "1 page visitée", "1 visited page")
    } else {
        ui_text(language, "%1 pages visitées", "%1 visited pages")
            .replace("%1", &entries.len().to_string())
    };
    if rows.is_empty() {
        rows = format!(
            "<p class='empty'>{}</p>",
            escape(&ui_text(language, "Aucun historique", "No history yet"))
        );
    }
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
input{width:100%;padding:10px 14px;border-radius:10px;border:1px solid #2f3546;background:#191c24;color:#eef0f6;font-size:13.5px;margin:14px 0}
input::placeholder{color:#6f7789}.row{display:flex;align-items:center;gap:10px;border-bottom:1px solid #242936;padding:11px 0}
.text{flex:1;min-width:0}.title{font-weight:600;font-size:13.5px}.url{display:block;color:#8d95a9;font-size:12.5px;word-break:break-all}
.del{color:#7f879b;font-size:12px;padding:2px 7px;border-radius:6px;flex:none}
.del:hover{background:#2a1d22;color:#ff8a75;text-decoration:none}
.count{color:#8d95a9;font-size:12px;margin:0 0 6px}.empty{color:#8d95a9}
.dayhead{margin-top:18px;padding-bottom:4px;color:#8f97ab;font-size:11px;letter-spacing:.6px;text-transform:uppercase}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>
<input id="q" type="text" placeholder="%PLACEHOLDER%" oninput="var v=this.value.toLowerCase();document.querySelectorAll('.row').forEach(function(r){r.style.display=r.textContent.toLowerCase().indexOf(v)>-1?'':'none'})">
<p class="count">%COUNT% · <a href="kitten://history/clear">%CLEAR%</a></p>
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
            ("%COUNT%", escape(&count)),
            (
                "%CLEAR%",
                escape(&ui_text(language, "Tout effacer", "Clear all")),
            ),
            ("%ROWS%", rows),
        ],
    )
}

/// Builds the site-permissions page (`kitten://permissions`): every remembered
/// answer with a revoke link, so the memory stays visible and reversible.
pub fn permissions_page(
    language: UiLanguage,
    permissions: &crate::permissions::Permissions,
) -> String {
    let mut rows = String::new();
    for (index, entry) in permissions.entries.iter().enumerate() {
        let decision = if entry.allowed {
            format!(
                "<span class='tag'>{}</span>",
                escape(&ui_text(language, "Autorisé", "Allowed"))
            )
        } else {
            format!(
                "<span class='tag denied'>{}</span>",
                escape(&ui_text(language, "Refusé", "Denied"))
            )
        };
        rows.push_str(&format!(
            "<div class='row'><div class='text'><div class='title'>{origin}</div>\
             <div class='url'>{permission}</div></div>{decision}\
             <a class='del' href='kitten://permissions/revoke/{index}' title='{revoke}'>✕</a></div>",
            origin = escape(&entry.origin),
            permission = escape(&crate::permissions::permission_label(&entry.permission, language)),
            decision = decision,
            revoke = escape(&ui_text(language, "Oublier ce choix", "Forget this choice")),
        ));
    }
    if rows.is_empty() {
        rows = format!(
            "<p class='empty'>{}</p>",
            escape(&ui_text(
                language,
                "Aucune permission mémorisée : chaque demande affiche encore une boîte de dialogue.",
                "No remembered permission: every request still shows a dialog."
            ))
        );
    }
    let note = ui_text(
        language,
        "Les choix sont enregistrés dans le profil local. Révoquer une ligne force la prochaine demande à poser la question à nouveau.",
        "Choices are stored in the local profile. Revoking a row makes the next request ask again.",
    );
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
.row{display:flex;align-items:center;gap:10px;border-bottom:1px solid #242936;padding:11px 0}
.text{flex:1;min-width:0}.title{font-size:13.5px;font-weight:600}.url{color:#8d95a9;font-size:12px}
.tag.denied{background:#5a2a2a;color:#ffd9cf}.del{color:#7f879b;font-size:12px;padding:2px 7px;border-radius:6px;flex:none}
.del:hover{background:#2a1d22;color:#ff8a75;text-decoration:none}.empty{color:#8d95a9}
.note{margin-top:20px;color:#7d8494;font-size:12px}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>
%ROWS%<p class="note">%NOTE%</p></main></body></html>"#,
        &[
            (
                "%TITLE%",
                escape(&ui_text(
                    language,
                    "Permissions des sites",
                    "Site permissions",
                )),
            ),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%ROWS%", rows),
            ("%NOTE%", escape(&note)),
        ],
    )
}

/// Builds the tab search page (`kitten://tabs`): every open tab, filterable,
/// with a link that switches to the existing tab instead of reloading it.
pub fn tabs_page(language: UiLanguage, tabs: &[(String, String, bool)]) -> String {
    let mut rows = String::new();
    for (index, (title, url, active)) in tabs.iter().enumerate() {
        rows.push_str(&format!(
            "<div class='row'><div class='text'><a class='title' href='kitten://tab/switch/{index}'>{title}</a>\
             {badge}<div class='url'>{url}</div></div></div>",
            title = escape(title),
            url = escape(url),
            badge = if *active {
                format!(
                    "<span class='tag'>{}</span>",
                    escape(&ui_text(language, "Actif", "Active"))
                )
            } else {
                String::new()
            },
        ));
    }
    if rows.is_empty() {
        rows = format!(
            "<p class='empty'>{}</p>",
            escape(&ui_text(language, "Aucun onglet ouvert", "No open tabs"))
        );
    }
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
input{width:100%;padding:10px 14px;border-radius:10px;border:1px solid #2f3546;background:#191c24;color:#eef0f6;font-size:13.5px;margin:14px 0}
input::placeholder{color:#6f7789}.row{display:flex;align-items:center;gap:10px;border-bottom:1px solid #242936;padding:11px 0}
.text{flex:1;min-width:0}
.title{font-size:13.5px;font-weight:600}.url{color:#8d95a9;font-size:12px;word-break:break-all;margin-top:2px}
.empty{color:#8d95a9}.tag{margin-left:8px}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a><h1>%TITLE%</h1>
<input id="q" type="text" placeholder="%PLACEHOLDER%" autofocus oninput="var v=this.value.toLowerCase();document.querySelectorAll('.row').forEach(function(r){r.style.display=r.textContent.toLowerCase().indexOf(v)>-1?'':'none'})">
%ROWS%</main></body></html>"#,
        &[
            (
                "%TITLE%",
                escape(&ui_text(language, "Onglets ouverts", "Open tabs")),
            ),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            (
                "%PLACEHOLDER%",
                escape(&ui_text(language, "Rechercher un onglet", "Search tabs")),
            ),
            ("%ROWS%", rows),
        ],
    )
}

/// Wraps the query tokens of an already escaped snippet in `<mark>`.
fn highlight(escaped: &str, tokens: &[String]) -> String {
    if tokens.is_empty() || escaped.is_empty() {
        return escaped.to_owned();
    }
    let haystack = escaped.to_ascii_lowercase();
    let mut marks: Vec<(usize, usize)> = Vec::new();
    for token in tokens {
        let needle = token.to_ascii_lowercase();
        if needle.is_empty() {
            continue;
        }
        let mut start = 0usize;
        while let Some(offset) = haystack[start..].find(&needle) {
            let begin = start + offset;
            let end = begin + needle.len();
            if !marks
                .iter()
                .any(|(left, right)| begin < *right && end > *left)
            {
                marks.push((begin, end));
            }
            start = end;
        }
    }
    if marks.is_empty() {
        return escaped.to_owned();
    }
    marks.sort_unstable();
    let mut output = String::with_capacity(escaped.len() + marks.len() * 17);
    let mut cursor = 0usize;
    for (begin, end) in marks {
        if begin < cursor || end > escaped.len() {
            continue;
        }
        output.push_str(&escaped[cursor..begin]);
        output.push_str("<mark>");
        output.push_str(&escaped[begin..end]);
        output.push_str("</mark>");
        cursor = end;
    }
    output.push_str(&escaped[cursor..]);
    output
}

/// Builds the local results page (`kitten://search?q=`).
pub fn search_page(
    language: UiLanguage,
    query: &str,
    index: &crate::local_search::Index,
    hits: &[crate::local_search::Hit],
    elapsed_ms: u128,
) -> String {
    let tokens = crate::local_search::tokenize(query);
    let mut rows = String::new();
    for (position, hit) in hits.iter().enumerate() {
        let badge = if hit.personal {
            "<span class='badge'>CONNU</span>"
        } else {
            ""
        };
        rows.push_str(&format!(
            "<article class='res'><div class='rk'>{number}</div><div><a class='rt' href='{url}'>{title}</a>{badge}\
             <div class='ru'>{host} · <span class='path'>{url}</span></div>\
             <p class='rd'>{snippet}</p></div></article>",
            number = position + 1,
            url = escape(&hit.url),
            title = escape(&hit.title),
            badge = badge,
            host = escape(&hit.host),
            snippet = highlight(&escape(&hit.snippet), &tokens),
        ));
    }
    let mut body = rows;
    if hits.is_empty() {
        let mut suggestions = String::new();
        for site in index.suggestions(8) {
            suggestions.push_str(&format!(
                "<a class='opt' href='{}'>{}</a>",
                escape(&site.url),
                escape(&site.title),
            ));
        }
        body = format!(
            "<p class='empty'>{}</p><p class='stats'>{}</p><div class='sug'>{}</div>",
            escape(&ui_text(
                language,
                "Aucun résultat local pour « %QUERY% ». L'index grandit à mesure que vous naviguez et enregistrez des favoris.",
                "No local result for \"%QUERY%\". The index grows as you browse and save bookmarks.",
            )
            .replace("%QUERY%", query)),
            escape(&ui_text(
                language,
                "Quelques sites connus :",
                "Some known sites:"
            )),
            suggestions,
        );
    }
    let page_title = if query.trim().is_empty() {
        "Kitten Search".to_owned()
    } else {
        format!("{} — Kitten Search", query.trim())
    };
    let stats = format!(
        "{} · {} · {}",
        ui_text(language, "moteur local", "local engine"),
        ui_text(language, "%1 sites indexés", "%1 indexed sites")
            .replace("%1", &index.len().to_string()),
        ui_text(language, "%1 résultats en %2 ms", "%1 results in %2 ms")
            .replace("%1", &hits.len().to_string())
            .replace("%2", &elapsed_ms.to_string()),
    );
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>%PAGE_TITLE%</title><style>%STYLE%
form.q{display:flex;gap:8px;margin:16px 0 6px}
form.q input{flex:1;padding:11px 14px;border-radius:10px;border:1px solid #2f3546;background:#15171d;color:#eef0f6;font-size:14px;outline:0}
form.q input:focus{border-color:#6b6bff}
form.q button{border:0;border-radius:10px;background:#6b6bff;color:#fff;font-weight:700;padding:11px 18px;cursor:pointer}
.stats{color:#8d95a9;font-size:12.5px;margin:8px 0 18px}
.res{display:flex;gap:12px;border-bottom:1px solid #242936;padding:14px 0}
.rk{width:22px;color:#5f6779;font-size:12px;padding-top:3px;text-align:right;flex:none}
.rt{font-size:16px;font-weight:600;color:#c9cdff}
.ru{color:#8d95a9;font-size:12px;word-break:break-all;margin:2px 0 6px}
.path{color:#6f7789}
.rd{margin:0;color:#c2c8d6;font-size:13.5px}
mark{background:#3b3f7a;color:#fff;border-radius:3px;padding:0 2px}
.badge{font-size:9px;font-weight:700;letter-spacing:.4px;color:#0f1015;background:#8b93ff;border-radius:999px;padding:2px 6px;margin-left:8px;vertical-align:2px}
.empty{color:#aeb5c6;margin:18px 0 4px}
.sug{display:flex;flex-wrap:wrap;gap:8px;margin:8px 0 0}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a>
<h1>Kitten Search</h1>
<form class="q" action="kitten://search" method="get"><input name="q" value="%QUERY%" autocomplete="off" autofocus><button type="submit">%BUTTON%</button></form>
<p class="stats">%STATS%</p>
<details class="card"><summary>%SEARCH_HELP%</summary><p>%SEARCH_SYNTAX%</p></details>
%BODY%
%FORM%
</main></body></html>"#,
        &[
            ("%STYLE%", PAGE_STYLE.to_owned()),
            (
                "%BUTTON%",
                escape(&ui_text(language, "Rechercher", "Search")),
            ),
            ("%STATS%", escape(&stats)),
            ("%SEARCH_HELP%", escape(&ui_text(language, "Affiner la recherche", "Refine your search"))),
            ("%SEARCH_SYNTAX%", escape(&ui_text(
                language,
                "Utilise des guillemets pour une expression, -mot pour l’exclure, site:example.org pour un domaine ou intitle:mot pour un titre.",
                "Use quotes for phrases, -word to exclude a word, site:example.org to filter a domain, or intitle:word to filter titles.",
            ))),
            ("%PAGE_TITLE%", escape(&page_title)),
            ("%BODY%", body),
            ("%QUERY%", escape(query)),
            ("%FORM%", SEARCH_FORM_SCRIPT.to_owned()),
        ],
    )
}

/// Builds the local index page (`kitten://index`).
pub fn index_page(language: UiLanguage, index: &crate::local_search::Index) -> String {
    use crate::local_search::Origin;

    let bundled = index
        .documents()
        .iter()
        .filter(|document| document.origin == Origin::Bundled)
        .count();
    let visited = index
        .documents()
        .iter()
        .filter(|document| document.origin == Origin::Visited)
        .count();
    let bookmarked = index
        .documents()
        .iter()
        .filter(|document| document.origin == Origin::Bookmark)
        .count();
    let mut personal: Vec<&crate::local_search::Document> = index
        .documents()
        .iter()
        .filter(|document| document.origin != Origin::Bundled)
        .collect();
    personal.sort_by(|left, right| {
        right
            .visits
            .cmp(&left.visits)
            .then_with(|| left.title.cmp(&right.title))
    });
    let mut rows = String::new();
    for site in personal.iter().take(200) {
        rows.push_str(&format!(
            "<div class='row'><a class='title' href='{url}'>{title}</a><span class='meta'>{origin} · {visits}×</span><div class='url'>{url}</div></div>",
            url = escape(&site.url),
            title = escape(&site.title),
            origin = if site.origin == Origin::Bookmark {
                escape(&ui_text(language, "favori", "bookmark"))
            } else {
                escape(&ui_text(language, "visité", "visited"))
            },
            visits = site.visits,
        ));
    }
    if rows.is_empty() {
        rows = format!(
            "<p class='empty'>{}</p>",
            escape(&ui_text(
                language,
                "Rien de personnel pour l'instant : les pages visitées et les favoris apparaîtront ici.",
                "Nothing personal yet: visited pages and bookmarks will show up here.",
            ))
        );
    }
    let stats = index.stats();
    let summary = ui_text(
        language,
        "%1 sites au total : %2 fournis avec le navigateur, %3 visités, %4 favoris. Index inversé : %5 termes, %6 termes par page en moyenne.",
        "%1 sites in total: %2 shipped with the browser, %3 visited, %4 bookmarks. Inverted index: %5 terms, %6 terms per page on average.",
    )
    .replace("%1", &index.len().to_string())
    .replace("%2", &bundled.to_string())
    .replace("%3", &visited.to_string())
    .replace("%4", &bookmarked.to_string())
    .replace("%5", &stats.terms.to_string())
    .replace("%6", &format!("{:.0}", stats.average_length));
    template(
        r#"<!doctype html><html lang="fr"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>%TITLE%</title><style>%STYLE%
.row{border-bottom:1px solid #242936;padding:11px 0;position:relative}
.title{font-size:13.5px;font-weight:600}.meta{float:right;color:#7f879b;font-size:11.5px}
.url{color:#8d95a9;font-size:12px;word-break:break-all}.empty{color:#8d95a9}
</style></head><body><main class="wrap"><a class="back" href="kitten://home">← Open Kitten</a>
<h1>%TITLE%</h1><p class="lead">%SUMMARY%</p>
<p class="lead">%CATALOGUE% <a href="https://netapi.com/top-1-mln-websites/">NetAPI</a> ·
<a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a></p>%ROWS%
<p class="lead" style="margin-top:22px"><a class="opt" href="kitten://action/forgetvisits">%FORGET%</a></p>
</main></body></html>"#,
        &[
            (
                "%TITLE%",
                escape(&ui_text(language, "Index local", "Local index")),
            ),
            ("%STYLE%", PAGE_STYLE.to_owned()),
            ("%SUMMARY%", escape(&summary)),
            ("%CATALOGUE%", escape(&ui_text(
                language,
                "Catalogue hors ligne : les domaines NetAPI sont indexés par leur nom. Le texte des pages peut s’ajouter pendant ta navigation.",
                "Offline catalogue: NetAPI domains are indexed by name. Page text can be added as you browse.",
            ))),
            ("%ROWS%", rows),
            (
                "%FORGET%",
                escape(&ui_text(
                    language,
                    "Oublier les pages visitées",
                    "Forget visited pages",
                )),
            ),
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
    fn history_page_offers_deletion_and_clearing() {
        let entries = vec![crate::history::HistoryEntry {
            url: "https://a.example/".to_owned(),
            title: "A".to_owned(),
            visited: "1".to_owned(),
        }];
        let page = history_page(UiLanguage::French, &entries);
        assert!(
            page.contains("kitten://history/delete/0"),
            "per-row deletion"
        );
        assert!(page.contains("kitten://history/clear"), "clear-all link");
        assert!(page.contains("1 page visitée"), "singular count");
        assert!(history_page(UiLanguage::French, &[]).contains("Aucun historique"));
    }

    #[test]
    fn bookmarks_page_offers_removal_and_a_count() {
        let page = bookmarks_page(UiLanguage::French, &["https://a.example/".to_owned()]);
        assert!(
            page.contains("kitten://bookmark/remove/0"),
            "per-row removal"
        );
        assert!(page.contains("1 favori"), "singular count");
    }

    #[test]
    fn home_page_lists_recent_pages_but_not_in_a_private_window() {
        let recent = vec![("Exemple".to_owned(), "https://example.org/".to_owned())];
        let page = home_page(UiLanguage::French, false, "kitten", 10, &recent);
        assert!(page.contains("Récemment"));
        assert!(page.contains("https://example.org/"));
        assert!(!home_page(UiLanguage::French, true, "kitten", 10, &recent).contains("Récemment"));
    }

    #[test]
    fn permissions_page_lists_every_decision_and_a_revoke_link() {
        let mut permissions = crate::permissions::Permissions::default();
        permissions.remember("https://meet.example", "camera", true);
        permissions.remember("https://maps.example", "geolocation", false);
        let page = permissions_page(UiLanguage::French, &permissions);
        assert!(page.contains("meet.example"));
        assert!(page.contains("kitten://permissions/revoke/0"));
        assert!(page.contains("Autorisé"));
        assert!(page.contains("Refusé"));
        assert!(permissions_page(UiLanguage::French, &Default::default())
            .contains("Aucune permission mémorisée"));
    }

    #[test]
    fn tabs_page_lists_open_tabs_with_a_filter() {
        let tabs = vec![
            ("Accueil".to_owned(), "kitten://home".to_owned(), true),
            (
                "Exemple".to_owned(),
                "https://example.org/".to_owned(),
                false,
            ),
        ];
        let page = tabs_page(UiLanguage::French, &tabs);
        assert!(page.contains("kitten://tab/switch/1"));
        assert!(page.contains("Exemple"));
        assert!(page.contains("Accueil"));
        assert!(page.contains("Rechercher un onglet"));
        assert!(tabs_page(UiLanguage::French, &[]).contains("Aucun onglet"));
    }

    #[test]
    fn settings_page_lists_keyboard_shortcuts() {
        let page = settings_page(
            UiLanguage::French,
            "kitten",
            false,
            true,
            true,
            true,
            true,
            true,
            false,
            "Principal",
            1.0,
            "C:\\Users\\me\\AppData\\Local\\Open Kitten\\Default",
        );
        assert!(page.contains("Raccourcis clavier"));
        assert!(page.contains("Ctrl+Maj+T"), "reopen shortcut documented");
        assert!(page.contains("Ctrl+,"), "settings shortcut documented");
    }

    #[test]
    fn the_pages_share_the_browser_palette() {
        let page = home_page(UiLanguage::French, false, "kitten", 12, &[]);
        for colour in ["#0b0c1a", "#9164ed", "#c6b0ff", "#ffb567", "#a4ffdc"] {
            assert!(page.contains(colour), "the home page misses {colour}");
        }
        assert!(page.contains("--purple"), "the palette is named");
        assert!(!page.contains("body:before"), "the old glow layer is gone");
        let privacy = privacy_page(UiLanguage::French);
        assert!(privacy.contains("--bright"), "shared pages use the palette");
        assert!(
            privacy.contains("backdrop-filter"),
            "cards keep the glass blur"
        );
    }

    #[test]
    fn home_page_puts_the_local_engine_first() {
        let page = home_page(UiLanguage::French, false, "kitten", 62, &[]);
        assert!(page.contains("Rechercher avec Kitten Search"));
        assert!(page.contains("kitten://search"));
        assert!(page.contains("62 sites indexés"));
        assert!(page.contains("Moteur local, 62 sites"));
        assert!(page.contains("Recherche Kitten"));
        assert!(page.contains("action=\"kitten://search\""));
        for token in ["%TAGLINE%", "%ENDPOINT%", "%CARDS%", "%STYLE%"] {
            assert!(!page.contains(token), "unexpanded token {token}");
        }
    }

    #[test]
    fn home_page_follows_the_engine_choice() {
        let page = home_page(UiLanguage::English, true, "qwant", 0, &[]);
        assert!(page.contains("Search with Qwant"));
        assert!(page.contains("https://www.qwant.com/"));
        assert!(page.contains("Private window"));
        let startpage = home_page(UiLanguage::English, false, "startpage", 0, &[]);
        assert!(startpage.contains(r#"action="https://www.startpage.com/sp/search""#));
        assert!(startpage.contains(r#"name="query""#));
        assert!(!startpage.contains("window.chrome.webview.postMessage"));
    }

    #[test]
    fn about_uses_the_internal_theme_and_distinguishes_the_current_version() {
        let page = about_page(UiLanguage::French);
        assert!(page.contains("--bg:#0b0c1a"));
        assert!(page.contains(env!("CARGO_PKG_VERSION")));
        assert!(page.contains("Kitten Search 2.0 est en préparation"));
        assert!(!page.contains("Open Kitten 2.0 est en préparation"));
        assert!(page.contains("href=\"kitten://settings\""));
    }

    #[test]
    fn search_page_lists_ranked_hits_with_the_local_stats() {
        let mut index = crate::local_search::Index::bundled();
        index.record_visit("https://example.org/rust", "Mes notes Rust");
        let hits = index.search("rust", 20);
        let page = search_page(UiLanguage::French, "rust", &index, &hits, 2);
        assert!(page.contains("Kitten Search"));
        assert!(page.contains("moteur local"));
        assert!(page.contains(&format!("{} sites indexés", index.len())));
        assert!(page.contains("résultats en 2 ms"));
        assert!(page.contains("value=\"rust\""));
        assert!(page.contains("<mark>rust</mark>") || page.contains("Rust"));
        assert!(page.contains("action=\"kitten://search\""));
        assert!(!page.contains("%BODY%") && !page.contains("%QUERY%"));
    }

    #[test]
    fn search_page_without_hits_suggests_known_sites_and_escapes_the_query() {
        let index = crate::local_search::Index::bundled();
        let page = search_page(UiLanguage::French, "<script>", &index, &[], 0);
        assert!(page.contains("Aucun résultat local"));
        assert!(page.contains("&lt;script&gt;"));
        assert!(!page.contains("value=\"<script>\""));
        assert!(page.contains("wikipedia.org"));
    }

    #[test]
    fn index_page_counts_origins_and_lists_personal_sites() {
        let mut index = crate::local_search::Index::bundled();
        index.record_visit("https://mine.example/", "Mon site");
        let page = index_page(UiLanguage::French, &index);
        assert!(page.contains("Mon site"));
        assert!(page.contains("visité"));
        assert!(page.contains("sites au total"));
        assert!(page.contains("kitten://action/forgetvisits"));
    }

    #[test]
    fn privacy_page_documents_shields_without_telemetry() {
        let page = privacy_page(UiLanguage::English);
        assert!(page.contains("Open Kitten Shields"));
        assert!(page.contains("Ad and tracker filters"));
        assert!(page.contains("Shields per site"));
        assert!(page.contains("No telemetry"));
        assert!(!page.to_lowercase().contains("c++"));
    }

    #[test]
    fn https_warning_page_offers_the_plain_http_fallback_for_this_session() {
        let page = https_warning_page(UiLanguage::English, "https://old.example/page?q=1");
        assert!(page.contains("HTTPS connection failed"));
        assert!(
            page.contains("kitten://allowhttp/http%3A%2F%2Fold.example%2Fpage%3Fq%3D1"),
            "HTTP fallback link is percent-encoded"
        );
        assert!(page.contains("href='https://old.example/page?q=1'"));
        let french = https_warning_page(UiLanguage::French, "https://old.example/");
        assert!(french.contains("Continuer vers HTTP"));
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
        let page = settings_page(
            UiLanguage::French,
            "kitten",
            false,
            true,
            true,
            true,
            true,
            true,
            false,
            "Principal",
            1.0,
            "C:\\Users\\me\\AppData\\Local\\Open Kitten\\Default",
        );
        for token in [
            "kitten://lang/fr",
            "kitten://zoom/125",
            "kitten://accounts",
            "kitten://search/kitten",
            "kitten://search/brave",
            "kitten://toggle/safeview",
            "kitten://toggle/strict",
            "kitten://toggle/https",
            "kitten://toggle/vertical",
            "kitten://toggle/restore",
            "kitten://toggle/bookmarks",
            "kitten://toggle/autosave",
            "kitten://action/private",
            "kitten://downloads",
        ] {
            assert!(page.contains(token), "missing {token}");
        }
        assert!(page.contains("Aucune télémétrie"));
        assert!(page.contains("Principal"), "active account is shown");
    }

    #[test]
    fn accounts_page_lists_every_account_and_offers_creation() {
        let mut accounts = crate::accounts::Accounts::default();
        let second = accounts.create("Travail").unwrap();
        accounts.switch(&second.id);
        let page = accounts_page(UiLanguage::French, &accounts);
        assert!(page.starts_with("<!doctype html>"));
        assert!(page.contains("Principal"));
        assert!(page.contains("Travail"));
        assert!(page.contains("Compte utilisé"));
        assert!(page.contains("kitten://account/default"), "switch link");
        assert!(
            page.contains("kitten://account/delete/default"),
            "delete link"
        );
        assert!(
            page.contains("cmd:'account'"),
            "creation posts to the shell"
        );
        assert!(page.contains("Nouveau compte"));
    }

    #[test]
    fn the_home_page_offers_every_language() {
        let page = home_page(UiLanguage::French, false, "kitten", 10, &[]);
        for token in ["kitten://lang/fr", "kitten://lang/en", "kitten://lang/ja"] {
            assert!(page.contains(token), "missing {token}");
        }
        assert!(page.contains("Français"));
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
