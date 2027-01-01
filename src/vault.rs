//! A vault as data: pages, the links between them, and ghost pages for links that
//! point nowhere. The UI and the CLI both read this.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{self, Path, PathBuf};
use std::time::SystemTime;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PageId(pub u32);

impl PageId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// Top-level folders that get a kind of their own. With Meta, Other and Missing they fill the
/// 16 bits of a `KindSet`.
const FOLDER_KINDS: usize = 13;

/// How many kinds a vault can have.
pub const MAX_KINDS: usize = FOLDER_KINDS + 3;

/// By kind: the folder colours by palette slot, then Meta, Other and Missing. Without a prior,
/// folders take the slots in name order, so the first five land on the example vault's five
/// folders.
#[rustfmt::skip]
const COLORS: [[u8; 3]; MAX_KINDS] = [
    [0xB3, 0x8B, 0xF7], [0xF3, 0x7F, 0xB0], [0x63, 0xD8, 0xA9], [0xF4, 0xA2, 0x59],
    [0x5C, 0xB8, 0xF5], [0xE6, 0xD0, 0x5C], [0x4E, 0xCD, 0xD8], [0xA9, 0xD8, 0x6E],
    [0x8E, 0x95, 0xF4], [0xE0, 0x8B, 0xE4], [0xF7, 0xC5, 0x9F], [0xA6, 0xD4, 0xFA],
    [0xC9, 0xB5, 0xFA],
    [0xEE, 0xE6, 0xCF], [0x8F, 0x9A, 0xB0], [0xF0, 0x5D, 0x5E],
];

/// What a page is: one of the vault's top-level folders, or Meta, Other or Missing. A folder
/// kind is its folder's palette slot, so it names a folder only next to its vault's `Kinds`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Kind(u8);

impl Kind {
    /// A file at the top level of the vault.
    pub const META: Kind = Kind(FOLDER_KINDS as u8);
    /// A page in a folder that has no kind of its own.
    pub const OTHER: Kind = Kind(FOLDER_KINDS as u8 + 1);
    /// A ghost for a link that points at no file.
    pub const MISSING: Kind = Kind(FOLDER_KINDS as u8 + 2);

    /// The folder kind in palette slot `slot`; `None` past the last folder slot.
    pub fn folder(slot: u8) -> Option<Kind> {
        (usize::from(slot) < FOLDER_KINDS).then_some(Kind(slot))
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub fn color(self) -> [u8; 3] {
        COLORS[self.index()]
    }
}

/// Each folder's palette slot, by folder name.
pub type Slots = BTreeMap<String, Kind>;

/// The kinds of one vault: a palette slot for each top-level folder that holds pages, then
/// Meta, Other and Missing. When there are more than `FOLDER_KINDS` folders, those with the
/// most pages get a kind and the rest are Other.
#[derive(Clone, Debug, Default)]
pub struct Kinds {
    /// The folder in each palette slot; `None` while the slot is free.
    folders: [Option<String>; FOLDER_KINDS],
}

impl Kinds {
    fn new<'a>(rel_paths: impl Iterator<Item = &'a str>, prior: &Slots) -> Kinds {
        let mut pages: BTreeMap<&str, usize> = BTreeMap::new();
        for (folder, _) in rel_paths.filter_map(|rel_path| rel_path.split_once('/')) {
            *pages.entry(folder).or_default() += 1;
        }
        let mut folders: Vec<(&str, usize)> = pages.into_iter().collect();
        // Stable, so of two folders with as many pages the one first by name stays.
        folders.sort_by_key(|&(_, count)| Reverse(count));
        folders.truncate(FOLDER_KINDS);
        Kinds::assign(folders.into_iter().map(|(name, _)| name), prior)
    }

