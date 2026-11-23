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

/// Total chrome height for the current bookmarks-bar visibility.
pub fn height(show_bookmarks: bool) -> i32 {
    TABS_HEIGHT + TOOLBAR_HEIGHT + if show_bookmarks { BOOKMARKS_HEIGHT } else { 0 }
}

/// One tab as the chrome renders it.
pub struct TabView {
    pub title: String,
    pub pinned: bool,
    pub active: bool,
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
    pub downloads: usize,
    /// Display name of the account in use.
    pub account: &'a str,
}

/// Serializes the chrome state (the single message type the chrome receives).
pub fn state_json(state: &ChromeState<'_>) -> String {
    let tabs: Vec<serde_json::Value> = state
        .tabs
        .iter()
        .map(|tab| {
            json!({
                "title": tab.title,
                "pinned": tab.pinned,
                "active": tab.active,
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
        "downloads": state.downloads,
        "account": state.account,
    })
    .to_string()
}

/// Every label the chrome shows, keyed by its template token.
const CHROME_LABELS: [(&str, &str, &str); 24] = [
    ("%C_BACK%", "Retour (Alt+←)", "Back (Alt+←)"),
    ("%C_FWD%", "Suivant (Alt+→)", "Forward (Alt+→)"),
    ("%C_RELOAD%", "Actualiser (F5)", "Reload (F5)"),
    ("%C_HOME%", "Accueil", "Home"),
    (
        "%C_PROMPT%",
        "Rechercher avec %ENGINE% ou saisir une adresse",
        "Search with %ENGINE% or type an address",
    ),
    (
        "%C_STAR%",
        "Ajouter aux favoris (Ctrl+D)",
        "Bookmark this page (Ctrl+D)",
    ),
    ("%C_SHIELD%", "Bouclier Open Kitten", "Open Kitten Shields"),
    (
        "%C_FIND%",
        "Rechercher dans la page (Ctrl+F)",
        "Find in page (Ctrl+F)",
    ),
    (
        "%C_DOWNLOADS%",
        "Téléchargements (Ctrl+J)",
        "Downloads (Ctrl+J)",
    ),
    ("%C_MENU%", "Menu", "Menu"),
    ("%C_FINDTEXT%", "Rechercher dans la page", "Find in page"),
    (
        "%C_PREV%",
        "Précédent (Maj+Entrée)",
        "Previous (Shift+Enter)",
    ),
    ("%C_NEXT%", "Suivant (Entrée)", "Next (Enter)"),
    ("%C_CLOSE%", "Fermer (Échap)", "Close (Esc)"),
    ("%C_NEWTAB%", "Nouvel onglet", "New tab"),
    (
        "%C_PRIVATEWIN%",
        "Nouvelle fenêtre privée",
        "New private window",
    ),
    ("%C_HISTORY%", "Historique", "History"),
    ("%C_DL%", "Téléchargements", "Downloads"),
    ("%C_BOOKMARKS%", "Favoris", "Bookmarks"),
    ("%C_SETTINGS%", "Paramètres", "Settings"),
    ("%C_IMPORT%", "Importer des favoris…", "Import bookmarks…"),
    ("%C_ABOUT%", "À propos d'Open Kitten", "About Open Kitten"),
    ("%C_QUIT%", "Quitter", "Quit"),
    ("%C_ACCOUNTS%", "Comptes", "Accounts"),
];

/// The chrome document, localized in `language`. `%ENGINE%` is replaced with
/// the active engine name and `%STRINGS%` with the strings the script uses.
pub fn html(private: bool, engine_name: &str, language: UiLanguage) -> String {
    const TEMPLATE: &str = r#"<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>chrome</title>
<style>
:root{--bg:#1b1d24;--bar:#20232b;--tab:#232630;--tab-on:#2c303b;--text:#eef0f6;
--muted:#98a0b3;--urlbar:#15171d;--border:#343846;--accent:#6b6bff;--warn:#fb542b}
*{box-sizing:border-box;margin:0;padding:0;font-family:"Segoe UI",system-ui,sans-serif}
html,body{height:100%;overflow:hidden;background:var(--bg);color:var(--text);user-select:none}
.chrome{display:flex;flex-direction:column;height:100vh}
.tabs{display:flex;align-items:flex-end;height:38px;gap:3px;padding:0 6px;overflow:hidden;background:var(--bg)}
.tab{display:flex;align-items:center;gap:7px;height:31px;padding:0 8px 0 10px;border-radius:9px 9px 0 0;
background:var(--tab);font-size:12.5px;cursor:default;max-width:190px;min-width:40px;color:var(--muted);flex:none}
.tab.active{background:var(--tab-on);color:var(--text)}
.tab .dot{width:15px;height:15px;border-radius:4px;background:#4a4f61;color:#dfe3ee;font-size:9px;
font-weight:700;display:flex;align-items:center;justify-content:center;flex:none}
.tab .t{white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex:1}
.tab .x{width:17px;height:17px;border-radius:50%;text-align:center;line-height:16px;font-size:11px;flex:none}
.tab .x:hover{background:rgba(255,255,255,.16)}
.tab.pinned{min-width:38px;max-width:38px;justify-content:center;padding:0}
.tab.pinned .t,.tab.pinned .x{display:none}
.newtab{width:29px;height:29px;border-radius:8px;background:transparent;color:var(--muted);font-size:17px;
cursor:pointer;border:0;flex:none;line-height:1}
.newtab:hover{background:rgba(255,255,255,.1);color:var(--text)}
.spacer{flex:1}
.pill{font-size:10px;font-weight:700;letter-spacing:.4px;color:#ffd9cf;background:rgba(251,84,43,.18);
border:1px solid rgba(251,84,43,.55);border-radius:999px;padding:3px 8px;margin:0 6px 6px 0;flex:none}
.toolbar{display:flex;align-items:center;gap:2px;height:44px;padding:0 8px;background:var(--bar)}
.nav{width:32px;height:32px;border-radius:7px;background:transparent;color:var(--text);font-size:16px;
cursor:pointer;border:0;flex:none;display:flex;align-items:center;justify-content:center}
.nav:hover{background:rgba(255,255,255,.09)}
.nav:disabled{color:#5b6076;cursor:default}
.nav.on{color:var(--accent)}
.shield{position:relative}
.shield .badge{position:absolute;top:-1px;right:-2px;min-width:15px;height:15px;border-radius:8px;
background:var(--warn);color:#fff;font-size:9px;font-weight:700;line-height:15px;text-align:center;padding:0 3px}
.shield.off{color:#8a8fa3}
.urlbar{flex:1;display:flex;align-items:center;gap:4px;height:33px;background:var(--urlbar);
border:1px solid var(--border);border-radius:17px;padding:0 6px 0 13px;margin:0 7px}
.urlbar:focus-within{border-color:var(--accent)}
.urlbar input{flex:1;background:transparent;border:0;outline:0;color:var(--text);font-size:13px;min-width:0}
.urlbar input::placeholder{color:var(--muted)}
.ic{width:25px;height:25px;border-radius:50%;text-align:center;line-height:24px;cursor:pointer;font-size:13px;
flex:none;color:var(--muted)}
.ic:hover{background:rgba(255,255,255,.1);color:var(--text)}
.ic.on{color:var(--warn)}
.bookmarks{display:flex;align-items:center;gap:2px;height:30px;padding:0 8px;overflow:hidden;background:var(--bar);
border-top:1px solid rgba(255,255,255,.04)}
.bm{display:flex;align-items:center;gap:6px;font-size:12px;color:var(--muted);cursor:pointer;
padding:3px 9px;border-radius:6px;white-space:nowrap;max-width:190px;overflow:hidden;text-overflow:ellipsis}
.bm:hover{background:rgba(255,255,255,.09);color:var(--text)}
.bm .b{width:12px;height:12px;border-radius:3px;background:#4a4f61;flex:none}
.findbar{position:absolute;right:14px;top:86px;display:none;align-items:center;gap:6px;
background:#262a34;border:1px solid var(--border);border-radius:10px;padding:6px 8px;z-index:20;
box-shadow:0 14px 34px rgba(0,0,0,.5)}
.findbar.on{display:flex}
.findbar input{width:190px;background:var(--urlbar);border:1px solid var(--border);border-radius:7px;
padding:5px 9px;color:var(--text);font-size:12.5px;outline:0}
.findbar .cnt{font-size:11px;color:var(--muted);min-width:52px;text-align:right}
.findbar button{background:transparent;border:0;color:var(--muted);cursor:pointer;font-size:13px;
width:22px;height:22px;border-radius:5px}
.findbar button:hover{background:rgba(255,255,255,.1);color:var(--text)}
.menu{position:absolute;top:86px;right:10px;width:232px;background:#262a34;border:1px solid var(--border);
border-radius:11px;box-shadow:0 16px 38px rgba(0,0,0,.55);display:none;z-index:30;overflow:hidden;padding:5px}
.menu.on{display:block}
.mi{display:flex;justify-content:space-between;align-items:center;padding:8px 11px;font-size:12.5px;
border-radius:7px;cursor:pointer;color:var(--text)}
.mi:hover{background:rgba(255,255,255,.09)}
.mi kbd{font:inherit;font-size:10.5px;color:var(--muted)}
.sep{height:1px;background:var(--border);margin:5px 4px}
.acctline{padding:7px 11px 4px;font-size:10.5px;letter-spacing:.5px;color:var(--muted);text-transform:uppercase}
</style></head><body>
<div class="chrome">
  <div class="tabs" id="tabs"></div>
  <div class="toolbar">
    <button class="nav" id="back" title="%C_BACK%">&#8592;</button>
    <button class="nav" id="fwd" title="%C_FWD%">&#8594;</button>
    <button class="nav" id="reload" title="%C_RELOAD%">&#8635;</button>
    <button class="nav" id="home" title="%C_HOME%">&#8962;</button>
    <div class="urlbar">
      <input id="url" placeholder="%C_PROMPT%" spellcheck="false">
      <span class="ic" id="star" title="%C_STAR%">&#9734;</span>
      <span class="ic shield" id="shield" title="%C_SHIELD%"><span>&#9952;</span><b class="badge" id="badge" style="display:none">0</b></span>
    </div>
    <button class="nav" id="find" title="%C_FIND%">&#9906;</button>
    <button class="nav" id="downloads" title="%C_DOWNLOADS%">&#8681;</button>
    <button class="nav" id="menu-btn" title="%C_MENU%">&#9776;</button>
  </div>
  <div class="bookmarks" id="bookmarks"></div>
</div>
<div class="findbar" id="findbar">
  <input id="findtext" placeholder="%C_FINDTEXT%" spellcheck="false">
  <span class="cnt" id="findcount"></span>
  <button id="findprev" title="%C_PREV%">&#8593;</button>
  <button id="findnext" title="%C_NEXT%">&#8595;</button>
  <button id="findclose" title="%C_CLOSE%">&#10005;</button>
</div>
<div class="menu" id="menu">
  <div class="acctline" id="acctline"></div>
  <div class="mi" data-a="accounts">%C_ACCOUNTS%</div>
  <div class="sep"></div>
  <div class="mi" data-a="newtab">%C_NEWTAB%<kbd>Ctrl+T</kbd></div>
  <div class="mi" data-a="private">%C_PRIVATEWIN%<kbd>Ctrl+Maj+N</kbd></div>
  <div class="sep"></div>
  <div class="mi" data-a="history">%C_HISTORY%<kbd>Ctrl+H</kbd></div>
  <div class="mi" data-a="downloads">%C_DL%<kbd>Ctrl+J</kbd></div>
  <div class="mi" data-a="bookmarks">%C_BOOKMARKS%</div>
  <div class="sep"></div>
  <div class="mi" data-a="settings">%C_SETTINGS%</div>
  <div class="mi" data-a="import">%C_IMPORT%</div>
  <div class="sep"></div>
  <div class="mi" data-a="about">%C_ABOUT%</div>
  <div class="mi" data-a="quit">%C_QUIT%</div>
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
  var acct=document.getElementById('acctline');
  if(acct)acct.textContent=s.account?(T.account+' \u00b7 '+s.account):'';
  var tabs=document.getElementById('tabs');
  tabs.innerHTML='';
  (s.tabs||[]).forEach(function(t,i){
    var d=document.createElement('div');
    d.className='tab'+(t.pinned?' pinned':'')+(t.active?' active':'');
    d.title=t.title;
    d.innerHTML='<span class="dot">'+esc(t.pinned?'':'?')+'</span><span class="t">'+esc(t.title)+'</span><span class="x">&#10005;</span>';
    d.querySelector('.dot').textContent=t.pinned?'\u2022':(t.title||'?').charAt(0).toUpperCase();
    d.querySelector('.x').onclick=function(ev){ev.stopPropagation();post({cmd:'closetab',index:i})};
    d.onclick=function(){post({cmd:'switchtab',index:i})};
    d.onauxclick=function(ev){if(ev.button===1){ev.preventDefault();post({cmd:'closetab',index:i})}};
    d.oncontextmenu=function(ev){ev.preventDefault();post({cmd:'pintab',index:i})};
    tabs.appendChild(d);
  });
  var nt=document.createElement('button');nt.className='newtab';nt.innerHTML='+';nt.title=T.newtab;
  nt.onclick=function(){post({cmd:'newtab'})};tabs.appendChild(nt);
  if(s.private){var sp=document.createElement('div');sp.className='spacer';tabs.appendChild(sp);
    var pv=document.createElement('span');pv.className='pill';pv.textContent=T.pill;tabs.appendChild(pv);}
  var u=document.getElementById('url');
  if(document.activeElement!==u)u.value=s.url||'';
  var star=document.getElementById('star');
  star.innerHTML=s.bookmarked?'&#9733;':'&#9734;';
  star.className='ic'+(s.bookmarked?' on':'');
  var shield=document.getElementById('shield');
  shield.className='ic shield'+(s.protection?'':' off');
  var badge=document.getElementById('badge');
  badge.textContent=s.blocked||0;
  badge.style.display=(s.blocked||0)>0?'block':'none';
  var dl=document.getElementById('downloads');
  dl.className='nav'+(s.downloads?' on':'');
  var bm=document.getElementById('bookmarks');bm.innerHTML='';
  if(s.bookmarks&&s.bookmarks.length){
    s.bookmarks.forEach(function(b){
      var a=document.createElement('div');
      a.className='bm';a.title=b;
      a.innerHTML='<span class="b"></span><span>'+esc(host(b))+'</span>';
      a.onclick=function(){post({cmd:'openbookmark',url:b})};
      a.onauxclick=function(ev){if(ev.button===1){ev.preventDefault();post({cmd:'openbookmarknew',url:b})}};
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
var menu=document.getElementById('menu');
document.getElementById('back').onclick=function(){post({cmd:'back'})};
document.getElementById('fwd').onclick=function(){post({cmd:'forward'})};
document.getElementById('reload').onclick=function(){post({cmd:'reload'})};
document.getElementById('home').onclick=function(){post({cmd:'home'})};
document.getElementById('star').onclick=function(){post({cmd:'star'})};
document.getElementById('shield').onclick=function(){post({cmd:'shield'})};
document.getElementById('find').onclick=openFind;
document.getElementById('downloads').onclick=function(){post({cmd:'menu',action:'downloads'})};
document.getElementById('menu-btn').onclick=function(ev){ev.stopPropagation();menu.classList.toggle('on')};
document.addEventListener('click',function(ev){if(!menu.contains(ev.target))menu.classList.remove('on')});
menu.querySelectorAll('.mi').forEach(function(m){m.onclick=function(){menu.classList.remove('on');post({cmd:'menu',action:m.dataset.a})}});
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
document.addEventListener('keydown',function(ev){
  if((ev.ctrlKey||ev.metaKey)&&ev.key.toLowerCase()==='l'){ev.preventDefault();var u=document.getElementById('url');u.focus();u.select()}
  if((ev.ctrlKey||ev.metaKey)&&ev.key.toLowerCase()==='f'){ev.preventDefault();openFind()}
  if(ev.key==='Escape'){menu.classList.remove('on');var f=document.getElementById('findbar');if(f.classList.contains('on'))closeFind()}
});
</script></body></html>"#;
    let mut page = TEMPLATE.to_owned();
    for (token, french, english) in CHROME_LABELS {
        page = page.replace(token, &ui_text(language, french, english));
    }
    let strings = json!({
        "pill": ui_text(language, "PRIVÉ", "PRIVATE"),
        "found": ui_text(language, "trouvé", "found"),
        "none": ui_text(language, "0 résultat", "no result"),
        "account": ui_text(language, "Compte", "Account"),
        "newtab": ui_text(language, "Nouvel onglet", "New tab"),
    })
    .to_string();
    page = page
        .replace("%STRINGS%", &strings)
        .replace("%ENGINE%", engine_name);
    page.replace(
        "</body>",
        if private {
            "<script>document.documentElement.dataset.private='1'</script></body>"
        } else {
            "</body>"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(title: &str, pinned: bool, active: bool) -> TabView {
        TabView {
            title: title.to_owned(),
            pinned,
            active,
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
        let tabs = vec![tab("kitten.example", false, true), tab("Pin", true, false)];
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
            downloads: 1,
            account: "Principal",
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
            "\"account\"",
        ] {
            assert!(json.contains(key), "missing {key} in {json}");
        }
        assert!(json.contains("\"pinned\":true"));
        assert!(json.contains("\"active\":true"));
    }

    #[test]
    fn html_names_the_active_engine_and_has_no_placeholder_left() {
        let page = html(false, "Kitten Search", UiLanguage::French);
        assert!(page.contains("Rechercher avec Kitten Search"));
        assert!(!page.contains("%ENGINE%"));
        assert!(!page.contains("%C_"), "no label token left");
        assert!(!page.contains("%STRINGS%"), "strings injected");
        assert!(page.contains("window.chrome.webview"));
    }

    #[test]
    fn the_chrome_follows_the_selected_language() {
        let page = html(false, "Kitten Search", UiLanguage::English);
        assert!(page.contains("New tab"));
        assert!(page.contains("Search with Kitten Search or type an address"));
        assert!(!page.contains("Nouvel onglet"));
        assert!(!page.contains("Rechercher dans la page"));
        let german = html(false, "Kitten Search", UiLanguage::German);
        assert!(german.contains("Einstellungen"));
        assert!(german.contains("Neuer Tab"));
    }

    #[test]
    fn the_chrome_shows_the_active_account() {
        let tabs: Vec<TabView> = Vec::new();
        let bookmarks: Vec<String> = Vec::new();
        let json = state_json(&ChromeState {
            tabs: &tabs,
            url: "",
            bookmarked: false,
            protection: true,
            blocked: 0,
            bookmarks: &bookmarks,
            safe_view: false,
            engine: "Kitten Search",
            private: false,
            downloads: 0,
            account: "Travail",
        });
        assert!(json.contains("\"account\":\"Travail\""), "{json}");
        assert!(html(false, "Kitten Search", UiLanguage::French).contains("acctline"));
    }

    #[test]
    fn private_chrome_is_marked() {
        assert!(html(true, "Kitten Search", UiLanguage::French).contains("dataset.private"));
        assert!(!html(false, "Kitten Search", UiLanguage::French).contains("dataset.private"));
    }
}
