//! Browser chrome: tabs, toolbar, shields, bookmarks bar and find bar.
//!
//! The chrome is rendered by a dedicated WebView2 view as HTML/CSS and talks to
//! Rust through `postMessage`. Layout heights live here so the host window and
//! the chrome view agree on the strip size when the bookmarks bar is toggled.

use serde_json::json;

use crate::localization::{ui_text, UiLanguage};

/// Height of the tab strip.
pub const TABS_HEIGHT: i32 = 38;
/// Height of the navigation toolbar.
pub const TOOLBAR_HEIGHT: i32 = 44;
/// Height of the bookmarks bar when it is shown.
pub const BOOKMARKS_HEIGHT: i32 = 30;
/// Width of the vertical tab sidebar.
pub const SIDEBAR_WIDTH: i32 = 232;

/// Colour ids offered for tab groups, in menu order.
pub const GROUP_COLORS: [&str; 5] = ["blue", "orange", "green", "purple", "pink"];

/// Localized label of a tab-group colour.
pub fn group_label(language: UiLanguage, color: &str) -> String {
    match color {
        "blue" => ui_text(language, "Groupe bleu", "Blue group"),
        "orange" => ui_text(language, "Groupe orange", "Orange group"),
        "green" => ui_text(language, "Groupe menthe", "Mint group"),
        "purple" => ui_text(language, "Groupe violet", "Purple group"),
        "pink" => ui_text(language, "Groupe rose", "Pink group"),
        other => other.to_owned(),
    }
}

/// Total chrome height for the current bookmarks-bar visibility.
pub fn height(show_bookmarks: bool) -> i32 {
    TABS_HEIGHT + TOOLBAR_HEIGHT + if show_bookmarks { BOOKMARKS_HEIGHT } else { 0 }
}