    /// Palette slots for `folders`, the folders that get a kind. Each keeps its slot in `prior`
    /// unless a folder before it by name took that slot first; the rest take the lowest free
    /// slots, in name order. A folder of `prior` that is not in `folders` drops out.
    pub fn assign<'a>(folders: impl IntoIterator<Item = &'a str>, prior: &Slots) -> Kinds {
        let mut folders: Vec<&str> = folders.into_iter().collect();
        folders.sort_unstable();
        let mut kinds = Kinds::default();
        let mut rest = Vec::new();
        for name in folders {
            let kept = prior
                .get(name)
                .and_then(|kind| kinds.folders.get_mut(kind.index()))
                .filter(|slot| slot.is_none());
            match kept {
                Some(slot) => *slot = Some(name.to_string()),
                None => rest.push(name),
            }
        }
        for name in rest {
            if let Some(slot) = kinds.folders.iter_mut().find(|slot| slot.is_none()) {
                *slot = Some(name.to_string());
            }
        }
        kinds
    }

    /// The prior that gives the next load of this vault the same colours.
    pub fn slots(&self) -> Slots {
        let mut slots = Slots::new();
        for (name, slot) in self.folders.iter().zip(0..) {
            if let Some(name) = name {
                slots.insert(name.clone(), Kind(slot));
            }
        }
        slots
    }

    fn of(&self, rel_path: &str) -> Kind {
        match rel_path.split_once('/') {
            None => Kind::META,
            Some((folder, _)) => self.folder(folder).unwrap_or(Kind::OTHER),
        }
    }

    fn folder(&self, name: &str) -> Option<Kind> {
        let slot = self
            .folders
            .iter()
            .position(|folder| folder.as_deref() == Some(name))?;
        Some(Kind(slot as u8))
    }

    /// Every kind this vault can have, in the order the filter chips show them: the folders by
    /// name, then Meta, Other and Missing.
    pub fn iter(&self) -> impl Iterator<Item = Kind> + use<> {
        self.slots()
            .into_values()
            .chain([Kind::META, Kind::OTHER, Kind::MISSING])
    }

    /// The folder name, or the name of a fixed kind.
    pub fn label(&self, kind: Kind) -> &str {
        match kind {
            Kind::META => "Meta",
            Kind::OTHER => "Other",
            Kind::MISSING => "Missing",
            Kind(slot) => self.folders[slot as usize].as_deref().unwrap_or_default(),
        }
    }

    /// `shown`, a set of `old`'s kinds, as a set of these kinds. A folder keeps its place in
    /// or out of the set by its name; a folder that `old` does not have is shown.
    pub fn carry(&self, old: &Kinds, shown: KindSet) -> KindSet {
        let mut carried = KindSet::ALL;
        for kind in self.iter() {
            let before = match self.folders.get(kind.index()) {
                Some(Some(name)) => old.folder(name),
                _ => Some(kind),
            };
            if before.is_some_and(|before| !shown.contains(before)) {
                carried.toggle(kind);
            }
        }
        carried
    }
}

/// A set of kinds, used as the kind filter by both the graph and search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindSet(u16);

impl KindSet {
    pub const ALL: KindSet = KindSet(u16::MAX);

    pub fn only(kind: Kind) -> KindSet {
        KindSet(1 << kind.0)
    }

    pub fn contains(self, kind: Kind) -> bool {
        self.0 & (1 << kind.0) != 0
    }

    pub fn toggle(&mut self, kind: Kind) {
        self.0 ^= 1 << kind.0;
    }

