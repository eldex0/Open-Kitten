//! Kitten Search, local edition: an inverted index with BM25 ranking.
//!
//! The engine ships a curated catalogue, indexes the text of the pages you
//! visit and answers every query on this machine. Documents are tokenised
//! (accent folding, stop words, light stemming) into weighted term bags; an
//! inverted index maps each term to `(document, term frequency)` postings and
//! BM25 ranks the candidates. Prefix expansion, quoted phrases and the
//! `site:` / `intitle:` operators work without any network access.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

/// How many pages visited in this profile are kept in the index.
pub const MAX_VISITED_SITES: usize = 2000;
/// How many results a query returns at most.
pub const MAX_RESULTS: usize = 20;
/// How many characters of a page body are indexed.
pub const MAX_BODY_CHARS: usize = 2000;
/// BM25 term-frequency saturation.
const K1: f64 = 1.2;
/// BM25 length normalisation.
const B: f64 = 0.75;
/// Weight of a prefix expansion relative to an exact term.
const PREFIX_WEIGHT: f64 = 0.65;
/// How many indexed terms one query token may expand to.
const MAX_EXPANSIONS: usize = 24;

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

/// One indexed document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Extracted page text, whitespace-collapsed and truncated.
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub visits: u32,
    #[serde(default)]
    pub origin: Origin,
}

impl Document {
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

    /// Everything a phrase or operator may match against.
    fn searchable_text(&self) -> String {
        format!("{} {} {}", self.title, self.description, self.body)
    }
}

impl PartialEq for Index {
    /// Two indexes are equal when they hold the same documents; the inverted
    /// index is derived state and is rebuilt from them.
    fn eq(&self, other: &Self) -> bool {
        self.documents == other.documents
    }
}

/// A ranked search result.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub title: String,
    pub host: String,
    pub url: String,
    pub snippet: String,
    pub score: f64,
    pub personal: bool,
}

/// Size and vocabulary of the index, for `kitten://index`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Stats {
    pub documents: usize,
    pub terms: usize,
    pub average_length: f64,
}

/// Term postings and document lengths: the inverted index itself.
#[derive(Debug, Clone, Default, PartialEq)]
struct Postings {
    /// term → `(document position, weighted term frequency)`
    terms: BTreeMap<String, Vec<(u32, u16)>>,
    lengths: Vec<u32>,
    total_length: u64,
}

/// Documents plus their inverted index.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Index {
    /// Serialised documents. Older profiles used `sites`, hence the alias.
    #[serde(default, alias = "sites")]
    documents: Vec<Document>,
    #[serde(skip)]
    postings: Postings,
}

impl Index {
    /// The catalogue that ships with the browser.
    pub fn bundled() -> Index {
        let mut index = Index::default();
        for document in bundled_documents() {
            index.insert(document);
        }
        index
    }

    /// Adds every bundled entry missing from this index, so an upgraded binary
    /// brings new sites without dropping the user's own entries.
    pub fn merged_with_bundled(mut self) -> Index {
        let mut known: HashSet<_> = self.documents.iter().map(|doc| doc.url.clone()).collect();
        for document in bundled_documents() {
            if known.insert(document.url.clone()) {
                self.insert(document);
            }
        }
        self
    }

    /// Rebuilds the inverted index from the documents (after deserialising).
    pub fn rebuild(&mut self) {
        let mut postings = Postings::default();
        for (position, document) in self.documents.iter().enumerate() {
            let bag = document_bag(document);
            let length: u32 = bag.values().map(|weight| *weight as u32).sum();
            postings.lengths.push(length);
            postings.total_length += length as u64;
            for (term, frequency) in bag {
                postings
                    .terms
                    .entry(term)
                    .or_default()
                    .push((position as u32, frequency));
            }
        }
        self.postings = postings;
    }

    /// Number of indexed documents.
    pub fn len(&self) -> usize {
        self.documents.len()
    }

    /// Whether the index knows no document at all.
    pub fn is_empty(&self) -> bool {
        self.documents.is_empty()
    }

    /// Every indexed document (used by `kitten://index`).
    pub fn documents(&self) -> &[Document] {
        &self.documents
    }

