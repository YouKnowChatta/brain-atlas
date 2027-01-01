//! Instant search over a loaded vault. The index is built once per vault with every field
//! pre-folded to lowercase, so a keystroke only folds the query.

use std::ops::Range;

use crate::vault::{Kind, KindSet, PageId, Vault, plain_line};

pub struct Hit {
    pub page: PageId,
    pub score: u32,
    /// The earliest body line matching the most distinct query words.
    /// `None` when no body line matches or the hit is past the preview limit.
    pub line: Option<MatchedLine>,
}

/// A body line as plain text, with the byte ranges of the query words in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedLine {
    pub text: String,
    /// Sorted and disjoint.
    pub matches: Vec<Range<usize>>,
}

impl MatchedLine {
    /// The line cut at the front, on a word, so the first match starts at most `lead`
    /// characters in.
    pub fn from_first_match(&self, lead: usize) -> MatchedLine {
        let Some(first) = self.matches.first() else {
            return self.clone();
        };
        let before = self.text[..first.start].chars().count();
        if before <= lead {
            return self.clone();
        }
        let earliest = self
            .text
            .char_indices()
            .nth(before - lead)
            .map_or(first.start, |(at, _)| at);
        let cut = if self.text[..earliest].ends_with(' ') {
            earliest
        } else {
            self.text[earliest..first.start]
                .find(' ')
                .map_or(first.start, |space| earliest + space + 1)
        };
        const MARK: &str = "… ";
        MatchedLine {
            text: format!("{MARK}{}", &self.text[cut..]),
            matches: self
                .matches
                .iter()
                .map(|range| range.start - cut + MARK.len()..range.end - cut + MARK.len())
                .collect(),
        }
    }
}

/// The words of a query, folded, for finding and marking where they occur.
pub struct Query {
    words: Vec<String>,
}

impl Query {
    pub fn new(query: &str) -> Query {
        Query {
            words: fold(query).split_whitespace().map(str::to_string).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Where any query word occurs in `text`, ignoring case: sorted, overlaps joined.
    pub fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        if self.is_empty() {
            return Vec::new();
        }
        let folded = fold(text);
        let mut found: Vec<Range<usize>> = self
            .words
            .iter()
            .flat_map(|word| {
                folded
                    .match_indices(word.as_str())
                    .map(|(at, word)| at..at + word.len())
            })
            .collect();
        found.sort_by_key(|range| range.start);
        let mut ranges: Vec<Range<usize>> = Vec::with_capacity(found.len());
        for range in found {
            match ranges.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => ranges.push(range),
            }
        }
        ranges
    }

    /// Every body line that holds a query word, as plain text.
    pub fn matching_lines(&self, body: &str) -> Vec<MatchedLine> {
        self.lines_in(body)
            .map(|text| self.mark_line(text))
            .filter(|line| !line.matches.is_empty())
            .collect()
    }

    fn with_distinct_words(mut self) -> Self {
        self.words.sort_unstable();
        self.words.dedup();
        self
    }

    fn preview(&self, body: &str) -> Option<MatchedLine> {
        let mut best = None;
        let mut most = 0;
        for text in self.lines_in(body) {
            let folded = fold(&text);
            let count = self
                .words
                .iter()
                .filter(|word| folded.contains(word.as_str()))
                .count();
            if count > most {
                best = Some(text);
                most = count;
                if most == self.words.len() {
                    break;
                }
            }
        }
        best.map(|text| self.mark_line(text))
    }

    fn mark_line(&self, text: String) -> MatchedLine {
        let matches = self.ranges(&text);
        MatchedLine { text, matches }
    }

    /// Headings and code-fence markers are not fact lines.
    fn lines_in<'a>(&self, body: &'a str) -> impl Iterator<Item = String> + 'a {
        let body = if self.is_empty() { "" } else { body };
        body.lines()
            .filter(|line| !is_heading(line) && !is_fence_marker(line))
            .map(plain_line)
    }
}

fn is_heading(line: &str) -> bool {
    let line = line.trim_start();
    let rest = line.trim_start_matches('#');
    rest.len() < line.len() && (rest.is_empty() || rest.starts_with(' '))
}

