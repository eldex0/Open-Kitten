//! Kitten Search, local edition.
//!
//! There is no server: the index ships inside the executable, grows with the
//! pages you visit and with your bookmarks, and every query is answered on this
//! machine. Ranking is a small weighted score over title, host, tags and
//! description, with accent folding, prefix matching and a personal boost for
//! pages you actually use.

use serde::{Deserialize, Serialize};

/// How many pages visited in this profile are kept in the index.
pub const MAX_VISITED_SITES: usize = 5000;
/// How many results a query returns at most.
pub const MAX_RESULTS: usize = 20;

/// Where an index entry came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// Part of the catalogue compiled into the browser.
    #[default]
    Bundled,
    /// Seen while browsing.
    Visited,
    /// Saved as a bookmark.
    Bookmark,
}

/// One known site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub visits: u32,
    #[serde(default)]
    pub origin: Origin,
}

impl Site {
    /// Builds a bundled catalogue entry.
    fn bundled(url: &str, title: &str, description: &str, tags: &[&str]) -> Site {
        Site {
            url: url.to_owned(),
            title: title.to_owned(),
            description: description.to_owned(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            visits: 0,
            origin: Origin::Bundled,
        }
    }

    /// Host part of the URL, or the URL itself when it cannot be parsed.
    pub fn host(&self) -> String {
        url::Url::parse(&self.url)
            .ok()
            .and_then(|parsed| {
                parsed
                    .host_str()
                    .map(|host| host.trim_start_matches("www.").to_owned())
            })
            .unwrap_or_else(|| self.url.clone())
    }
}

/// A ranked search result.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub title: String,
    pub host: String,
    pub url: String,
    pub snippet: String,
    pub score: i32,
    pub personal: bool,
}

/// The whole local index.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    #[serde(default)]
    pub sites: Vec<Site>,
}

impl Index {
    /// The catalogue that ships with the browser.
    pub fn bundled() -> Index {
        Index {
            sites: bundled_sites(),
        }
    }

    /// Adds every bundled entry missing from this index, so an upgraded binary
    /// brings new sites without dropping the user's own entries.
    pub fn merged_with_bundled(mut self) -> Index {
        for site in bundled_sites() {
            if !self.sites.iter().any(|existing| existing.url == site.url) {
                self.sites.push(site);
            }
        }
        self
    }

    /// Number of indexed sites.
    pub fn len(&self) -> usize {
        self.sites.len()
    }

    /// Whether the index knows no site at all.
    pub fn is_empty(&self) -> bool {
        self.sites.is_empty()
    }

    fn position(&self, url: &str) -> Option<usize> {
        self.sites.iter().position(|site| site.url == url)
    }

    /// Records a visit; returns `true` when the index changed.
    pub fn record_visit(&mut self, url: &str, title: &str) -> bool {
        if !is_indexable(url) {
            return false;
        }
        match self.position(url) {
            Some(index) => {
                let site = &mut self.sites[index];
                site.visits = site.visits.saturating_add(1);
                let title = title.trim();
                if !title.is_empty() && (site.title.is_empty() || site.origin == Origin::Visited) {
                    site.title = title.to_owned();
                }
                if site.origin == Origin::Bundled && site.visits > 3 {
                    site.origin = Origin::Visited;
                }
                true
            }
            None => {
                let mut site = Site {
                    url: url.to_owned(),
                    title: title.trim().to_owned(),
                    description: String::new(),
                    tags: Vec::new(),
                    visits: 1,
                    origin: Origin::Visited,
                };
                if site.title.is_empty() {
                    site.title = site.host();
                }
                self.sites.push(site);
                self.trim_visited();
                true
            }
        }
    }

    /// Stores the final title of a visited page.
    pub fn record_title(&mut self, url: &str, title: &str) -> bool {
        let title = title.trim();
        if title.is_empty() || !is_indexable(url) {
            return false;
        }
        match self.position(url) {
            Some(index) => {
                let site = &mut self.sites[index];
                if site.title == title {
                    return false;
                }
                site.title = title.to_owned();
                true
            }
            None => self.record_visit(url, title),
        }
    }

