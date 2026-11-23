//! UI localization (port of the C++ `browser/localization.h`).

/// Supported interface languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiLanguage {
    French,
    English,
    Spanish,
    German,
    Italian,
    Portuguese,
    Dutch,
    Polish,
    Japanese,
    ChineseSimplified,
}

pub const SUPPORTED_LANGUAGES: [UiLanguage; 10] = [
    UiLanguage::French,
    UiLanguage::English,
    UiLanguage::Spanish,
    UiLanguage::German,
    UiLanguage::Italian,
    UiLanguage::Portuguese,
    UiLanguage::Dutch,
    UiLanguage::Polish,
    UiLanguage::Japanese,
    UiLanguage::ChineseSimplified,
];

pub fn language_code(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::French => "fr",
        UiLanguage::English => "en",
        UiLanguage::Spanish => "es",
        UiLanguage::German => "de",
        UiLanguage::Italian => "it",
        UiLanguage::Portuguese => "pt",
        UiLanguage::Dutch => "nl",
        UiLanguage::Polish => "pl",
        UiLanguage::Japanese => "ja",
        UiLanguage::ChineseSimplified => "zh-CN",
    }
}

pub fn language_name(language: UiLanguage) -> &'static str {
    match language {
        UiLanguage::French => "Français",
        UiLanguage::English => "English",
        UiLanguage::Spanish => "Español",
        UiLanguage::German => "Deutsch",
        UiLanguage::Italian => "Italiano",
        UiLanguage::Portuguese => "Português",
        UiLanguage::Dutch => "Nederlands",
        UiLanguage::Polish => "Polski",
        UiLanguage::Japanese => "日本語",
        UiLanguage::ChineseSimplified => "简体中文",
    }
}

pub fn language_from_code(code: &str) -> UiLanguage {
    for language in SUPPORTED_LANGUAGES {
        if language_code(language).eq_ignore_ascii_case(code) {
            return language;
        }
    }
    UiLanguage::English
}