fn is_fence_marker(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

/// Field weights. A token scores the best field it hits; a page's score is the sum over tokens.
const TITLE: u32 = 100;
const TITLE_PREFIX_BONUS: u32 = 25;
const PATH: u32 = 80;
const ALIAS_OR_TAG: u32 = 60;
const HEADING: u32 = 40;
const BODY: u32 = 20;
const FUZZY: u32 = 8;
const MAX_MENTION_BONUS: usize = 10;

struct Doc {
    page: PageId,
    kind: Kind,
    title: String,
    path: String,
    aliases_and_tags: String,
    headings: String,
    /// Folded body with the same byte offsets as `original_body`.
    body: String,
    original_body: String,
    /// Words of the title and rel_path, for typo-tolerant matching.
    words: Vec<String>,
}

pub struct SearchIndex {
    docs: Vec<Doc>,
}

impl SearchIndex {
    pub fn new(vault: &Vault) -> SearchIndex {
        let docs = vault
            .pages
            .iter()
            .map(|page| {
                let title = fold(&page.title);
                let path = fold(&page.rel_path);
                let words = title
                    .split(|c: char| !c.is_alphanumeric())
                    .chain(path.split(|c: char| !c.is_alphanumeric()))
                    .filter(|word| !word.is_empty())
                    .map(str::to_string)
                    .collect();
                let headings: Vec<&str> = page
                    .body
                    .lines()
                    .filter(|line| line.trim_start().starts_with('#'))
                    .collect();
                Doc {
                    page: page.id,
                    kind: page.kind,
                    aliases_and_tags: fold(
                        &[page.aliases.join("\n"), page.tags.join("\n")].join("\n"),
                    ),
                    headings: fold(&headings.join("\n")),
                    body: fold(&page.body),
                    original_body: page.body.clone(),
                    title,
                    path,
                    words,
                }
            })
            .collect();
        SearchIndex { docs }
    }

    /// Whitespace tokens, all required, case-insensitive. An empty query lists the filtered
    /// kinds by title, or nothing when no filter is set.
    pub fn search(&self, query: &str, kinds: KindSet) -> Vec<Hit> {
        self.search_with_line_limit(query, kinds, usize::MAX)
    }

    /// Rank every match for the graph, preparing previews only for the first `line_limit` rows.
    pub fn search_with_line_limit(
        &self,
        query: &str,
        kinds: KindSet,
        line_limit: usize,
    ) -> Vec<Hit> {
        let query = Query::new(query);
        let docs = self.docs.iter().filter(|doc| kinds.contains(doc.kind));

        let mut scored: Vec<(&Doc, u32)> = if query.is_empty() {
            if kinds.is_all() {
                return Vec::new();
            }
            docs.map(|doc| (doc, 0)).collect()
        } else {
            docs.filter_map(|doc| {
                let mut total = 0;
                for word in &query.words {
                    total += token_score(doc, word)?;
                }
                Some((doc, total))
            })
            .collect()
        };

        scored.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.title.cmp(&b.0.title))
                .then(a.0.page.cmp(&b.0.page))
        });
        let preview_query = query.with_distinct_words();
        scored
            .into_iter()
            .enumerate()
            .map(|(rank, (doc, score))| Hit {
                page: doc.page,
                score,
                line: if rank < line_limit {
                    preview_query.preview(&doc.original_body)
                } else {
                    None
                },
            })
            .collect()
    }
}

/// Best field score for one token. `None` when the token matches nothing, not even as a typo.
fn token_score(doc: &Doc, token: &str) -> Option<u32> {
    let body_at = doc.body.find(token);
    let field = if doc.title.starts_with(token) {
        TITLE + TITLE_PREFIX_BONUS
    } else if doc.title.contains(token) {
        TITLE
    } else if doc.path.contains(token) {
        PATH
    } else if doc.aliases_and_tags.contains(token) {
        ALIAS_OR_TAG
    } else if doc.headings.contains(token) {
        HEADING
    } else if body_at.is_some() {
        BODY
    } else if doc.words.iter().any(|word| is_typo_of(token, word)) {
        FUZZY
    } else {
        return None;
    };
    // Repeated mentions lift a page within its tier; the cap keeps the tiers apart.
    let mentions = body_at.map_or(0, |at| {
        doc.body[at..]
            .matches(token)
            .take(MAX_MENTION_BONUS)
            .count()
    });
    Some(field + mentions as u32)
}

/// `token` is a subsequence of `word` that starts on the word's first letter and skips at
/// most two letters of it: "gama" → "gamma", "epslon" → "epsilon".
fn is_typo_of(token: &str, word: &str) -> bool {
    const MAX_SKIPPED: usize = 2;
    if token.chars().next() != word.chars().next() {
        return false;
    }
    let token_len = token.chars().count();
    if token_len < 3 {
        return false;
    }
    let mut needed = token.chars().peekable();
    for (consumed, c) in word.chars().enumerate() {
        if consumed >= token_len + MAX_SKIPPED {
            return false;
        }
        if needed.peek() == Some(&c) {
            needed.next();
            if needed.peek().is_none() {
                return true;
            }
        }
    }
    false
}

/// Lowercase that keeps byte offsets: a char whose lowercase has a different UTF-8 length
/// stays as it is, so a match position in the folded text is valid in the original.
pub fn fold(text: &str) -> String {
    text.chars()
        .map(|c| {
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(l), None) if l.len_utf8() == c.len_utf8() => l,
                _ => c,
            }
        })
        .collect()
}