    pub fn is_all(self) -> bool {
        self == KindSet::ALL
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LinkOrigin {
    Body,
    /// The source page is the top-level `index.md`.
    Index,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub from: PageId,
    pub to: PageId,
    pub origin: LinkOrigin,
}

#[derive(Clone, Debug)]
pub struct Page {
    pub id: PageId,
    /// Path under the vault root, forward slashes, no `.md`: `projects/ztrx`.
    pub rel_path: String,
    pub slug: String,
    pub title: String,
    pub kind: Kind,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub updated: Option<String>,
    pub review_days: Option<u32>,
    pub verify: Option<String>,
    /// What the page answers, from its first paragraph, as plain text. Empty for ghosts.
    pub summary: String,
    /// Markdown without frontmatter.
    pub body: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Stats {
    /// Real pages; Missing ghosts excluded.
    pub pages: usize,
    /// `Body` links.
    pub links: usize,
    pub index_links: usize,
    /// Links of any origin whose target is a Missing ghost.
    pub unresolved: usize,
    /// Real pages with no `Body` link in or out.
    pub orphans: usize,
}

#[derive(Clone, Debug)]
pub struct Vault {
    pub root: PathBuf,
    /// Real pages sorted by `rel_path`, then Missing ghosts in discovery order.
    pub pages: Vec<Page>,
    pub links: Vec<Link>,
    pub kinds: Kinds,
    resolver: Resolver,
}

impl Vault {
    /// Read the vault at `root`. Its folders keep the palette slots `prior` gives them, as
    /// `Kinds::assign` allows.
    pub fn load(root: &Path, prior: &Slots) -> io::Result<Vault> {
        Self::from_files(root, prior, markdown_files(root)?)
    }

    pub(crate) fn stamp_then_load(root: &Path, prior: &Slots) -> io::Result<(Vault, Stamp)> {
        let files = markdown_files(root)?;
        let stamp = files
            .iter()
            .map(|(rel_path, path)| file_stamp(rel_path.clone(), path))
            .collect();
        Ok((Self::from_files(root, prior, files)?, stamp))
    }

    fn from_files(root: &Path, prior: &Slots, files: Vec<(String, PathBuf)>) -> io::Result<Vault> {
        let kinds = Kinds::new(files.iter().map(|(rel_path, _)| rel_path.as_str()), prior);
        let mut pages = Vec::with_capacity(files.len());
        for (rel_path, path) in files {
            let bytes = match fs::read(&path) {
                Ok(bytes) => bytes,
                // The vault is live; a file deleted between listing and reading is skipped.
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
                Err(err) => return Err(err),
            };
            let id = PageId(pages.len() as u32);
            let kind = kinds.of(&rel_path);
            pages.push(parse_page(
                id,
                rel_path,
                kind,
                &String::from_utf8_lossy(&bytes),
            ));
        }

        let mut resolver = Resolver::new(&pages);
        let mut links = Vec::new();
        let mut seen = HashSet::new();
        for from in 0..pages.len() {
            let origin = if pages[from].rel_path == "index" {
                LinkOrigin::Index
            } else {
                LinkOrigin::Body
            };
            let targets: Vec<String> = wikilinks(&pages[from].body)
                .into_iter()
                .map(|link| link.target.to_string())
                .collect();
            for target in targets {
                let to = match resolver.resolve(&target) {
                    Some(to) => to,
                    None => {
                        let ghost = ghost_page(PageId(pages.len() as u32), &target);
                        resolver.add_ghost(&target, ghost.id);
                        pages.push(ghost);
                        pages.last().unwrap().id
                    }
                };
                let from = PageId(from as u32);
                if from != to && seen.insert((from, to)) {
                    links.push(Link { from, to, origin });
                }
            }
        }

        Ok(Vault {
            root: root.to_path_buf(),
            pages,
            links,
            kinds,
            resolver,
        })
    }

    pub fn page(&self, id: PageId) -> &Page {
        &self.pages[id.index()]
    }

    pub fn page_by_path(&self, rel_path: &str) -> Option<&Page> {
        self.resolver.by_path.get(rel_path).map(|&id| self.page(id))
    }

    /// The page's markdown file. `None` for a Missing ghost, which has no file.
    pub fn file(&self, id: PageId) -> Option<PathBuf> {
        let page = self.page(id);
        (page.kind != Kind::MISSING).then(|| {
            let rel_path = page.rel_path.replace('/', path::MAIN_SEPARATOR_STR);
            self.root.join(rel_path + ".md")
        })
    }

    /// Resolve a wikilink target or a user-supplied page name (rel_path, slug or alias) the same
    /// way links are resolved, including Missing ghosts created while loading.
    pub fn resolve(&self, target: &str) -> Option<PageId> {
        self.resolver.resolve(clean_target(target))
    }

    /// The shortest wikilink to the page: `[[name]]` when that name resolves to it, else
    /// `[[rel_path]]`.
    pub fn link_to(&self, id: PageId) -> String {
        let page = self.page(id);
        let target = if self.resolve(&page.slug) == Some(id) {
            &page.slug
        } else {
            &page.rel_path
        };
        format!("[[{target}]]")
    }

    pub fn stats(&self) -> Stats {
        self.stats_and_unlinked().0
    }

    pub(crate) fn stats_and_unlinked(&self) -> (Stats, Vec<PageId>) {
        let mut has_body_link = vec![false; self.pages.len()];
        let mut stats = Stats::default();
        for link in &self.links {
            match link.origin {
                LinkOrigin::Body => {
                    stats.links += 1;
                    has_body_link[link.from.index()] = true;
                    has_body_link[link.to.index()] = true;
                }
                LinkOrigin::Index => stats.index_links += 1,
            }
            if self.page(link.to).kind == Kind::MISSING {
                stats.unresolved += 1;
            }
        }
        let mut unlinked = Vec::new();
        for page in self.pages.iter().filter(|page| page.kind != Kind::MISSING) {
            stats.pages += 1;
            if !has_body_link[page.id.index()] {
                unlinked.push(page.id);
            }
        }
        stats.orphans = unlinked.len();
        (stats, unlinked)
    }

    /// Each broken link as (source page, target as written).
    pub fn unresolved(&self) -> impl Iterator<Item = (&Page, &str)> {
        self.links
            .iter()
            .filter(|link| self.page(link.to).kind == Kind::MISSING)
            .map(|link| (self.page(link.from), self.page(link.to).rel_path.as_str()))
    }
}

/// Path, modification time and size of every page file; any difference means the vault changed.
pub type Stamp = Vec<(String, Option<SystemTime>, u64)>;

pub fn stamp(root: &Path) -> io::Result<Stamp> {
    Ok(markdown_files(root)?
        .into_iter()
        .map(|(rel_path, path)| file_stamp(rel_path, &path))
        .collect())
}

fn file_stamp(rel_path: String, path: &Path) -> (String, Option<SystemTime>, u64) {
    let meta = fs::metadata(path).ok();
    let modified = meta.as_ref().and_then(|meta| meta.modified().ok());
    (rel_path, modified, meta.map_or(0, |meta| meta.len()))
}

fn markdown_files(root: &Path) -> io::Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    collect_markdown(root, root, &mut files)?;
    files.sort();
    Ok(files)
}

fn collect_markdown(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // Dot-directories hold tooling state (.git, .obsidian, .trash), not pages.
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_markdown(root, &path, out)?;
        } else if let Some(stem) = name.strip_suffix(".md") {
            let is_file = if file_type.is_symlink() {
                match path.metadata() {
                    Ok(meta) => meta.is_file(),
                    Err(err) if err.kind() == io::ErrorKind::NotFound => false,
                    Err(err) => return Err(err),
                }
            } else {
                file_type.is_file()
            };
            if !is_file {
                continue;
            }
            let parent = path
                .parent()
                .unwrap_or(root)
                .strip_prefix(root)
                .unwrap_or(Path::new(""));
            let mut rel_path: String = parent
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned() + "/")
                .collect();
            rel_path.push_str(stem);
            out.push((rel_path, path));
        }
    }
    Ok(())
}