/// Looks up `english` in the target language catalog, falling back to `english`.
fn translate(language: UiLanguage, english: &str) -> Option<&'static str> {
    let catalog: &[(&str, &str)] = match language {
        UiLanguage::Spanish => &[
            ("File", "Archivo"),
            ("Bookmarks", "Marcadores"),
            ("View", "Ver"),
            ("Settings", "Configuración"),
            ("Language", "Idioma"),
            ("Search engine", "Motor de búsqueda"),
            ("Help", "Ayuda"),
            ("New tab", "Nueva pestaña"),
            ("New private window", "Nueva ventana privada"),
            ("Close tab", "Cerrar pestaña"),
            ("History", "Historial"),
            ("Quit", "Salir"),
            ("About", "Acerca de"),
            ("Zoom in", "Ampliar"),
            ("Zoom out", "Reducir"),
            ("Actual size", "Tamaño real"),
            ("Find in page", "Buscar en la página"),
            ("Print", "Imprimir"),
            ("Downloads", "Descargas"),
            ("Developer tools", "Herramientas de desarrollo"),
            ("Full screen", "Pantalla completa"),
            ("Full settings…", "Configuración completa…"),
            ("Address or search", "Dirección o búsqueda"),
            ("Back", "Atrás"),
            ("Home", "Inicio"),
            ("Reload", "Recargar"),
            ("Loading…", "Cargando…"),
            ("Open", "Abrir"),
            ("Remove", "Eliminar"),
            ("Search", "Buscar"),
            ("Protected browsing", "Navegación protegida"),
        ],
        UiLanguage::German => &[
            ("File", "Datei"),
            ("Bookmarks", "Lesezeichen"),
            ("View", "Ansicht"),
            ("Settings", "Einstellungen"),
            ("Language", "Sprache"),
            ("Search engine", "Suchmaschine"),
            ("Help", "Hilfe"),
            ("New tab", "Neuer Tab"),
            ("New private window", "Neues privates Fenster"),
            ("Close tab", "Tab schließen"),
            ("History", "Verlauf"),
            ("Quit", "Beenden"),
            ("About", "Über"),
            ("Zoom in", "Vergrößern"),
            ("Zoom out", "Verkleinern"),
            ("Find in page", "Auf Seite suchen"),
            ("Print", "Drucken"),
            ("Downloads", "Downloads"),
            ("Developer tools", "Entwicklertools"),
            ("Full screen", "Vollbild"),
            ("Full settings…", "Alle Einstellungen…"),
            ("Address or search", "Adresse oder Suche"),
            ("Back", "Zurück"),
            ("Home", "Startseite"),
            ("Reload", "Neu laden"),
            ("Search", "Suchen"),
        ],
        UiLanguage::Italian => &[
            ("File", "File"),
            ("Bookmarks", "Preferiti"),
            ("View", "Visualizza"),
            ("Settings", "Impostazioni"),
            ("Language", "Lingua"),
            ("Search engine", "Motore di ricerca"),
            ("Help", "Aiuto"),
            ("New tab", "Nuova scheda"),
            ("New private window", "Nuova finestra privata"),
            ("Close tab", "Chiudi scheda"),
            ("History", "Cronologia"),
            ("Quit", "Esci"),
            ("Find in page", "Trova nella pagina"),
            ("Print", "Stampa"),
            ("Downloads", "Download"),
            ("Full screen", "Schermo intero"),
            ("Address or search", "Indirizzo o ricerca"),
            ("Back", "Indietro"),
            ("Home", "Home"),
            ("Reload", "Ricarica"),
            ("Search", "Cerca"),
        ],
        UiLanguage::Portuguese => &[
            ("File", "Ficheiro"),
            ("Bookmarks", "Favoritos"),
            ("View", "Ver"),
            ("Settings", "Definições"),
            ("Language", "Idioma"),
            ("Search engine", "Motor de pesquisa"),
            ("Help", "Ajuda"),
            ("New tab", "Novo separador"),
            ("New private window", "Nova janela privada"),
            ("Close tab", "Fechar separador"),
            ("History", "Histórico"),
            ("Quit", "Sair"),
            ("Find in page", "Localizar na página"),
            ("Print", "Imprimir"),
            ("Downloads", "Transferências"),
            ("Full screen", "Ecrã inteiro"),
            ("Address or search", "Endereço ou pesquisa"),
            ("Back", "Voltar"),
            ("Home", "Início"),
            ("Reload", "Recarregar"),
            ("Search", "Pesquisar"),
        ],
        UiLanguage::Dutch => &[
            ("File", "Bestand"),
            ("Bookmarks", "Bladwijzers"),
            ("View", "Beeld"),
            ("Settings", "Instellingen"),
            ("Language", "Taal"),
            ("Search engine", "Zoekmachine"),
            ("Help", "Help"),
            ("New tab", "Nieuw tabblad"),
            ("New private window", "Nieuw privévenster"),
            ("Close tab", "Tabblad sluiten"),
            ("History", "Geschiedenis"),
            ("Quit", "Afsluiten"),
            ("Find in page", "Zoeken op pagina"),
            ("Print", "Afdrukken"),
            ("Downloads", "Downloads"),
            ("Full screen", "Volledig scherm"),
            ("Address or search", "Adres of zoekopdracht"),
            ("Back", "Terug"),
            ("Home", "Start"),
            ("Reload", "Herladen"),
            ("Search", "Zoeken"),
        ],
        UiLanguage::Polish => &[
            ("File", "Plik"),
            ("Bookmarks", "Zakładki"),
            ("View", "Widok"),
            ("Settings", "Ustawienia"),
            ("Language", "Język"),
            ("Search engine", "Wyszukiwarka"),
            ("Help", "Pomoc"),
            ("New tab", "Nowa karta"),
            ("New private window", "Nowe okno prywatne"),
            ("Close tab", "Zamknij kartę"),
            ("History", "Historia"),
            ("Quit", "Zakończ"),
            ("Find in page", "Znajdź na stronie"),
            ("Print", "Drukuj"),
            ("Downloads", "Pobrane"),
            ("Full screen", "Pełny ekran"),
            ("Address or search", "Adres lub wyszukiwanie"),
            ("Back", "Wstecz"),
            ("Home", "Start"),
            ("Reload", "Odśwież"),
            ("Search", "Szukaj"),
        ],
        UiLanguage::Japanese => &[
            ("File", "ファイル"),
            ("Bookmarks", "ブックマーク"),
            ("View", "表示"),
            ("Settings", "設定"),
            ("Language", "言語"),
            ("Search engine", "検索エンジン"),
            ("Help", "ヘルプ"),
            ("New tab", "新しいタブ"),
            ("New private window", "新しいプライベートウィンドウ"),
            ("Close tab", "タブを閉じる"),
            ("History", "履歴"),
            ("Quit", "終了"),
            ("Find in page", "ページ内検索"),
            ("Print", "印刷"),
            ("Downloads", "ダウンロード"),
            ("Full screen", "全画面"),
            ("Address or search", "アドレスまたは検索"),
            ("Back", "戻る"),
            ("Home", "ホーム"),
            ("Reload", "再読み込み"),
            ("Search", "検索"),
        ],
        UiLanguage::ChineseSimplified => &[
            ("File", "文件"),
            ("Bookmarks", "书签"),
            ("View", "查看"),
            ("Settings", "设置"),
            ("Language", "语言"),
            ("Search engine", "搜索引擎"),
            ("Help", "帮助"),
            ("New tab", "新标签页"),
            ("New private window", "新建隐私窗口"),
            ("Close tab", "关闭标签页"),
            ("History", "历史记录"),
            ("Quit", "退出"),
            ("Find in page", "在页面中查找"),
            ("Print", "打印"),
            ("Downloads", "下载"),
            ("Full screen", "全屏"),
            ("Address or search", "输入网址或搜索"),
            ("Back", "后退"),
            ("Home", "主页"),
            ("Reload", "重新加载"),
            ("Search", "搜索"),
        ],
        // French and English are handled directly in `ui_text`.
        UiLanguage::French | UiLanguage::English => &[],
    };
    catalog
        .iter()
        .find(|(key, _)| *key == english)
        .map(|(_, value)| *value)
}

/// Returns the localized text for `french`/`english`.
pub fn ui_text(language: UiLanguage, french: &str, english: &str) -> String {
    match language {
        UiLanguage::French => french.to_owned(),
        UiLanguage::English => english.to_owned(),
        _ => translate(language, english).unwrap_or(english).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn french_and_english_are_direct() {
        assert_eq!(ui_text(UiLanguage::French, "Fichier", "File"), "Fichier");
        assert_eq!(ui_text(UiLanguage::English, "Fichier", "File"), "File");
    }

    #[test]
    fn translated_languages_fall_back_to_english() {
        assert_eq!(ui_text(UiLanguage::Spanish, "Fichier", "File"), "Archivo");
        assert_eq!(ui_text(UiLanguage::German, "Fichier", "File"), "Datei");
        // Unknown key falls back to English.
        assert_eq!(
            ui_text(UiLanguage::Spanish, "X", "Not catalogued"),
            "Not catalogued"
        );
    }

    #[test]
    fn language_codes_round_trip() {
        for language in SUPPORTED_LANGUAGES {
            assert_eq!(language_from_code(language_code(language)), language);
        }
        assert_eq!(language_from_code("nope"), UiLanguage::English);
    }
}