    /// Index vocabulary and size.
    pub fn stats(&self) -> Stats {
        let count = self.documents.len();
        Stats {
            documents: count,
            terms: self.postings.terms.len(),
            average_length: if count == 0 {
                0.0
            } else {
                self.postings.total_length as f64 / count as f64
            },
        }
    }

    fn position(&self, url: &str) -> Option<usize> {
        self.documents
            .iter()
            .position(|document| document.url == url)
    }

    fn insert(&mut self, document: Document) {
        let position = self.documents.len() as u32;
        let bag = document_bag(&document);
        let length: u32 = bag.values().map(|weight| *weight as u32).sum();
        self.postings.lengths.push(length);
        self.postings.total_length += length as u64;
        for (term, frequency) in bag {
            self.postings
                .terms
                .entry(term)
                .or_default()
                .push((position, frequency));
        }
        self.documents.push(document);
    }

    /// Replaces a document and keeps the inverted index consistent.
    fn replace(&mut self, position: usize, document: Document) {
        let old_bag = document_bag(&self.documents[position]);
        let old_length: u32 = old_bag.values().map(|weight| *weight as u32).sum();
        self.postings.total_length = self.postings.total_length.saturating_sub(old_length as u64);
        for term in old_bag.keys() {
            let empty = match self.postings.terms.get_mut(term) {
                Some(list) => {
                    list.retain(|(document, _)| *document != position as u32);
                    list.is_empty()
                }
                None => false,
            };
            if empty {
                self.postings.terms.remove(term);
            }
        }
        let bag = document_bag(&document);
        let length: u32 = bag.values().map(|weight| *weight as u32).sum();
        if let Some(slot) = self.postings.lengths.get_mut(position) {
            *slot = length;
        }
        self.postings.total_length += length as u64;
        for (term, frequency) in bag {
            self.postings
                .terms
                .entry(term)
                .or_default()
                .push((position as u32, frequency));
        }
        self.documents[position] = document;
    }