    /// Adds a bookmark to the index, keeping it ahead of plain visits.
    pub fn record_bookmark(&mut self, url: &str) -> bool {
        if !is_indexable(url) {
            return false;
        }
        if let Some(index) = self.position(url) {
            let site = &mut self.sites[index];
            if site.origin == Origin::Bookmark {
                return false;
            }
            site.origin = Origin::Bookmark;
            return true;
        }
        let mut site = Site {
            url: url.to_owned(),
            title: String::new(),
            description: String::new(),
            tags: Vec::new(),
            visits: 0,
            origin: Origin::Bookmark,
        };
        site.title = site.host();
        self.sites.push(site);
        true
    }

    /// Drops the least useful visited pages once the cap is reached.
    fn trim_visited(&mut self) {
        let visited = self
            .sites
            .iter()
            .filter(|site| site.origin == Origin::Visited)
            .count();
        if visited <= MAX_VISITED_SITES {
            return;
        }
        if let Some(index) = self
            .sites
            .iter()
            .enumerate()
            .filter(|(_, site)| site.origin == Origin::Visited)
            .min_by_key(|(_, site)| site.visits)
            .map(|(index, _)| index)
        {
            self.sites.remove(index);
        }
    }

    /// Searches the local index and returns the best `limit` results.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        let tokens = tokenize(&fold(query));
        if tokens.is_empty() {
            return Vec::new();
        }
        let phrase = tokens.join(" ");
        let mut hits: Vec<(usize, Hit)> = Vec::new();
        for (order, site) in self.sites.iter().enumerate() {
            let title = fold(&site.title);
            let description = fold(&site.description);
            let host = fold(&site.host());
            let url = fold(&site.url);
            let tags = fold(&site.tags.join(" "));
            let title_words = tokenize(&title);
            let tag_words = tokenize(&tags);

            let mut score = 0i32;
            let mut matched = 0usize;
            for token in &tokens {
                let mut found = false;
                if title_words.iter().any(|word| word == token) {
                    score += 12;
                    found = true;
                } else if token.len() >= 2 && title_words.iter().any(|word| word.starts_with(token))
                {
                    score += 9;
                    found = true;
                }
                if tag_words.iter().any(|word| word == token) {
                    score += 8;
                    found = true;
                } else if token.len() >= 2 && tag_words.iter().any(|word| word.starts_with(token)) {
                    score += 5;
                    found = true;
                }
                if host == *token || host.starts_with(&format!("{token}.")) || host.contains(token)
                {
                    score += 6;
                    found = true;
                }
                if description.contains(token) {
                    score += 3;
                    found = true;
                }
                if url.contains(token) {
                    score += 1;
                    found = true;
                }
                if found {
                    matched += 1;
                }
            }
            if matched == 0 {
                continue;
            }
            // A result matching only part of the query is still offered, but
            // behind the ones matching all of it.
            if matched < tokens.len() {
                score -= 7 * (tokens.len() - matched) as i32;
            }
            if title.contains(&phrase) {
                score += 16;
            }
            if url.contains(&phrase) {
                score += 4;
            }
            // Pages this profile actually uses rank higher.
            score += (site.visits.min(20) as i32) * 3;
            if site.origin == Origin::Bookmark {
                score += 6;
            }
            if score <= 0 {
                continue;
            }
            let snippet = if site.description.is_empty() {
                host.clone()
            } else {
                site.description.clone()
            };
            hits.push((
                order,
                Hit {
                    title: if site.title.is_empty() {
                        site.host()
                    } else {
                        site.title.clone()
                    },
                    host,
                    url: site.url.clone(),
                    snippet,
                    score,
                    personal: site.origin != Origin::Bundled,
                },
            ));
        }
        // Equal scores keep the catalogue order (curated, French-first) so the
        // ranking is stable instead of alphabetical.
        hits.sort_by(|(left_order, left), (right_order, right)| {
            right
                .score
                .cmp(&left.score)
                .then_with(|| left_order.cmp(right_order))
                .then_with(|| left.title.cmp(&right.title))
        });
        hits.truncate(limit.min(MAX_RESULTS));
        hits.into_iter().map(|(_, hit)| hit).collect()
    }

    /// A few sites to suggest when a query finds nothing: the most useful
    /// entries of the catalogue, in curated order.
    pub fn suggestions(&self, limit: usize) -> Vec<Site> {
        self.sites
            .iter()
            .filter(|site| site.origin == Origin::Bundled)
            .take(limit)
            .cloned()
            .collect()
    }
}