fn parse_page(id: PageId, rel_path: String, kind: Kind, text: &str) -> Page {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (frontmatter, body) = split_frontmatter(text);
    let slug = rel_path.rsplit('/').next().unwrap_or(&rel_path).to_string();
    let mut page = Page {
        id,
        kind,
        title: String::new(),
        slug,
        rel_path,
        tags: Vec::new(),
        aliases: Vec::new(),
        updated: None,
        review_days: None,
        verify: None,
        summary: String::new(),
        body: body.to_string(),
    };
    for line in frontmatter.unwrap_or("").lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "tags" => page.tags = parse_list(value),
            "aliases" => page.aliases = parse_list(value),
            "updated" => page.updated = Some(unquote(value).to_string()),
            "review" => page.review_days = unquote(value).parse().ok(),
            "verify" => page.verify = Some(unquote(value).to_string()),
            _ => {}
        }
    }
    page.title = page_title(&page.body).unwrap_or_else(|| page.slug.clone());
    page.summary = summary(&page.body);
    page
}

/// Frontmatter is the text between a first line of `---` and the next `---` line.
fn split_frontmatter(text: &str) -> (Option<&str>, &str) {
    let mut lines = text.split_inclusive('\n');
    if lines.next().map(str::trim_end) != Some("---") {
        return (None, text);
    }
    let start = text.find('\n').map_or(text.len(), |i| i + 1);
    let mut offset = start;
    for line in lines {
        if line.trim_end() == "---" {
            return (Some(&text[start..offset]), &text[offset + line.len()..]);
        }
        offset += line.len();
    }
    (None, text)
}