    /// Records a visit; returns `true` when the index changed.
    pub fn record_visit(&mut self, url: &str, title: &str) -> bool {
        if !is_indexable(url) {
            return false;
        }
        let title = title.trim();
        match self.position(url) {
            Some(position) => {
                let mut document = self.documents[position].clone();
                document.visits = document.visits.saturating_add(1);
                if !title.is_empty()
                    && (document.title.is_empty() || document.origin == Origin::Visited)
                {
                    document.title = title.to_owned();
                }
                if document.origin == Origin::Bundled && document.visits > 3 {
                    document.origin = Origin::Visited;
                }
                self.replace(position, document);
                true
            }
            None => {
                let mut document = Document {
                    url: url.to_owned(),
                    title: title.to_owned(),
                    description: String::new(),
                    body: String::new(),
                    tags: Vec::new(),
                    visits: 1,
                    origin: Origin::Visited,
                };
                if document.title.is_empty() {
                    document.title = document.host();
                }
                self.insert(document);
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
            Some(position) => {
                let mut document = self.documents[position].clone();
                if document.title == title {
                    return false;
                }
                document.title = title.to_owned();
                self.replace(position, document);
                true
            }
            None => self.record_visit(url, title),
        }
    }

    /// Indexes the text of a visited page.
    pub fn record_page(&mut self, url: &str, title: &str, body: &str) -> bool {
        if !is_indexable(url) {
            return false;
        }
        let body = normalize_text(body, MAX_BODY_CHARS);
        let title = title.trim();
        if body.is_empty() && title.is_empty() {
            return false;
        }
        match self.position(url) {
            Some(position) => {
                let mut document = self.documents[position].clone();
                if !title.is_empty() && document.title != title {
                    document.title = title.to_owned();
                }
                if !body.is_empty() && document.body != body {
                    document.body = body;
                }
                if document.description.is_empty() && !document.body.is_empty() {
                    document.description = summarize(&document.body, 180);
                }
                if document.origin == Origin::Bundled {
                    document.origin = Origin::Visited;
                }
                self.replace(position, document);
                true
            }
            None => {
                let body = body;
                let mut document = Document {
                    url: url.to_owned(),
                    title: title.to_owned(),
                    description: String::new(),
                    body,
                    tags: Vec::new(),
                    visits: 1,
                    origin: Origin::Visited,
                };
                if document.title.is_empty() {
                    document.title = document.host();
                }
                document.description = summarize(&document.body, 180);
                self.insert(document);
                self.trim_visited();
                true
            }
        }
    }

    /// Adds a bookmark to the index, keeping it ahead of plain visits.
    pub fn record_bookmark(&mut self, url: &str) -> bool {
        if !is_indexable(url) {
            return false;
        }
        if let Some(position) = self.position(url) {
            let mut document = self.documents[position].clone();
            if document.origin == Origin::Bookmark {
                return false;
            }
            document.origin = Origin::Bookmark;
            self.replace(position, document);
            return true;
        }
        let mut document = Document {
            url: url.to_owned(),
            title: String::new(),
            description: String::new(),
            body: String::new(),
            tags: Vec::new(),
            visits: 0,
            origin: Origin::Bookmark,
        };
        document.title = document.host();
        self.insert(document);
        true
    }

    /// Forgets one visited page. Bundled entries and bookmarks are kept, and
    /// `false` means the page was not an ordinary visit.
    pub fn forget_visit(&mut self, url: &str) -> bool {
        let Some(position) = self.position(url) else {
            return false;
        };
        if self.documents[position].origin != Origin::Visited {
            return false;
        }
        self.documents.remove(position);
        self.rebuild();
        true
    }

    /// Removes the bookmark mark from a page: it stays as a visited page when
    /// it has been visited, and leaves the index otherwise.
    pub fn forget_bookmark(&mut self, url: &str) -> bool {
        let Some(position) = self.position(url) else {
            return false;
        };
        if self.documents[position].origin != Origin::Bookmark {
            return false;
        }
        if self.documents[position].visits == 0 {
            self.documents.remove(position);
            self.rebuild();
        } else {
            let mut document = self.documents[position].clone();
            document.origin = Origin::Visited;
            self.replace(position, document);
        }
        true
    }

    /// Drops visited pages, keeping the bundled catalogue and bookmarks.
    pub fn forget_visits(&mut self) {
        self.documents
            .retain(|document| document.origin == Origin::Bookmark);
        for bookmark in &mut self.documents {
            bookmark.visits = 0;
            bookmark.body.clear();
            bookmark.description.clear();
        }
        self.rebuild();
        *self = std::mem::take(self).merged_with_bundled();
    }

    /// Drops the least useful visited pages once the cap is reached.
    fn trim_visited(&mut self) {
        let visited = self
            .documents
            .iter()
            .filter(|document| document.origin == Origin::Visited)
            .count();
        if visited <= MAX_VISITED_SITES {
            return;
        }
        if let Some(position) = self
            .documents
            .iter()
            .enumerate()
            .filter(|(_, document)| document.origin == Origin::Visited)
            .min_by_key(|(_, document)| document.visits)
            .map(|(position, _)| position)
        {
            self.documents.remove(position);
            self.rebuild();
        }
    }

    /// Answers a query from the inverted index, ranked with BM25.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        let parsed = ParsedQuery::parse(query);
        if parsed.is_empty() || self.documents.is_empty() {
            return Vec::new();
        }
        let count = self.documents.len() as f64;
        let average_length = if self.postings.total_length == 0 {
            1.0
        } else {
            self.postings.total_length as f64 / count
        };
        let query_host = query.trim().trim_end_matches('.').trim_start_matches("www.");

        let mut scores: HashMap<usize, f64> = HashMap::new();
        for term in parsed.terms.iter().chain(parsed.title_terms.iter()) {
            self.score_term(term, 1.0, &mut scores, average_length);
        }
        // A query made only of filters (a quoted phrase, `site:`) still needs
        // candidates: every document, kept or rejected by the filters below.
        if parsed.terms.is_empty() && parsed.title_terms.is_empty() {
            for position in 0..self.documents.len() {
                scores.insert(position, 1.0);
            }
        }

        let excluded: HashSet<_> = parsed.excluded_terms.iter()
            .filter_map(|term| self.postings.terms.get(term))
            .flatten()
            .map(|&(position, _)| position as usize)
            .collect();
        let mut hits: Vec<(usize, Hit)> = Vec::new();
        for (position, base) in scores {
            if excluded.contains(&position) {
                continue;
            }
            let document = &self.documents[position];
            let host = document.host();
            if let Some(site) = &parsed.site {
                let host = fold(&host);
                if !(host == *site || host.ends_with(&format!(".{site}"))) {
                    continue;
                }
            }
            if !parsed.title_terms.is_empty() {
                let title_terms = terms_for_text(&document.title);
                let all_present = parsed
                    .title_terms
                    .iter()
                    .all(|wanted| title_terms.iter().any(|term| term.starts_with(wanted)));
                if !all_present {
                    continue;
                }
            }
            if !parsed.phrases.is_empty() {
                let text = fold(&document.searchable_text());
                if !parsed.phrases.iter().all(|phrase| text.contains(phrase)) {
                    continue;
                }
            }
            let mut score = base;
            // Host-only seeds broaden coverage while curated and personal
            // pages still lead general queries with richer matching content.
            if document.origin == Origin::Bundled
                && document.tags.is_empty()
                && document.description.is_empty()
                && document.title == host
                && !query_host.eq_ignore_ascii_case(&host)
            {
                score *= 0.2;
            }
            score += parsed.phrases.len() as f64 * 4.0;
            // A page whose title the query covers almost entirely is the page
            // the user means: this is what puts `wikipédia` on fr.wikipedia
            // rather than on the longer English title.
            let title_terms = terms_for_text(&document.title);
            if !title_terms.is_empty() && !parsed.terms.is_empty() {
                let covered = title_terms
                    .iter()
                    .filter(|term| {
                        parsed
                            .terms
                            .iter()
                            .any(|query| term.starts_with(query.as_str()))
                    })
                    .count();
                score *= 1.0 + 0.25 * (covered as f64 / title_terms.len() as f64);
            }
            // Pages this profile actually uses rank higher.
            score *= 1.0 + 0.04 * document.visits.min(20) as f64;
            if document.origin == Origin::Bookmark {
                score += 1.5;
            }
            if score <= 0.0 {
                continue;
            }
            hits.push((
                position,
                Hit {
                    title: if document.title.is_empty() {
                        document.host()
                    } else {
                        document.title.clone()
                    },
                    host: fold(&host),
                    url: document.url.clone(),
                    snippet: snippet_for(document, &parsed.terms),
                    score,
                    personal: document.origin != Origin::Bundled,
                },
            ));
        }
        hits.sort_by(|(left_position, left), (right_position, right)| {
            right
                .score
                .partial_cmp(&left.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    self.documents[*right_position]
                        .visits
                        .cmp(&self.documents[*left_position].visits)
                })
                .then_with(|| left_position.cmp(right_position))
        });
        hits.truncate(limit.min(MAX_RESULTS));
        hits.into_iter().map(|(_, hit)| hit).collect()
    }

    /// Scores every posting of one term (or of its prefix expansions).
    fn score_term(
        &self,
        token: &str,
        weight: f64,
        scores: &mut HashMap<usize, f64>,
        average_length: f64,
    ) {
        if let Some(list) = self.postings.terms.get(token) {
            self.add_posting_scores(list, weight, scores, average_length);
            return;
        }
        let expansions = self
            .postings
            .terms
            .range::<str, _>((std::ops::Bound::Included(token), std::ops::Bound::Unbounded))
            .take_while(|(term, _)| term.starts_with(token))
            .take(MAX_EXPANSIONS);
        for (_, list) in expansions {
            self.add_posting_scores(list, weight * PREFIX_WEIGHT, scores, average_length);
        }
    }

    fn add_posting_scores(
        &self,
        list: &[(u32, u16)],
        weight: f64,
        scores: &mut HashMap<usize, f64>,
        average_length: f64,
    ) {
        let document_count = self.documents.len() as f64;
        let frequency = list.len() as f64;
        let idf = (((document_count - frequency + 0.5) / (frequency + 0.5)) + 1.0).ln();
        for (position, term_frequency) in list {
            let length = self
                .postings
                .lengths
                .get(*position as usize)
                .copied()
                .unwrap_or(0) as f64;
            let tf = *term_frequency as f64;
            let score =
                idf * (tf * (K1 + 1.0)) / (tf + K1 * (1.0 - B + B * length / average_length));
            *scores.entry(*position as usize).or_insert(0.0) += score * weight;
        }
    }

    /// A few sites to suggest when a query finds nothing: the most useful
    /// entries of the catalogue, in curated order.
    pub fn suggestions(&self, limit: usize) -> Vec<Document> {
        self.documents
            .iter()
            .filter(|document| document.origin == Origin::Bundled)
            .take(limit)
            .cloned()
            .collect()
    }
}