/// Only real web pages belong in the index.
fn is_indexable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")) && !lower.contains("kitten://")
}

/// Lowercases and folds the accents used in French, so `meteo` finds `Météo`.
pub fn fold(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for character in text.chars().flat_map(char::to_lowercase) {
        let folded = match character {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'œ' => 'o',
            'æ' => 'a',
            _ => character,
        };
        output.push(folded);
    }
    output
}

/// Splits text into lowercase word tokens (accent folding applied first).
pub fn tokenize(text: &str) -> Vec<String> {
    let folded = fold(text);
    let mut tokens: Vec<String> = Vec::new();
    for token in folded
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
    {
        if !tokens.iter().any(|existing| existing == token) {
            tokens.push(token.to_owned());
        }
    }
    tokens
}

fn bundled_sites() -> Vec<Site> {
    const CATALOGUE: &[(&str, &str, &str, &[&str])] = &[
        (
            "https://fr.wikipedia.org/",
            "Wikipédia",
            "Encyclopédie libre et collaborative.",
            &["encyclopedie", "wiki", "article", "connaissance"],
        ),
        (
            "https://en.wikipedia.org/",
            "Wikipedia (English)",
            "Free collaborative encyclopedia.",
            &["encyclopedia", "wiki", "english"],
        ),
        (
            "https://fr.wiktionary.org/",
            "Wiktionnaire",
            "Dictionnaire libre des définitions et étymologies.",
            &["dictionnaire", "definition", "mot", "langue"],
        ),
        (
            "https://commons.wikimedia.org/",
            "Wikimedia Commons",
            "Images et médias libres.",
            &["image", "photo", "media", "libre"],
        ),
        (
            "https://archive.org/",
            "Internet Archive",
            "Archives du web, livres et logiciels.",
            &["archive", "wayback", "livre", "logiciel"],
        ),
        (
            "https://www.gutenberg.org/",
            "Project Gutenberg",
            "Livres du domaine public à télécharger.",
            &["livre", "roman", "ebook", "lecture"],
        ),
        (
            "https://openlibrary.org/",
            "Open Library",
            "Catalogue de livres ouvert.",
            &["livre", "bibliotheque", "lecture"],
        ),
        (
            "https://github.com/",
            "GitHub",
            "Hébergement de code et projets open source.",
            &["code", "git", "depot", "open source", "projet"],
        ),
        (
            "https://gitlab.com/",
            "GitLab",
            "Dépôts Git et intégration continue.",
            &["code", "git", "ci", "depot"],
        ),
        (
            "https://developer.mozilla.org/",
            "MDN Web Docs",
            "Référence HTML, CSS et JavaScript.",
            &["html", "css", "javascript", "web", "documentation"],
        ),
        (
            "https://doc.rust-lang.org/std/",
            "Rust standard library",
            "Documentation de la bibliothèque standard Rust.",
            &["rust", "documentation", "api", "std"],
        ),
        (
            "https://doc.rust-lang.org/book/",
            "The Rust Book",
            "Apprendre Rust pas à pas.",
            &["rust", "livre", "apprendre", "tutoriel"],
        ),
        (
            "https://crates.io/",
            "crates.io",
            "Paquets et bibliothèques Rust.",
            &["rust", "crate", "paquet", "dependance"],
        ),
        (
            "https://www.rust-lang.org/",
            "Rust",
            "Langage système rapide et sûr.",
            &["rust", "langage", "compilateur"],
        ),
        (
            "https://stackoverflow.com/",
            "Stack Overflow",
            "Questions et réponses de programmation.",
            &["code", "programmation", "erreur", "question"],
        ),
        (
            "https://news.ycombinator.com/",
            "Hacker News",
            "Actualités techniques et startups.",
            &["tech", "actualite", "startup", "forum"],
        ),
        (
            "https://lobste.rs/",
            "Lobsters",
            "Liens techniques choisis par la communauté.",
            &["tech", "lien", "programmation"],
        ),
        (
            "https://www.lemonde.fr/",
            "Le Monde",
            "Journal et actualités françaises.",
            &["actualite", "journal", "presse", "info"],
        ),
        (
            "https://www.francetvinfo.fr/",
            "France Info",
            "Information en continu.",
            &["actualite", "info", "journal", "radio"],
        ),
        (
            "https://www.liberation.fr/",
            "Libération",
            "Journal quotidien français.",
            &["actualite", "journal", "presse"],
        ),
        (
            "https://www.lefigaro.fr/",
            "Le Figaro",
            "Journal quotidien français.",
            &["actualite", "journal", "presse"],
        ),
        (
            "https://www.radiofrance.fr/",
            "Radio France",
            "Radios publiques et podcasts.",
            &["radio", "podcast", "musique", "ecouter"],
        ),
        (
            "https://www.arte.tv/",
            "Arte",
            "Documentaires et culture européenne.",
            &["documentaire", "culture", "video", "tv"],
        ),
        (
            "https://www.youtube.com/",
            "YouTube",
            "Vidéos en ligne.",
            &["video", "musique", "tutoriel", "streaming"],
        ),
        (
            "https://joinpeertube.org/",
            "PeerTube",
            "Vidéos fédérées, sans pistage.",
            &["video", "fediverse", "libre", "sans pistage"],
        ),
        (
            "https://www.twitch.tv/",
            "Twitch",
            "Diffusions en direct.",
            &["stream", "direct", "gaming", "video"],
        ),
        (
            "https://www.reddit.com/",
            "Reddit",
            "Communautés et discussions.",
            &["forum", "discussion", "communaute"],
        ),
        (
            "https://mastodon.social/",
            "Mastodon",
            "Réseau social fédéré.",
            &["social", "fediverse", "microblog"],
        ),
        (
            "https://bsky.app/",
            "Bluesky",
            "Réseau social décentralisé.",
            &["social", "microblog"],
        ),
        (
            "https://www.openstreetmap.org/",
            "OpenStreetMap",
            "Carte du monde libre et itinéraires.",
            &["carte", "plan", "itineraire", "osm", "adresse"],
        ),
        (
            "https://www.meteofrance.com/",
            "Météo-France",
            "Prévisions météo officielles.",
            &["meteo", "prevision", "temperature", "pluie", "neige"],
        ),
        (
            "https://www.sncf-connect.com/",
            "SNCF Connect",
            "Billets et horaires de train.",
            &["train", "billet", "voyage", "sncf", "horaire"],
        ),
        (
            "https://www.blablacar.fr/",
            "BlaBlaCar",
            "Covoiturage entre particuliers.",
            &["covoiturage", "voyage", "trajet"],
        ),
        (
            "https://www.leboncoin.fr/",
            "leboncoin",
            "Petites annonces entre particuliers.",
            &["annonce", "vente", "achat", "occasion"],
        ),
        (
            "https://www.vinted.fr/",
            "Vinted",
            "Vêtements et objets d'occasion.",
            &["vetement", "occasion", "mode", "achat"],
        ),
        (
            "https://www.amazon.fr/",
            "Amazon",
            "Boutique en ligne.",
            &["achat", "boutique", "shopping", "livre"],
        ),
        (
            "https://www.deezer.com/",
            "Deezer",
            "Musique en streaming.",
            &["musique", "streaming", "playlist"],
        ),
        (
            "https://open.spotify.com/",
            "Spotify",
            "Musique et podcasts en streaming.",
            &["musique", "streaming", "podcast"],
        ),
        (
            "https://www.netflix.com/",
            "Netflix",
            "Films et séries en streaming.",
            &["film", "serie", "video", "streaming"],
        ),
        (
            "https://www.allocine.fr/",
            "AlloCiné",
            "Cinéma, séances et séries.",
            &["cinema", "film", "serie", "seance"],
        ),
        (
            "https://www.imdb.com/",
            "IMDb",
            "Base de données du cinéma.",
            &["cinema", "film", "serie", "acteur"],
        ),
        (
            "https://arxiv.org/",
            "arXiv",
            "Prépublications scientifiques.",
            &["science", "recherche", "papier", "physique", "maths"],
        ),
        (
            "https://hal.science/",
            "HAL",
            "Archives ouvertes françaises.",
            &["science", "publication", "recherche", "these"],
        ),
        (
            "https://pubmed.ncbi.nlm.nih.gov/",
            "PubMed",
            "Articles de médecine et biologie.",
            &["medecine", "sante", "article", "recherche"],
        ),
        (
            "https://www.service-public.fr/",
            "Service-public.fr",
            "Démarches administratives françaises.",
            &["administration", "demarche", "droit", "papier", "caf"],
        ),
        (
            "https://www.impots.gouv.fr/",
            "Impots.gouv.fr",
            "Déclaration et paiement des impôts.",
            &["impot", "fiscalite", "declaration", "taxe"],
        ),
        (
            "https://www.ameli.fr/",
            "Ameli",
            "Assurance maladie en ligne.",
            &["sante", "remboursement", "secu", "carte vitale"],
        ),
        (
            "https://www.doctolib.fr/",
            "Doctolib",
            "Prendre rendez-vous chez un médecin.",
            &["medecin", "rendez-vous", "sante", "dentiste"],
        ),
        (
            "https://www.insee.fr/",
            "Insee",
            "Statistiques officielles françaises.",
            &["statistique", "economie", "population", "chiffre"],
        ),
        (
            "https://www.data.gouv.fr/",
            "data.gouv.fr",
            "Données publiques ouvertes.",
            &["donnee", "open data", "jeu de donnees"],
        ),
        (
            "https://www.legifrance.gouv.fr/",
            "Légifrance",
            "Lois, codes et textes officiels.",
            &["loi", "droit", "code", "texte", "juridique"],
        ),
        (
            "https://www.npmjs.com/",
            "npm",
            "Paquets JavaScript et Node.",
            &["javascript", "node", "paquet", "dependance"],
        ),
        (
            "https://pypi.org/",
            "PyPI",
            "Paquets Python.",
            &["python", "paquet", "dependance"],
        ),
        (
            "https://docs.python.org/3/",
            "Python documentation",
            "Documentation officielle de Python.",
            &["python", "documentation", "tutoriel"],
        ),
        (
            "https://hub.docker.com/",
            "Docker Hub",
            "Images de conteneurs.",
            &["docker", "conteneur", "image", "devops"],
        ),
        (
            "https://kubernetes.io/docs/",
            "Kubernetes documentation",
            "Documentation de Kubernetes.",
            &["kubernetes", "conteneur", "devops", "documentation"],
        ),
        (
            "https://www.notion.so/",
            "Notion",
            "Notes, documents et bases de données.",
            &["note", "document", "wiki", "organisation"],
        ),
        (
            "https://excalidraw.com/",
            "Excalidraw",
            "Schémas à main levée.",
            &["schema", "dessin", "diagramme", "croquis"],
        ),
        (
            "https://www.figma.com/",
            "Figma",
            "Design d'interface et maquettes.",
            &["design", "maquette", "ui", "prototype"],
        ),
        (
            "https://www.deepl.com/translator",
            "DeepL Traduction",
            "Traduction de textes.",
            &["traduction", "traduire", "langue"],
        ),
        (
            "https://www.linguee.fr/",
            "Linguee",
            "Traduction en contexte.",
            &["traduction", "dictionnaire", "langue"],
        ),
        (
            "https://duckduckgo.com/",
            "DuckDuckGo",
            "Moteur de recherche alternatif.",
            &["recherche", "moteur", "web"],
        ),
        (
            "https://search.brave.com/",
            "Brave Search",
            "Moteur de recherche indépendant.",
            &["recherche", "moteur", "web"],
        ),
        (
            "https://www.qwant.com/",
            "Qwant",
            "Moteur de recherche européen.",
            &["recherche", "moteur", "web"],
        ),
    ];
    CATALOGUE
        .iter()
        .map(|(url, title, description, tags)| Site::bundled(url, title, description, tags))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_catalogue_is_usable() {
        let index = Index::bundled();
        assert!(index.len() >= 40, "only {} sites", index.len());
        let mut urls: Vec<&str> = index.sites.iter().map(|site| site.url.as_str()).collect();
        let before = urls.len();
        urls.sort_unstable();
        urls.dedup();
        assert_eq!(urls.len(), before, "duplicate url in the catalogue");
        assert!(index
            .sites
            .iter()
            .all(|site| site.url.starts_with("https://")));
    }

    #[test]
    fn a_title_match_beats_a_description_match() {
        let index = Index::bundled();
        let hits = index.search("météo", 5);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].host, "meteofrance.com");
    }

    #[test]
    fn accents_and_prefixes_are_folded() {
        let index = Index::bundled();
        assert_eq!(index.search("meteo", 3)[0].host, "meteofrance.com");
        assert_eq!(index.search("wikip", 3)[0].host, "fr.wikipedia.org");
        assert!(!index.search("legifrance lo", 3).is_empty());
    }

    #[test]
    fn a_multi_word_query_ranks_the_exact_site_first() {
        let index = Index::bundled();
        let hits = index.search("rust book", 5);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].host, "doc.rust-lang.org");
        assert!(hits.iter().any(|hit| hit.url.contains("/book/")));
    }

    #[test]
    fn unknown_words_return_nothing() {
        let index = Index::bundled();
        assert!(index.search("zzzqxv", 5).is_empty());
        assert!(index.search("   ", 5).is_empty());
    }

    #[test]
    fn visits_rank_a_personal_page_above_the_catalogue() {
        let mut index = Index::bundled();
        index.record_visit("https://example.org/rust-notes", "");
        for _ in 0..5 {
            index.record_visit("https://example.org/rust-notes", "Mes notes Rust");
        }
        let hits = index.search("rust", 5);
        assert_eq!(hits[0].url, "https://example.org/rust-notes");
        assert!(hits[0].personal);
        assert_eq!(index.search("rust", 5)[0].title, "Mes notes Rust");
    }

    #[test]
    fn visits_are_deduplicated_and_titles_follow() {
        let mut index = Index::default();
        assert!(index.record_visit("https://a.example/page", ""));
        assert!(index.record_visit("https://a.example/page", ""));
        assert_eq!(
            index.len(),
            1,
            "repeat visits update instead of duplicating"
        );
        assert!(index.record_title("https://a.example/page", "Titre final"));
        assert_eq!(index.sites[0].title, "Titre final");
        assert_eq!(index.sites[0].visits, 2);
        assert!(!index.record_visit("kitten://home", "Accueil"));
        assert!(!index.record_visit("ftp://a.example/", "FTP"));
    }

    #[test]
    fn bookmarks_outrank_plain_visits() {
        let mut index = Index::default();
        index.record_visit("https://a.example/", "A");
        index.record_visit("https://b.example/", "B");
        index.record_bookmark("https://b.example/");
        let hits = index.search("example", 5);
        assert_eq!(hits[0].url, "https://b.example/");
        assert_eq!(index.sites[1].origin, Origin::Bookmark);
    }

    #[test]
    fn merging_keeps_user_entries_and_adds_new_catalogue_sites() {
        let mut index = Index::default();
        index.record_visit("https://mine.example/", "Mon site");
        let merged = index.merged_with_bundled();
        assert!(merged
            .sites
            .iter()
            .any(|site| site.url == "https://mine.example/"));
        assert!(merged.len() >= Index::bundled().len());
        let remerged = merged.clone().merged_with_bundled();
        assert_eq!(remerged.len(), merged.len());
    }

    #[test]
    fn the_index_round_trips_through_json() {
        let mut index = Index::bundled();
        index.record_visit("https://a.example/", "A");
        let json = serde_json::to_string(&index).unwrap();
        let decoded: Index = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, index);
    }

    #[test]
    fn results_are_capped() {
        let index = Index::bundled();
        assert!(index.search("a", 500).len() <= MAX_RESULTS);
    }
}