/// The trusted document hosted by the browser's in-window menu view.
pub fn menu_html(rows: &[(Option<usize>, &str)]) -> String {
    // Escaping '<' also prevents an account name from closing the script tag.
    let rows = serde_json::to_string(rows).expect("menu rows serialize").replace('<', "\\u003c");
    const DOCUMENT: &str = r##"<!doctype html><meta charset="utf-8"><style>
    :root{color-scheme:dark;font:13px 'Segoe UI',system-ui,sans-serif;color:#fbfaff}
    *{box-sizing:border-box}
    body{margin:0;background:#19192b}
    nav{min-height:100vh;padding:7px;background:linear-gradient(145deg,#272044,#19192b 58%,#15282e);
        border:1px solid #49425f;border-radius:12px}
    nav.enter{animation:appear 155ms ease-out both}
    @keyframes appear{from{opacity:.55;transform:translateY(-5px)}to{opacity:1;transform:none}}
    @media(prefers-reduced-motion:reduce){nav.enter{animation:none}}
    button,.header{display:flex;width:100%;padding:5px 9px;min-height:24px}
    button{align-items:center;justify-content:space-between;gap:12px;color:inherit;font:inherit;
        border:0;border-radius:7px;background:none;text-align:left;cursor:pointer}
    button:hover,button:focus-visible{background:#3a3057;color:#fff;outline:1px solid #9164ed}
    .header{color:#c6b0ff;overflow-wrap:anywhere}
    kbd{font:inherit;color:#c1c3d6;white-space:nowrap;font-size:11px}
    hr{border:0;border-top:1px solid #49425f;margin:3px 4px}
    </style><nav id="menu"></nav><script>
    const post = (action, index) => window.chrome.webview.postMessage({action,index});
    const menu = document.getElementById('menu');
    let buttons = [];
    for (const [index, label] of __ROWS__) {
      if (index === null) {
        const row = document.createElement(label ? 'div' : 'hr');
        row.className = 'header';
        row.textContent = label;
        menu.append(row);
        continue;
      }
      const button = document.createElement('button');
      const [name, shortcut] = label.split('\t');
      const span = document.createElement('span');
      span.textContent = name;
      button.append(span);
      if (shortcut) {
        const key = document.createElement('kbd');
        key.textContent = shortcut;
        button.append(key);
      }
      button.onclick = () => post('select', index);
      menu.append(button);
      buttons.push(button);
    }
    window.addEventListener('focus', () => {
      menu.classList.add('enter');
      if (document.activeElement === document.body) buttons[0]?.focus({preventScroll:true});
    });
    document.addEventListener('keydown', event => {
      if (event.key === 'Escape') { event.preventDefault(); post('close'); return; }
      const current = buttons.indexOf(document.activeElement);
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        const step = event.key === 'ArrowDown' ? 1 : -1;
        buttons[(current + step + buttons.length) % buttons.length]?.focus();
      }
    });
    post('ready');
    </script>"##;
    DOCUMENT.replace("__ROWS__", &rows)
}

/// One tab as the chrome renders it.
pub struct TabView {
    pub title: String,
    /// Full address, shown as a tooltip and used to mark secure tabs.
    pub url: String,
    pub pinned: bool,
    pub active: bool,
    /// Group colour id, empty when the tab is ungrouped.
    pub group: String,
    /// The renderer was freed to save memory; the tab reloads when selected.
    pub sleeping: bool,
}

/// Everything the chrome needs to draw itself.
pub struct ChromeState<'a> {
    pub tabs: &'a [TabView],
    pub url: &'a str,
    pub bookmarked: bool,
    pub protection: bool,
    pub blocked: u32,
    pub bookmarks: &'a [String],
    pub safe_view: bool,
    pub engine: &'a str,
    pub private: bool,
    pub maximized: bool,
    pub native_frame: bool,
    pub downloads: usize,
    /// Address-bar completions: bookmarks first, then recent history.
    pub suggestions: &'a [String],
    /// Page zoom factor; 1.0 hides the chip.
    pub zoom: f64,
    /// Tab groups that are collapsed to their chip.
    pub collapsed_groups: &'a [String],
}

/// Serializes the chrome state (the single message type the chrome receives).
pub fn state_json(state: &ChromeState<'_>) -> String {
    let tabs: Vec<serde_json::Value> = state
        .tabs
        .iter()
        .map(|tab| {
            json!({
                "title": tab.title,
                "url": tab.url,
                "pinned": tab.pinned,
                "active": tab.active,
                "group": tab.group,
                "sleeping": tab.sleeping,
            })
        })
        .collect();
    json!({
        "tabs": tabs,
        "url": state.url,
        "bookmarked": state.bookmarked,
        "protection": state.protection,
        "blocked": state.blocked,
        "bookmarks": state.bookmarks,
        "safe_view": state.safe_view,
        "engine": state.engine,
        "private": state.private,
        "maximized": state.maximized,
        "native_frame": state.native_frame,
        "downloads": state.downloads,
        "suggestions": state.suggestions,
        "zoom": state.zoom,
        "collapsed": state.collapsed_groups,
    })
    .to_string()
}

/// Every label the chrome template shows, keyed by its `%C_*%` token.
const CHROME_LABELS: [(&str, &str, &str); 18] = [
    ("%C_BACK%", "Retour", "Back"),
    ("%C_FWD%", "Suivant", "Forward"),
    ("%C_RELOAD%", "Actualiser", "Reload"),
    ("%C_HOME%", "Accueil", "Home"),
    (
        "%C_PROMPT%",
        "Rechercher avec %ENGINE% ou saisir une adresse",
        "Search with %ENGINE% or type an address",
    ),
    ("%C_STAR%", "Ajouter aux favoris", "Bookmark this page"),
    ("%C_SHIELD%", "Bouclier Open Kitten", "Open Kitten Shields"),
    ("%C_FIND%", "Rechercher dans la page", "Find in page"),
    (
        "%C_DOWNLOADS%",
        "Téléchargements (Ctrl+J)",
        "Downloads (Ctrl+J)",
    ),
    ("%C_MENU%", "Menu", "Menu"),
    ("%C_FINDTEXT%", "Rechercher dans la page", "Find in page"),
    ("%C_PREV%", "Précédent", "Previous"),
    ("%C_NEXT%", "Suivant", "Next"),
    ("%C_CLOSE%", "Fermer", "Close"),
    ("%C_SECURITY%", "Sécurité de la page", "Page security"),
    ("%C_WINMIN%", "Réduire", "Minimize"),
    ("%C_WINMAX%", "Agrandir ou restaurer", "Maximize or restore"),
    ("%C_WINCLOSE%", "Fermer la fenêtre", "Close the window"),
];

/// The chrome document, localized in `language`. `%ENGINE%` is replaced with
/// the active engine name and `%STRINGS%` with the strings the script uses.
pub fn html(private: bool, engine_name: &str, language: UiLanguage) -> String {
    html_for(private, engine_name, language, false)
}

/// The chrome document; `vertical` turns it into a left sidebar holding the
/// vertical tab list and the toolbar.
pub fn html_for(private: bool, engine_name: &str, language: UiLanguage, vertical: bool) -> String {
    const TEMPLATE: &str = r##"<!doctype html><html lang="%LANG_CODE%"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>chrome</title>
<style>
:root{--bg:#0b0c1a;--bar:#141529;--tab:#19192b;--tab-on:#232338;--text:#fbfaff;
--muted:#c1c3d6;--urlbar:#0e0f1f;--border:rgba(222,219,255,.17);--accent:#9164ed;
--accent-bright:#c6b0ff;--warn:#ffb567;--ok:#a4ffdc;
--glass:linear-gradient(135deg,rgba(184,164,250,.14),rgba(207,220,247,.05) 42%,rgba(114,223,201,.09));
--glass-edge:inset 0 1px 0 rgba(250,246,255,.24),inset 0 -1px 0 rgba(163,232,223,.09);
--shadow:0 24px 70px rgba(3,5,16,.32)}
*{box-sizing:border-box;margin:0;padding:0;font-family:Geist,ui-sans-serif,system-ui,"Segoe UI",sans-serif}
html,body{height:100%;overflow:hidden;color:var(--text);user-select:none;
background:radial-gradient(ellipse at 87% 14%,rgba(78,196,177,.20),transparent 32rem),
radial-gradient(ellipse at 14% 0%,rgba(138,82,226,.31),transparent 44rem),
radial-gradient(ellipse at 11% 61%,rgba(107,66,192,.19),transparent 52rem),
linear-gradient(150deg,#161129,var(--bg) 42%,#101c27)}
.chrome{display:flex;flex-direction:column;height:100vh}
.tabs{display:flex;align-items:center;height:38px;gap:4px;padding:0 8px;overflow-x:auto;overflow-y:hidden;
background:transparent;scrollbar-width:none;flex:1;min-width:0}
.tabs::-webkit-scrollbar{display:none}
.tab{display:flex;align-items:center;gap:7px;height:29px;padding:0 8px 0 11px;border-radius:10px;
background:rgba(25,25,43,.55);box-shadow:inset 0 1px 0 rgba(250,246,255,.06);font-size:12.5px;
cursor:default;max-width:190px;min-width:40px;color:var(--muted);flex:none;
transition:background .15s ease,color .15s ease}
.tab.active{background:var(--tab-on);color:var(--text);box-shadow:var(--glass-edge)}
.tab.drop{outline:2px dashed var(--accent);outline-offset:-2px}
.tab .dot{width:15px;height:15px;border-radius:5px;background:rgba(198,176,255,.22);color:#e6ddff;font-size:9px;
font-weight:700;display:flex;align-items:center;justify-content:center;flex:none}
.tab .t{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex:1}
.tab .x{width:17px;height:17px;border-radius:50%;text-align:center;line-height:16px;font-size:11px;flex:none;
opacity:0;transition:opacity .12s}
.tab:hover .x,.tab.active .x{opacity:1}
.tab .x:hover{background:rgba(255,255,255,.16)}
.tab.pinned{min-width:38px;max-width:38px;justify-content:center;padding:0}
.tab.pinned .t,.tab.pinned .x{display:none}
.gchip{display:flex;align-items:center;height:22px;padding:0 9px;border-radius:999px;border:0;
font-size:10.5px;font-weight:700;cursor:pointer;flex:none;color:#0b0c1a;margin:0 3px;background:var(--gc,#c1c3d6)}
.gchip.col{opacity:.65}
.g-blue{--gc:#6db3ff}.g-orange{--gc:#ffb567}.g-green{--gc:#a4ffdc}.g-purple{--gc:#c6b0ff}.g-pink{--gc:#ff9ecb}
.tab.grouped{border-left:3px solid var(--gc,#c1c3d6);padding-left:8px}
.tab.sleeping .t,.tab.sleeping .dot{opacity:.45}
.newtab{width:29px;height:29px;border-radius:999px;background:transparent;color:var(--muted);font-size:17px;
cursor:pointer;border:0;flex:none;line-height:1}
.newtab:hover{background:rgba(255,255,255,.1);color:var(--text)}
.spacer{flex:1}
.topbar{display:flex;align-items:stretch;height:38px;background:transparent;flex:none}
.dragspace{width:18px;flex:none}
.winctl{display:flex;align-items:stretch;flex:none}
.winctl[hidden]{display:none}
.wc{width:44px;background:transparent;border:0;color:var(--muted);cursor:pointer;font-size:11px;
line-height:1;display:flex;align-items:center;justify-content:center;flex:none;
font-family:"Segoe UI Symbol","Segoe UI",sans-serif}
.nav svg,.wc svg{width:17px;height:17px;fill:none;stroke:currentColor;stroke-width:1.75;
stroke-linecap:round;stroke-linejoin:round;pointer-events:none;vertical-align:middle}
.wc svg{width:14px;height:14px}
.wc:hover{background:rgba(255,255,255,.1);color:var(--text)}
.wc:active{background:rgba(255,255,255,.16)}
.wc.close:hover{background:rgba(255,181,103,.2);color:var(--warn)}
.wc.close:active{background:rgba(255,181,103,.3);color:var(--warn)}
.pill{font-size:10px;font-weight:800;letter-spacing:.04em;color:#ffdcb8;background:rgba(255,181,103,.16);
border:1px solid rgba(255,181,103,.5);border-radius:999px;padding:3px 9px;margin:0 6px 6px 0;flex:none}
.toolbar{display:flex;align-items:center;gap:2px;height:44px;padding:0 8px;
background:rgba(20,21,42,.55);border-top:1px solid rgba(222,219,255,.1);
-webkit-backdrop-filter:blur(22px) saturate(135%);backdrop-filter:blur(22px) saturate(135%)}
.nav{width:32px;height:32px;border-radius:999px;background:transparent;color:var(--text);font-size:16px;
cursor:pointer;border:0;flex:none;display:flex;align-items:center;justify-content:center;position:relative}
.nav:hover{background:rgba(255,255,255,.09)}
.nav:disabled{color:rgba(193,195,214,.35);cursor:default}
.nav.on{color:var(--accent-bright)}
.shield{position:relative}
.badge{position:absolute;top:-1px;right:-2px;min-width:15px;height:15px;border-radius:8px;
background:var(--warn);color:#1a1226;font-size:9px;font-weight:800;line-height:15px;text-align:center;padding:0 3px}
.shield .badge{position:absolute}
.shield.off{color:rgba(193,195,214,.4)}
.urlbar{flex:1;display:flex;align-items:center;gap:4px;height:34px;background:rgba(14,15,31,.72);
border:1px solid var(--border);border-radius:999px;padding:0 6px 0 14px;margin:0 7px;
box-shadow:inset 0 1px 0 rgba(250,246,255,.06);transition:border-color .2s ease,box-shadow .2s ease}
.urlbar:focus-within{border-color:var(--accent);box-shadow:0 0 0 3px rgba(145,100,237,.2)}
.urlbar input{flex:1;background:transparent;border:0;outline:0;color:var(--text);font-size:13px;min-width:0}
.urlbar input::placeholder{color:var(--muted)}
.ic{width:25px;height:25px;border-radius:50%;text-align:center;line-height:24px;cursor:pointer;font-size:13px;
flex:none;color:var(--muted)}
.ic:hover{background:rgba(255,255,255,.1);color:var(--text)}
.ic.on{color:var(--warn)}
.sec{font-size:11px;cursor:default;color:var(--muted);width:18px}
.sec.secure{color:var(--ok)}
.sec.insecure{color:var(--warn)}
.zoom{font-size:10px;font-weight:700;min-width:38px;width:auto;padding:0 6px;display:none}
.zoom.on{display:inline-block;color:var(--accent-bright);background:rgba(145,100,237,.18)}
.bookmarks{display:flex;align-items:center;gap:2px;height:30px;padding:0 8px;overflow-x:auto;
background:rgba(20,21,42,.35);border-top:1px solid rgba(222,219,255,.08);scrollbar-width:none}
.bookmarks::-webkit-scrollbar{display:none}
.bm{display:flex;align-items:center;gap:6px;font-size:12px;color:var(--muted);cursor:pointer;
padding:3px 9px;border-radius:6px;white-space:nowrap;max-width:190px;overflow:hidden;text-overflow:ellipsis;flex:none}
.bm:hover{background:rgba(255,255,255,.09);color:var(--text)}
.bm .b{width:14px;height:14px;border-radius:5px;background:rgba(198,176,255,.22);color:#e6ddff;font-size:8.5px;
font-weight:700;display:flex;align-items:center;justify-content:center;flex:none}
.findbar{position:absolute;right:14px;top:86px;display:none;align-items:center;gap:6px;
background:rgba(25,25,43,.94);border:1px solid var(--border);border-radius:18px;padding:6px 8px;z-index:20;
box-shadow:var(--glass-edge),var(--shadow);
-webkit-backdrop-filter:blur(22px) saturate(135%);backdrop-filter:blur(22px) saturate(135%)}
.findbar.on{display:flex}
.findbar input{width:190px;background:var(--urlbar);border:1px solid var(--border);border-radius:7px;
padding:5px 9px;color:var(--text);font-size:12.5px;outline:0}
.findbar .cnt{font-size:11px;color:var(--muted);min-width:52px;text-align:right}
.findbar button{background:transparent;border:0;color:var(--muted);cursor:pointer;font-size:13px;
width:22px;height:22px;border-radius:5px}
.findbar button:hover{background:rgba(255,255,255,.1);color:var(--text)}
:focus-visible{outline:2px solid var(--ok);outline-offset:2px;border-radius:8px}
@media (prefers-reduced-motion: reduce){*{transition:none!important;animation:none!important}}
@media (forced-colors: active){.tab.active{border:1px solid ButtonText}.badge{forced-color-adjust:none}}
</style></head><body>
<svg width="0" height="0" aria-hidden="true" style="position:absolute">
  <symbol id="i-wcmin" viewBox="0 0 24 24"><path d="M5 12h14"/></symbol>
  <symbol id="i-wcmax" viewBox="0 0 24 24"><path d="M5 5h14v14H5z"/></symbol>
  <symbol id="i-wcclose" viewBox="0 0 24 24"><path d="m6 6 12 12M18 6 6 18"/></symbol>
  <symbol id="i-back" viewBox="0 0 24 24"><path d="m10 5-7 7 7 7M3 12h18"/></symbol>
  <symbol id="i-fwd" viewBox="0 0 24 24"><path d="m14 5 7 7-7 7M21 12H3"/></symbol>
  <symbol id="i-reload" viewBox="0 0 24 24"><path d="M20 5v5h-5m5 0a8 8 0 1 0 .1 4"/></symbol>
  <symbol id="i-home" viewBox="0 0 24 24"><path d="m3 11 9-8 9 8M5 10v10h5v-6h4v6h5V10"/></symbol>
  <symbol id="i-find" viewBox="0 0 24 24"><path d="M15 15l5 5M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0z"/></symbol>
  <symbol id="i-downloads" viewBox="0 0 24 24"><path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/></symbol>
  <symbol id="i-menu-btn" viewBox="0 0 24 24"><path d="M4 6h16M4 12h16M4 18h16"/></symbol>
  <symbol id="i-restore" viewBox="0 0 24 24"><path d="M9 5h10v10M5 9h10v10H5z"/></symbol>
</svg>
<div class="chrome">
  <div class="topbar">
    <div class="tabs" id="tabs" role="tablist"></div>
    <div class="dragspace" id="dragspace"></div>
    <div class="winctl" id="winctl">
      <button class="wc" id="wcmin" title="%C_WINMIN%" aria-label="%C_WINMIN%"><svg aria-hidden="true"><use href="#i-wcmin"/></svg></button>
      <button class="wc" id="wcmax" title="%C_WINMAX%" aria-label="%C_WINMAX%"><svg aria-hidden="true"><use href="#i-wcmax"/></svg></button>
      <button class="wc close" id="wcclose" title="%C_WINCLOSE%" aria-label="%C_WINCLOSE%"><svg aria-hidden="true"><use href="#i-wcclose"/></svg></button>
    </div>
  </div>
  <div class="toolbar">
    <button class="nav" id="back" title="%C_BACK% (Alt+←)" aria-label="%C_BACK%"><svg aria-hidden="true"><use href="#i-back"/></svg></button>
    <button class="nav" id="fwd" title="%C_FWD% (Alt+→)" aria-label="%C_FWD%"><svg aria-hidden="true"><use href="#i-fwd"/></svg></button>
    <button class="nav" id="reload" title="%C_RELOAD% (F5)" aria-label="%C_RELOAD%"><svg aria-hidden="true"><use href="#i-reload"/></svg></button>
    <button class="nav" id="home" title="%C_HOME%" aria-label="%C_HOME%"><svg aria-hidden="true"><use href="#i-home"/></svg></button>
    <div class="urlbar">
      <span class="sec" id="sec" title="%C_SECURITY%"></span>
      <input id="url" dir="auto" placeholder="%C_PROMPT%" spellcheck="false" aria-label="%C_PROMPT%" list="suggestions" autocomplete="off">
      <datalist id="suggestions"></datalist>
      <span class="ic" id="star" title="%C_STAR% (Ctrl+D)" aria-label="%C_STAR%">&#9734;</span>
      <span class="ic shield" id="shield" title="%C_SHIELD%" aria-label="%C_SHIELD%"><span>&#9952;</span><b class="badge" id="badge" style="display:none">0</b></span>
    </div>
    <span class="ic zoom" id="zoom" title="100%"></span>
    <button class="nav" id="find" title="%C_FIND% (Ctrl+F)" aria-label="%C_FIND%"><svg aria-hidden="true"><use href="#i-find"/></svg></button>
    <button class="nav" id="downloads" title="%C_DOWNLOADS% (Ctrl+J)" aria-label="%C_DOWNLOADS%"><svg aria-hidden="true"><use href="#i-downloads"/></svg><b class="badge" id="dlbadge" style="display:none">0</b></button>
    <button class="nav" id="menu-btn" title="%C_MENU%" aria-label="%C_MENU%"><svg aria-hidden="true"><use href="#i-menu-btn"/></svg></button>
  </div>
  <div class="bookmarks" id="bookmarks"></div>
</div>
<div class="findbar" id="findbar" role="search">
  <input id="findtext" placeholder="%C_FINDTEXT%" spellcheck="false" aria-label="%C_FINDTEXT%">
  <span class="cnt" id="findcount" aria-live="polite"></span>
  <button id="findprev" title="%C_PREV% (Maj+Entrée)" aria-label="%C_PREV%">&#8593;</button>
  <button id="findnext" title="%C_NEXT% (Entrée)" aria-label="%C_NEXT%">&#8595;</button>
  <button id="findclose" title="%C_CLOSE% (Échap)" aria-label="%C_CLOSE%">&#10005;</button>
</div>
<script>
function post(o){window.chrome.webview.postMessage(o)}
function esc(s){return String(s).replace(/[&<>"']/g,function(c){return{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]})}
function host(u){try{return new URL(u).hostname.replace(/^www\./,'')}catch(e){return u||''}}
function initial(u){var h=host(u);return (h.charAt(0)||'?').toUpperCase()}
var T=%STRINGS%;
var state={tabs:[],bookmarks:[]};
function render(s){
  if(!s||!s.tabs)return;
  state=s;
  document.getElementById('winctl').hidden=s.native_frame;
  document.querySelector('#wcmax use').setAttribute('href',s.maximized?'#i-restore':'#i-wcmax');
  var tabs=document.getElementById('tabs');
  tabs.innerHTML='';
  var collapsed=s.collapsed||[];
  var drawnGroup='';
  (s.tabs||[]).forEach(function(t,i){
    var g=t.group||'';
    if(!g)drawnGroup='';
    if(g&&g!==drawnGroup&&!t.pinned){
      drawnGroup=g;
      var chip=document.createElement('button');
      var isCol=collapsed.indexOf(g)>=0;
      chip.className='gchip g-'+g+(isCol?' col':'');
      chip.textContent=(T.groups&&T.groups[g])||g;
      chip.title=T.groupToggle||'';
      chip.onclick=function(ev){ev.stopPropagation();post({cmd:'togglegroup',group:g})};
      tabs.appendChild(chip);
    }
    if(g&&collapsed.indexOf(g)>=0&&!t.active&&!t.pinned)return;
    var d=document.createElement('div');
    d.className='tab'+(t.pinned?' pinned':'')+(t.active?' active':'')+(g?' grouped g-'+g:'')+(t.sleeping?' sleeping':'');
    d.setAttribute('role','tab');
    d.setAttribute('aria-selected',t.active?'true':'false');
    d.title=t.url?t.title+'\n'+t.url:t.title;
    d.innerHTML='<span class="dot"></span><span class="t">'+esc(t.title)+'</span><span class="x">&#10005;</span>';
    d.querySelector('.dot').textContent=initial(t.url||t.title);
    var x=d.querySelector('.x');
    x.setAttribute('aria-label',T.close);
    x.onclick=function(ev){ev.stopPropagation();post({cmd:'closetab',index:i})};
    d.onclick=function(){post({cmd:'switchtab',index:i})};
    d.onauxclick=function(ev){if(ev.button===1){ev.preventDefault();post({cmd:'closetab',index:i})}};
    d.oncontextmenu=function(ev){ev.preventDefault();post({cmd:'tabmenu',index:i})};
    d.draggable=true;
    d.ondragstart=function(ev){ev.dataTransfer.setData('text/plain',String(i));ev.dataTransfer.effectAllowed='move'};
    d.ondragover=function(ev){ev.preventDefault();ev.dataTransfer.dropEffect='move';d.classList.add('drop')};
    d.ondragleave=function(){d.classList.remove('drop')};
    d.ondrop=function(ev){ev.preventDefault();ev.stopPropagation();d.classList.remove('drop');
      var from=parseInt(ev.dataTransfer.getData('text/plain'),10);
      if(!isNaN(from)&&from!==i)post({cmd:'movetab',from:from,to:i})};
    tabs.appendChild(d);
    if(t.active&&d.scrollIntoView){d.scrollIntoView({block:'nearest',inline:'nearest'})}
  });
  var nt=document.createElement('button');nt.className='newtab';nt.innerHTML='+';nt.title=T.newtab;
  nt.setAttribute('aria-label',T.newtab);
  nt.onclick=function(){post({cmd:'newtab'})};tabs.appendChild(nt);
  if(s.private){var sp=document.createElement('div');sp.className='spacer';tabs.appendChild(sp);
    var pv=document.createElement('span');pv.className='pill';pv.textContent=T.pill;tabs.appendChild(pv);}
  var u=document.getElementById('url');
  if(document.activeElement!==u)u.value=s.url||'';
  var dl=document.getElementById('suggestions');
  if(dl&&s.suggestions){dl.innerHTML='';(s.suggestions||[]).forEach(function(v){var o=document.createElement('option');o.value=v;dl.appendChild(o)})}
  var star=document.getElementById('star');
  star.innerHTML=s.bookmarked?'&#9733;':'&#9734;';
  star.className='ic'+(s.bookmarked?' on':'');
  star.setAttribute('aria-pressed',s.bookmarked?'true':'false');
  var shield=document.getElementById('shield');
  shield.className='ic shield'+(s.protection?'':' off');
  var badge=document.getElementById('badge');
  var blocked=s.blocked||0;
  badge.textContent=blocked>99?'99+':blocked;
  badge.style.display=blocked>0?'block':'none';
  var dl=document.getElementById('downloads');
  dl.className='nav'+(s.downloads?' on':'');
  var dlb=document.getElementById('dlbadge');
  var downloads=s.downloads||0;
  dlb.textContent=downloads>99?'99+':downloads;
  dlb.style.display=downloads>0?'block':'none';
  var sec=document.getElementById('sec');
  var url=s.url||'';
  if(/^https:/i.test(url)){sec.textContent='\u{1F512}';sec.className='sec secure';sec.title=T.secure}
  else if(/^http:/i.test(url)){sec.textContent='\u26A0';sec.className='sec insecure';sec.title=T.insecure}
  else if(/^kitten:/i.test(url)){sec.textContent='';sec.className='sec';sec.title=T.internal}
  else {sec.textContent='';sec.className='sec';sec.title=''}
  var zoom=document.getElementById('zoom');
  var factor=typeof s.zoom==='number'?s.zoom:1;
  if(Math.abs(factor-1)>0.001){zoom.textContent=Math.round(factor*100)+'%';zoom.className='ic zoom on';zoom.title=T.zoomreset}
  else {zoom.className='ic zoom';zoom.title=''}
  var bm=document.getElementById('bookmarks');bm.innerHTML='';
  if(s.bookmarks&&s.bookmarks.length){
    s.bookmarks.forEach(function(b){
      var a=document.createElement('div');
      a.className='bm';a.title=b;
      a.innerHTML='<span class="b">'+esc(initial(b))+'</span><span>'+esc(host(b))+'</span>';
      a.onclick=function(){post({cmd:'openbookmark',url:b})};
      a.onauxclick=function(ev){if(ev.button===1){ev.preventDefault();post({cmd:'openbookmarknew',url:b})}};
      a.oncontextmenu=function(ev){ev.preventDefault();post({cmd:'bookmarkmenu',url:b})};
      bm.appendChild(a);
    });
  }
}
window.chrome.webview.addEventListener('message',function(e){
  var m=JSON.parse(e.data);
  if(m&&m.type==='findresult'){document.getElementById('findcount').textContent=m.found?T.found:T.none;return}
  if(m&&m.type==='findbar'){openFind();return}
  render(m);
});
function openFind(){
  var f=document.getElementById('findbar');f.classList.add('on');
  var i=document.getElementById('findtext');i.focus();i.select();
}
function closeFind(){
  document.getElementById('findbar').classList.remove('on');
  document.getElementById('findcount').textContent='';
  post({cmd:'findclose'});
}
window.__kittenOpenFind=openFind;
// Ask the shell for the first state as soon as the chrome document is alive.
post({cmd:'ready'});
document.getElementById('back').onclick=function(){post({cmd:'back'})};
document.getElementById('fwd').onclick=function(){post({cmd:'forward'})};
document.getElementById('reload').onclick=function(){post({cmd:'reload'})};
document.getElementById('home').onclick=function(){post({cmd:'home'})};
document.getElementById('star').onclick=function(){post({cmd:'star'})};
document.getElementById('shield').onclick=function(){post({cmd:'shield'})};
document.getElementById('find').onclick=openFind;
document.getElementById('downloads').onclick=function(){post({cmd:'downloads'})};
document.getElementById('zoom').onclick=function(){post({cmd:'zoomreset'})};
document.getElementById('menu-btn').onclick=function(){post({cmd:'menu',action:'open'})};
document.getElementById('tabs').addEventListener('wheel',function(ev){
  if(Math.abs(ev.deltaY)<=Math.abs(ev.deltaX))return;
  this.scrollLeft+=ev.deltaY;ev.preventDefault();
},{passive:false});
document.getElementById('url').addEventListener('keydown',function(ev){
  if(ev.key==='Enter'){post({cmd:'navigate',url:this.value})}
  if(ev.key==='Escape'){this.value=state.url||'';this.blur()}
});
document.getElementById('url').addEventListener('focus',function(){this.select()});
document.getElementById('findtext').addEventListener('keydown',function(ev){
  if(ev.key==='Enter'){ev.preventDefault();post({cmd:'find',text:this.value,back:ev.shiftKey})}
  if(ev.key==='Escape'){ev.preventDefault();closeFind()}
});
document.getElementById('findtext').addEventListener('input',function(){post({cmd:'find',text:this.value,back:false})});
document.getElementById('findnext').onclick=function(){post({cmd:'find',text:document.getElementById('findtext').value,back:false})};
document.getElementById('findprev').onclick=function(){post({cmd:'find',text:document.getElementById('findtext').value,back:true})};
document.getElementById('findclose').onclick=closeFind;
// The window has no system title bar: these buttons and the tab strip's empty
// space replace it.
document.getElementById('wcmin').onclick=function(){post({cmd:'windowminimize'})};
document.getElementById('wcmax').onclick=function(){post({cmd:'windowmaximize'})};
document.getElementById('wcclose').onclick=function(){post({cmd:'windowclose'})};
(function(){
  ['tabs','dragspace'].forEach(function(id){
    var el=document.getElementById(id);
    if(!el)return;
    el.addEventListener('mousedown',function(ev){
      if(ev.button!==0)return;
      var t=ev.target;
      if(t!==el&&!t.classList.contains('spacer'))return;
      post({cmd:'windowdrag'});
    });
    el.addEventListener('dblclick',function(ev){
      var t=ev.target;
      if(t===el||t.classList.contains('spacer'))post({cmd:'windowmaximize'});
    });
  });
})();
document.addEventListener('keydown',function(ev){
  if((ev.ctrlKey||ev.metaKey)&&ev.key.toLowerCase()==='l'){ev.preventDefault();var u=document.getElementById('url');u.focus();u.select()}
  if((ev.ctrlKey||ev.metaKey)&&ev.key.toLowerCase()==='f'){ev.preventDefault();openFind()}
  if(ev.key==='Escape'){var f=document.getElementById('findbar');if(f.classList.contains('on'))closeFind()}
});
</script></body></html>"##;
    let mut page = TEMPLATE.replace("%LANG_CODE%", crate::localization::language_code(language));
    for (token, french, english) in CHROME_LABELS {
        page = page.replace(token, &ui_text(language, french, english));
    }
    let strings = json!({
        "pill": ui_text(language, "PRIVÉ", "PRIVATE"),
        "found": ui_text(language, "trouvé", "found"),
        "none": ui_text(language, "0 résultat", "no result"),
        "newtab": ui_text(language, "Nouvel onglet", "New tab"),
        "close": ui_text(language, "Fermer l’onglet", "Close tab"),
        "secure": ui_text(language, "Connexion HTTPS sécurisée", "Secure HTTPS connection"),
        "insecure": ui_text(language, "Connexion non chiffrée (HTTP)", "Unencrypted connection (HTTP)"),
        "internal": ui_text(language, "Page interne Open Kitten", "Open Kitten internal page"),
        "zoomreset": ui_text(language, "Zoom — cliquer pour revenir à 100 %", "Zoom — click to reset to 100%"),
        "groupToggle": ui_text(language, "Replier ou déplier le groupe", "Collapse or expand the group"),
        "groups": {
            "blue": group_label(language, "blue"),
            "orange": group_label(language, "orange"),
            "green": group_label(language, "green"),
            "purple": group_label(language, "purple"),
            "pink": group_label(language, "pink"),
        },
    })
    .to_string();
    page = page
        .replace("%STRINGS%", &strings)
        .replace("%ENGINE%", engine_name);
    if vertical {
        page = page
            .replace("<body>", "<body class=\"vertical\">")
            .replace("</style>", &format!("{VERTICAL_CSS}</style>"));
    }
    page.replace(
        "</body>",
        if private {
            "<script>document.documentElement.dataset.private='1'</script></body>"
        } else {
            "</body>"
        },
    )
}

/// Extra rules that turn the top chrome into a left sidebar.
const VERTICAL_CSS: &str = r#"
body.vertical .chrome{flex-direction:column}
body.vertical .topbar{flex-direction:column;height:auto;align-items:stretch}
body.vertical .tabs{flex-direction:column;align-items:stretch;height:auto;max-height:calc(100vh - 240px);
overflow-y:auto;overflow-x:hidden;width:100%;padding:6px;gap:3px;flex:none}
body.vertical .tab{max-width:none;width:100%;flex:none}
body.vertical .tab.pinned{min-width:0;max-width:none;justify-content:flex-start;padding:0 10px}
body.vertical .tab.pinned .t{display:block}
body.vertical .dragspace{width:100%;height:10px}
body.vertical .winctl{width:100%;justify-content:flex-end}
body.vertical .toolbar{flex-direction:row;flex-wrap:wrap;height:auto;padding:6px;gap:2px;
border-top:1px solid rgba(222,219,255,.1)}
body.vertical .urlbar{flex:1 1 100%;order:5;margin:2px 0;height:32px}
body.vertical .toolbar .nav{order:1}
body.vertical .toolbar #zoom{order:6}
body.vertical .toolbar #find{order:7}
body.vertical .toolbar #downloads{order:8}
body.vertical .toolbar #menu-btn{order:9}
body.vertical .bookmarks{height:auto;flex-wrap:wrap;max-height:96px;overflow-y:auto;justify-content:flex-start}
body.vertical .newtab{align-self:flex-start}
body.vertical .findbar{top:8px;right:8px;left:8px}
body.vertical .findbar input{width:100%;min-width:0}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(title: &str, url: &str, pinned: bool, active: bool) -> TabView {
        TabView {
            title: title.to_owned(),
            url: url.to_owned(),
            pinned,
            active,
            group: String::new(),
            sleeping: false,
        }
    }

    #[test]
    fn height_follows_the_bookmarks_bar() {
        assert_eq!(
            height(true),
            TABS_HEIGHT + TOOLBAR_HEIGHT + BOOKMARKS_HEIGHT
        );
        assert_eq!(height(false), TABS_HEIGHT + TOOLBAR_HEIGHT);
        assert!(height(false) < height(true));
    }

    #[test]
    fn state_serializes_every_field_the_chrome_uses() {
        let mut grouped = tab("Work", "https://work.example/", false, false);
        grouped.group = "blue".to_owned();
        grouped.sleeping = true;
        let tabs = vec![
            tab("kitten.example", "https://kitten.example/", false, true),
            tab("Pin", "https://pin.example/", true, false),
            grouped,
        ];
        let collapsed = vec!["blue".to_owned()];
        let bookmarks = vec!["https://a.example/".to_owned()];
        let json = state_json(&ChromeState {
            tabs: &tabs,
            url: "https://kitten.example/x",
            bookmarked: true,
            protection: true,
            blocked: 3,
            bookmarks: &bookmarks,
            safe_view: false,
            engine: "Kitten Search",
            private: true,
            maximized: true,
            native_frame: false,
            downloads: 1,
            suggestions: &["https://kitten.example/".to_owned()],
            zoom: 1.25,
            collapsed_groups: &collapsed,
        });
        for key in [
            "\"tabs\"",
            "\"url\"",
            "\"bookmarked\"",
            "\"protection\"",
            "\"blocked\"",
            "\"bookmarks\"",
            "\"safe_view\"",
            "\"engine\"",
            "\"private\"",
            "\"downloads\"",
            "\"maximized\":true",
            "\"zoom\":1.25",
            "\"collapsed\":[\"blue\"]",
            "\"group\":\"blue\"",
            "\"sleeping\":true",
        ] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
        assert!(json.contains("\"pinned\":true"));
        assert!(json.contains("\"active\":true"));
        assert!(json.contains("\"url\":\"https://pin.example/\""));
        assert!(json.contains("\"suggestions\""));
    }

    #[test]
    fn html_names_the_active_engine_and_has_no_placeholder_left() {
        let page = html(false, "Kitten Search", UiLanguage::French);
        assert!(page.contains("Rechercher avec Kitten Search"));
        assert!(!page.contains("%ENGINE%"));
        assert!(!page.contains("%C_"), "no label token left");
        assert!(!page.contains("%STRINGS%"), "strings injected");
        assert!(
            page.contains("cmd:'menu',action:'open'"),
            "the menu button asks the shell to open the menu view"
        );
        assert!(
            !page.contains("querySelectorAll('.mi')"),
            "no clipped dropdown"
        );
        assert!(
            !page.contains("Importer des favoris"),
            "menu items are in the separate overlay view"
        );
        assert!(page.contains("window.chrome.webview"));
    }

    #[test]
    fn chrome_exposes_security_zoom_and_accessible_labels() {
        let page = html(false, "Kitten Search", UiLanguage::French);
        assert!(page.contains("id=\"sec\""), "security chip");
        assert!(page.contains("HTTPS sécurisée"), "secure tooltip");
        assert!(page.contains("non chiffrée"), "insecure tooltip");
        assert!(page.contains("id=\"zoom\""), "zoom chip");
        assert!(page.contains("cmd:'zoomreset'"), "zoom chip resets");
        assert!(page.contains("role=\"tablist\""), "tab strip semantics");
        assert!(
            page.contains("aria-label=\"Retour\""),
            "labelled back button"
        );
        assert!(page.contains("aria-live"), "find results are announced");
        assert!(page.contains("prefers-reduced-motion"), "motion preference");
        assert!(page.contains("99+"), "badges stay readable");
        assert!(page.contains("cmd:'tabmenu'"), "tabs open a context menu");
        assert!(page.contains("draggable=true"), "tabs can be reordered");
        assert!(page.contains("cmd:'movetab'"), "drop posts a move");
        assert!(page.contains("cmd:'bookmarkmenu'"), "bookmarks open a menu");
        assert!(page.contains("id=\"suggestions\""), "address completions");
    }

    #[test]
    fn the_window_buttons_replace_the_system_title_bar() {
        let page = html(false, "Kitten Search", UiLanguage::French);
        assert!(page.contains("class=\"topbar\""), "the strip holds the buttons");
        assert!(page.contains("id=\"wcmin\""), "minimize button");
        assert!(page.contains("id=\"wcmax\""), "maximize button");
        assert!(page.contains("id=\"wcclose\""), "close button");
        assert!(page.contains("cmd:'windowminimize'"));
        assert!(page.contains("cmd:'windowmaximize'"));
        assert!(page.contains("cmd:'windowclose'"));
        assert!(page.contains("cmd:'windowdrag'"), "the strip drags the window");
        assert!(
            page.contains("aria-label=\"Réduire\""),
            "the buttons are labelled"
        );
        assert!(page.contains("wc.close:hover"), "the close button reads as one");
    }

    #[test]
    fn the_chrome_follows_the_selected_language() {
        let page = html(false, "Kitten Search", UiLanguage::English);
        assert!(page.contains("New tab"));
        assert!(page.contains("Search with Kitten Search or type an address"));
        assert!(!page.contains("Nouvel onglet"));
        assert!(!page.contains("Rechercher dans la page"));
        let german = html(false, "Kitten Search", UiLanguage::German);
        assert!(german.contains("Zur\u{00fc}ck"), "translated back button");
        assert!(german.contains("Neu laden"), "translated reload button");
        assert!(!german.contains("Actualiser"));
    }

    #[test]
    fn vertical_tabs_render_a_sidebar_and_groups_have_chips() {
        let vertical = html_for(false, "Kitten Search", UiLanguage::French, true);
        assert!(vertical.contains("<body class=\"vertical\">"));
        assert!(vertical.contains("body.vertical .tabs{flex-direction:column"));
        assert!(vertical.contains("cmd:'togglegroup'"));
        assert!(vertical.contains("gchip"));
        assert!(vertical.contains("Groupe bleu"));
        let horizontal = html(false, "Kitten Search", UiLanguage::French);
        assert!(!horizontal.contains("body.vertical"));
        assert!(horizontal.contains("cmd:'togglegroup'"), "groups work on top too");
    }

    #[test]
    fn private_chrome_is_marked() {
        assert!(html(true, "Kitten Search", UiLanguage::French).contains("dataset.private"));
        assert!(!html(false, "Kitten Search", UiLanguage::French).contains("dataset.private"));
    }
}