/// A query broken into its parts.
#[derive(Debug, Default, PartialEq)]
struct ParsedQuery {
    terms: Vec<String>,
    excluded_terms: Vec<String>,
    phrases: Vec<String>,
    site: Option<String>,
    title_terms: Vec<String>,
}

impl ParsedQuery {
    fn parse(query: &str) -> ParsedQuery {
        let mut parsed = ParsedQuery::default();
        let mut rest = query.to_owned();
        while let Some(open) = rest.find('"') {
            let Some(close) = rest[open + 1..].find('"') else {
                break;
            };
            let phrase = rest[open + 1..open + 1 + close].to_owned();
            let folded = fold(&phrase)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !folded.is_empty() {
                parsed.phrases.push(folded);
            }
            rest.replace_range(open..open + close + 2, " ");
        }
        for raw in rest.split_whitespace() {
            if let Some(excluded) = raw.strip_prefix('-') {
                parsed.excluded_terms.extend(terms_for_text(excluded));
                continue;
            }
            let lower = raw.to_lowercase();
            if let Some(site) = lower.strip_prefix("site:") {
                let site = fold(site.trim().trim_start_matches("www.").trim_end_matches('/'));
                if !site.is_empty() {
                    parsed.site = Some(site);
                }
                continue;
            }
            if let Some(rest) = lower.strip_prefix("intitle:") {
                for term in terms_for_text(rest) {
                    if !parsed.title_terms.contains(&term) {
                        parsed.title_terms.push(term);
                    }
                }
                continue;
            }
            for term in terms_for_text(raw) {
                if !parsed.terms.contains(&term) {
                    parsed.terms.push(term);
                }
            }
        }
        parsed
    }