fn unquote(value: &str) -> &str {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|v| v.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

/// `[a, "b"]` or a bare `a`.
fn parse_list(value: &str) -> Vec<String> {
    let inner = value
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .unwrap_or(value);
    inner
        .split(',')
        .map(unquote)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

/// The first `# ` heading outside code fences. Many pages have none and open with a
/// sentence saying what the page answers, which is body text, not a title.
fn page_title(body: &str) -> Option<String> {
    let mut fence = None;
    for line in body.lines() {
        if update_fence(&mut fence, line) || fence.is_some() {
            continue;
        }
        if let Some(heading) = line.strip_prefix("# ") {
            return Some(heading.trim().to_string());
        }
    }
    None
}

/// The first paragraph that is not a heading or code, as plain text, without a leading
/// `Answers:`. A paragraph hard-wrapped over several lines reads as one.
fn summary(body: &str) -> String {
    let mut fence = None;
    let mut paragraph: Vec<&str> = Vec::new();
    for line in body.lines() {
        let code = update_fence(&mut fence, line) || fence.is_some();
        let line = line.trim();
        if paragraph.is_empty() {
            let heading = line.starts_with('#') && without_line_markers(line) != line;
            if !code && !line.is_empty() && !heading {
                paragraph.push(line);
            }
        } else if code || line.is_empty() || without_line_markers(line) != line {
            break;
        } else {
            paragraph.push(line);
        }
    }
    let text = plain_line(&paragraph.join(" "));
    match text.strip_prefix("Answers:") {
        Some(rest) => rest.trim_start().to_string(),
        None => text,
    }
}

/// One markdown line as reading text: no heading, list or quote marker, no bold or code
/// marks, and a wikilink reads as its label, or else its target.
pub fn plain_line(line: &str) -> String {
    let line = without_line_markers(line);
    let mut text = String::with_capacity(line.len());
    let mut last = 0;
    for link in wikilinks(line) {
        text.push_str(&line[last..link.range.start]);
        text.push_str(link.label.unwrap_or(link.target));
        last = link.range.end;
    }
    text.push_str(&line[last..]);
    let text = text.replace("**", "").replace('`', "");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `line` trimmed and without its leading heading, list and quote markers: `> 1. a` is `a`.
/// A marker must be followed by a space, so `#tag` and `**bold**` stay.
fn without_line_markers(line: &str) -> &str {
    let mut rest = line.trim();
    loop {
        let after = match rest.as_bytes().first() {
            Some(b'#') => rest.trim_start_matches('#'),
            Some(b'-' | b'*' | b'+' | b'>') => &rest[1..],
            Some(b'0'..=b'9') => {
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                rest[digits..].strip_prefix(['.', ')']).unwrap_or(rest)
            }
            _ => return rest,
        };
        if after.len() == rest.len() || !(after.is_empty() || after.starts_with(' ')) {
            return rest;
        }
        rest = after.trim_start();
    }
}

/// One `[[...]]` occurrence in markdown, outside code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WikiLink<'a> {
    /// Byte range of the whole `[[...]]` in the scanned text.
    pub range: Range<usize>,
    /// Target with any `|label` and `#heading` removed.
    pub target: &'a str,
    pub label: Option<&'a str>,
}

/// Every wikilink and `![[embed]]` in `text`, outside code as Markdown reads it.
pub fn wikilinks(text: &str) -> Vec<WikiLink<'_>> {
    if !text.contains("[[") {
        return Vec::new();
    }
    Parser::new_ext(text, Options::ENABLE_WIKILINKS | Options::ENABLE_FOOTNOTES)
        .into_offset_iter()
        .filter_map(|(event, range)| {
            let (Event::Start(Tag::Link { link_type, .. })
            | Event::Start(Tag::Image { link_type, .. })) = event
            else {
                return None;
            };
            if !matches!(link_type, LinkType::WikiLink { .. }) {
                return None;
            }
            let inner = text[range.clone()].trim_start_matches('!');
            let inner = &inner[2..inner.len() - 2];
            if inner.contains(['[', '\n']) {
                return None;
            }
            // Inside a table the pipe is written `\|`, or it would end the cell.
            let split = inner.split_once("\\|").or_else(|| inner.split_once('|'));
            let (target, label) = match split {
                Some((target, label)) => (target, Some(label.trim())),
                None => (inner, None),
            };
            let target = clean_target(target);
            (!target.is_empty()).then_some(WikiLink {
                range,
                target,
                label,
            })
        })
        .collect()
}

/// Tracks ``` / ~~~ fences. Returns true when `line` opens or closes one.
fn update_fence(fence: &mut Option<(u8, usize)>, line: &str) -> bool {
    let trimmed = line.trim_start();
    let Some(&marker) = trimmed
        .as_bytes()
        .first()
        .filter(|&&b| b == b'`' || b == b'~')
    else {
        return false;
    };
    let run = trimmed.bytes().take_while(|&b| b == marker).count();
    if run < 3 {
        return false;
    }
    match *fence {
        None => {
            *fence = Some((marker, run));
            true
        }
        Some((open, open_run))
            if open == marker && run >= open_run && trimmed[run..].trim().is_empty() =>
        {
            *fence = None;
            true
        }
        Some(_) => false,
    }
}

/// `folder/name#heading` → `folder/name`; drops a `.md` suffix and a leading `./` or `/`.
fn clean_target(target: &str) -> &str {
    let target = target.split('#').next().unwrap_or("").trim();
    let target = target.strip_suffix(".md").unwrap_or(target);
    target.trim_start_matches("./").trim_start_matches('/')
}

fn ghost_page(id: PageId, target: &str) -> Page {
    Page {
        id,
        rel_path: target.to_string(),
        slug: target.rsplit('/').next().unwrap_or(target).to_string(),
        title: target.to_string(),
        kind: Kind::MISSING,
        tags: Vec::new(),
        aliases: Vec::new(),
        updated: None,
        review_days: None,
        verify: None,
        summary: String::new(),
        body: String::new(),
    }
}

/// Lookup tables for link resolution: exact rel_path, unique stem, unique alias, then the
/// same three case-insensitively, then ghosts.
#[derive(Clone, Debug, Default)]
struct Resolver {
    by_path: HashMap<String, PageId>,
    by_slug: HashMap<String, Vec<PageId>>,
    by_alias: HashMap<String, Vec<PageId>>,
    by_path_ci: HashMap<String, Vec<PageId>>,
    by_slug_ci: HashMap<String, Vec<PageId>>,
    by_alias_ci: HashMap<String, Vec<PageId>>,
    ghosts_ci: HashMap<String, PageId>,
}

impl Resolver {
    fn new(pages: &[Page]) -> Resolver {
        let mut resolver = Resolver::default();
        for page in pages {
            resolver.by_path.insert(page.rel_path.clone(), page.id);
            resolver
                .by_path_ci
                .entry(page.rel_path.to_lowercase())
                .or_default()
                .push(page.id);
            resolver
                .by_slug
                .entry(page.slug.clone())
                .or_default()
                .push(page.id);
            resolver
                .by_slug_ci
                .entry(page.slug.to_lowercase())
                .or_default()
                .push(page.id);
            for alias in &page.aliases {
                resolver
                    .by_alias
                    .entry(alias.clone())
                    .or_default()
                    .push(page.id);
                resolver
                    .by_alias_ci
                    .entry(alias.to_lowercase())
                    .or_default()
                    .push(page.id);
            }
        }
        resolver
    }

    fn add_ghost(&mut self, target: &str, id: PageId) {
        self.by_path.insert(target.to_string(), id);
        self.ghosts_ci.insert(target.to_lowercase(), id);
    }

    fn resolve(&self, target: &str) -> Option<PageId> {
        fn unique(ids: Option<&Vec<PageId>>) -> Option<PageId> {
            let ids = ids?;
            let first = *ids.first()?;
            ids.iter().all(|&id| id == first).then_some(first)
        }
        if let Some(&id) = self.by_path.get(target) {
            return Some(id);
        }
        let lower = target.to_lowercase();
        unique(self.by_slug.get(target))
            .or_else(|| unique(self.by_alias.get(target)))
            .or_else(|| unique(self.by_path_ci.get(&lower)))
            .or_else(|| unique(self.by_slug_ci.get(&lower)))
            .or_else(|| unique(self.by_alias_ci.get(&lower)))
            .or_else(|| self.ghosts_ci.get(&lower).copied())
    }
}