    fn is_empty(&self) -> bool {
        self.terms.is_empty()
            && self.phrases.is_empty()
            && self.title_terms.is_empty()
            && self.site.is_none()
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

/// Splits text into folded word tokens (duplicates kept, so term frequencies
/// are meaningful).
pub fn tokenize(text: &str) -> Vec<String> {
    fold(text)
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Indexable terms of a text: folded, stemmed, stop words removed.
pub fn terms_for_text(text: &str) -> Vec<String> {
    tokenize(text)
        .into_iter()
        .map(|token| stem(&token))
        .filter(|token| token.len() > 1 && !is_stop_word(token))
        .collect()
}

/// Weighted bag of terms for one document (title, tags and host count more).
fn document_bag(document: &Document) -> HashMap<String, u16> {
    let mut bag: HashMap<String, u16> = HashMap::new();
    add_terms(&mut bag, &document.title, 3);
    add_terms(&mut bag, &document.tags.join(" "), 2);
    add_terms(&mut bag, &document.host(), 2);
    add_terms(&mut bag, &document.description, 1);
    add_terms(&mut bag, &document.body, 1);
    bag
}

fn add_terms(bag: &mut HashMap<String, u16>, text: &str, weight: u16) {
    for term in terms_for_text(text) {
        let slot = bag.entry(term).or_insert(0);
        *slot = slot.saturating_add(weight);
    }
}

/// Very light French/English stemmer: plurals and the most common suffixes.
fn stem(token: &str) -> String {
    for suffix in ["ements", "ement", "ations", "ation", "iques", "ique"] {
        if token.len() >= suffix.len() + 4 && token.ends_with(suffix) {
            return token[..token.len() - suffix.len()].to_owned();
        }
    }
    for suffix in ["euses", "euse", "eurs", "eur", "ies"] {
        if token.len() >= suffix.len() + 3 && token.ends_with(suffix) {
            return token[..token.len() - suffix.len()].to_owned();
        }
    }
    if token.len() >= 4
        && token.ends_with('s')
        && !token.ends_with("ss")
        && !token.ends_with("us")
        && !token.ends_with("is")
    {
        return token[..token.len() - 1].to_owned();
    }
    token.to_owned()
}

fn is_stop_word(token: &str) -> bool {
    const STOP_WORDS: &[&str] = &[
        "a", "au", "aux", "avec", "ce", "ces", "cet", "cette", "dans", "de", "des", "du", "elle",
        "en", "est", "et", "eu", "il", "ils", "je", "la", "le", "les", "leur", "lui", "ma", "mais",
        "me", "mes", "mon", "ne", "nos", "notre", "nous", "on", "ou", "par", "pas", "pour", "que",
        "qui", "sa", "se", "ses", "son", "sont", "sur", "ta", "te", "tes", "toi", "ton", "tu",
        "un", "une", "vos", "votre", "vous", "y", "an", "and", "are", "as", "at", "be", "been",
        "by", "for", "from", "has", "have", "he", "her", "his", "in", "is", "it", "its", "of",
        "on", "or", "she", "that", "the", "their", "them", "then", "these", "they", "this",
        "those", "to", "was", "were", "what", "when", "where", "which", "who", "will", "with",
        "you", "your",
    ];
    STOP_WORDS.contains(&token)
}

/// Collapses whitespace and truncates on a character boundary.
fn normalize_text(text: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    truncate(&collapsed, max_chars)
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let mut output: String = text.chars().take(max_chars).collect();
    if let Some(position) = output.rfind(' ') {
        output.truncate(position);
    }
    output
}

fn summarize(text: &str, max_chars: usize) -> String {
    truncate(text, max_chars)
}

/// A window of the page text around the first matching terms.
fn snippet_for(document: &Document, terms: &[String]) -> String {
    let source = if document.body.trim().is_empty() {
        document.description.as_str()
    } else {
        document.body.as_str()
    };
    if source.trim().is_empty() {
        return document.host();
    }
    let words: Vec<&str> = source.split_whitespace().collect();
    if terms.is_empty() || words.len() <= 26 {
        return truncate(&words.join(" "), 240);
    }
    let window = 26usize;
    let mut best_start = 0usize;
    let mut best_matches = 0usize;
    let mut start = 0usize;
    while start < words.len() {
        let end = (start + window).min(words.len());
        let chunk = fold(&words[start..end].join(" "));
        let matches = terms
            .iter()
            .filter(|term| chunk.contains(term.as_str()))
            .count();
        if matches > best_matches {
            best_matches = matches;
            best_start = start;
        }
        if end == words.len() {
            break;
        }
        start += 6;
    }
    let end = (best_start + window).min(words.len());
    let mut snippet = words[best_start..end].join(" ");
    if best_start > 0 {
        snippet.insert_str(0, "… ");
    }
    if end < words.len() {
        snippet.push_str(" …");
    }
    truncate(&snippet, 240)
}

fn bundled_documents() -> Vec<Document> {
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
    let mut documents: Vec<_> = CATALOGUE
        .iter()
        .map(|(url, title, description, tags)| Document {
            url: (*url).to_owned(),
            title: (*title).to_owned(),
            description: (*description).to_owned(),
            body: String::new(),
            tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            visits: 0,
            origin: Origin::Bundled,
        })
        .collect();
    let mut domains: HashSet<String> = documents.iter().map(Document::host).collect();
    // The distributed snapshot contains domains only. Page text is added
    // locally when the user visits a page, with no background crawling.
    for domain in include_str!("netapi-domains.txt").lines() {
        if domains.insert(domain.to_owned()) {
            documents.push(Document {
                url: format!("https://{domain}/"),
                title: domain.to_owned(),
                description: String::new(),
                body: String::new(),
                tags: Vec::new(),
                visits: 0,
                origin: Origin::Bundled,
            });
        }
    }
    documents
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(url: &str, title: &str, body: &str) -> Document {
        Document {
            url: url.to_owned(),
            title: title.to_owned(),
            description: String::new(),
            body: body.to_owned(),
            tags: Vec::new(),
            visits: 0,
            origin: Origin::Visited,
        }
    }

    #[test]
    fn the_bundled_catalogue_is_usable() {
        let index = Index::bundled();
        let unique: HashSet<_> = index.documents().iter().map(Document::host).collect();
        assert!(unique.len() >= 10_000, "only {} unique domains", unique.len());
        assert!(index.search("site:kas.de", 3).iter().any(|hit| hit.host == "kas.de"));
        let mut urls: Vec<&str> = index
            .documents()
            .iter()
            .map(|doc| doc.url.as_str())
            .collect();
        let before = urls.len();
        urls.sort_unstable();
        urls.dedup();
        assert_eq!(urls.len(), before, "duplicate url in the catalogue");
        assert!(index
            .documents()
            .iter()
            .all(|document| document.url.starts_with("https://")));
        assert!(index.stats().terms > 200, "vocabulary {:?}", index.stats());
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
    fn stemming_meets_the_index() {
        let mut index = Index::default();
        index.insert(doc(
            "https://a.example/",
            "Vidéos de cuisine",
            "Des vidéos et des recettes.",
        ));
        assert_eq!(index.search("video", 5).len(), 1);
        assert_eq!(index.search("recette", 5).len(), 1);
    }

    #[test]
    fn rare_terms_outrank_common_ones() {
        let mut index = Index::default();
        for position in 0..5 {
            index.insert(doc(
                &format!("https://common{position}.example/"),
                "Rust tutorial",
                "A page about rust and programming.",
            ));
        }
        index.insert(doc(
            "https://rare.example/",
            "Rust borrow checker",
            "Explains the borrow checker rule.",
        ));
        index.insert(doc(
            "https://noise.example/",
            "Cooking",
            "Nothing technical here.",
        ));
        let hits = index.search("borrow", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://rare.example/");
        let rust = index.search("rust", 10);
        assert_eq!(
            rust.len(),
            6,
            "five common pages plus the borrow checker page"
        );
        assert!(rust.iter().all(|hit| hit.score > 0.0));
    }

    #[test]
    fn the_title_field_weighs_more_than_the_body() {
        let mut index = Index::default();
        index.insert(doc(
            "https://title.example/",
            "Météo Paris",
            "Prévisions pour la semaine.",
        ));
        index.insert(doc(
            "https://body.example/",
            "Journal du jour",
            "Un long article qui parle de la météo en passant.",
        ));
        let hits = index.search("meteo", 5);
        assert_eq!(hits[0].url, "https://title.example/");
        assert!(hits[0].score > hits[1].score);
    }

    #[test]
    fn quoted_phrases_must_appear_together() {
        let mut index = Index::default();
        index.insert(doc(
            "https://a.example/",
            "Le chat noir dort",
            "Une histoire de chat.",
        ));
        index.insert(doc(
            "https://b.example/",
            "Le chien noir dort",
            "Une histoire de chien.",
        ));
        let hits = index.search("\"chat noir\"", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://a.example/");
        assert!(index.search("\"chien blanc\"", 5).is_empty());
    }

    #[test]
    fn excluded_words_filter_ranked_results() {
        let mut index = Index::default();
        index.insert(doc("https://a.example/", "Rust tutorial", "Get started."));
        index.insert(doc("https://b.example/", "Rust guide", "A guide for Windows."));
        let hits = index.search("rust -windows", 10);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://a.example/");
        assert!(index.search("-windows", 10).is_empty());
    }

    #[test]
    fn site_and_intitle_operators_filter() {
        let mut index = Index::default();
        index.insert(doc("https://docs.rust-lang.org/book/", "Le livre Rust", ""));
        index.insert(doc(
            "https://blog.example/rust/",
            "Un article",
            "Rust partout.",
        ));
        let hits = index.search("site:rust-lang.org", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://docs.rust-lang.org/book/");
        let titled = index.search("intitle:livre rust", 5);
        assert_eq!(titled.len(), 1);
        assert_eq!(titled[0].url, "https://docs.rust-lang.org/book/");
    }

    #[test]
    fn stop_words_alone_find_nothing() {
        let index = Index::bundled();
        assert!(index.search("le la les de du", 5).is_empty());
        assert!(index.search("the and of", 5).is_empty());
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
        assert_eq!(hits[0].title, "Mes notes Rust");
    }

    #[test]
    fn page_text_is_indexed_and_searchable() {
        let mut index = Index::default();
        index.record_visit("https://blog.example/git", "");
        assert!(index.record_page(
            "https://blog.example/git",
            "Comprendre git rebase",
            "Le rebase réécrit l'historique. Utilisez le rebase interactif pour nettoyer une branche.",
        ));
        let hits = index.search("rebase interactif", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://blog.example/git");
        assert!(hits[0].snippet.to_lowercase().contains("rebase"));
        assert!(index.record_page("https://blog.example/git", "Comprendre git rebase", ""));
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
        assert_eq!(index.documents()[0].title, "Titre final");
        assert_eq!(index.documents()[0].visits, 2);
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
        assert_eq!(index.documents()[1].origin, Origin::Bookmark);
    }

    #[test]
    fn forgetting_visits_keeps_the_catalogue_and_bookmarks() {
        let mut index = Index::bundled();
        index.record_visit("https://mine.example/", "Mon site");
        index.record_page("https://kas.de/", "Personal title", "Personal text");
        index.record_bookmark("https://kept.example/");
        index.forget_visits();
        assert!(index
            .documents()
            .iter()
            .any(|doc| doc.url == "https://kept.example/"));
        assert!(!index
            .documents()
            .iter()
            .any(|doc| doc.url == "https://mine.example/"));
        assert!(index.len() >= Index::bundled().len());
        let seed = index.documents().iter().find(|doc| doc.url == "https://kas.de/").unwrap();
        assert_eq!(seed.title, "kas.de");
        assert!(seed.body.is_empty());
        assert!(!index.search("kept", 5).is_empty());
    }

    #[test]
    fn merging_keeps_user_entries_and_adds_new_catalogue_sites() {
        let mut index = Index::default();
        index.record_visit("https://mine.example/", "Mon site");
        let merged = index.merged_with_bundled();
        assert!(merged
            .documents()
            .iter()
            .any(|doc| doc.url == "https://mine.example/"));
        assert!(merged.len() >= Index::bundled().len());
        let remerged = merged.clone().merged_with_bundled();
        assert_eq!(remerged.len(), merged.len());
        assert_eq!(
            remerged.search("wikip", 3).len(),
            merged.search("wikip", 3).len()
        );
    }

    #[test]
    fn the_index_round_trips_through_json_and_rebuilds() {
        let mut index = Index::bundled();
        index.record_page(
            "https://a.example/",
            "Page A",
            "Un contenu avec des mots précis.",
        );
        let json = serde_json::to_string(&index).unwrap();
        let mut decoded: Index = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, index);
        decoded.rebuild();
        assert_eq!(decoded.stats().terms, index.stats().terms);
        assert_eq!(decoded.search("contenu", 5)[0].url, "https://a.example/");
    }

    #[test]
    fn an_old_profile_format_still_loads() {
        let legacy = r#"{"sites":[{"url":"https://old.example/","title":"Ancien site","description":"garde","tags":["vieux"],"visits":2,"origin":"visited"}]}"#;
        let mut index: Index = serde_json::from_str(legacy).unwrap();
        index.rebuild();
        assert_eq!(index.len(), 1);
        assert_eq!(index.search("ancien", 3)[0].url, "https://old.example/");
    }

    #[test]
    fn results_are_capped() {
        let index = Index::bundled();
        assert!(index.search("a", 500).len() <= MAX_RESULTS);
    }
}
