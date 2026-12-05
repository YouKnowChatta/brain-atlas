//! The recent list: pages visited this session, then pages by their `updated` date, newest
//! first. The empty detail panel and the empty search box both show it.

use crate::vault::{PageId, Vault};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heading {
    Visited,
    /// The date exactly as the frontmatter writes it.
    Updated(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub heading: Heading,
    pub pages: Vec<PageId>,
}

/// `visited` (rel_paths, most recent first) that still exist, then every other page with an
/// `updated` date, newest first, one group per date in path order. Dates are compared as
/// written; the vault writes them as `YYYY-MM-DD`, which sorts by time.
pub fn recent(vault: &Vault, visited: &[&str]) -> Vec<Group> {
    let visited: Vec<PageId> = visited
        .iter()
        .filter_map(|path| vault.page_by_path(path).map(|page| page.id))
        .collect();
    let mut dated: Vec<(&str, PageId)> = vault
        .pages
        .iter()
        .filter(|page| !visited.contains(&page.id))
        .filter_map(|page| Some((page.updated.as_deref()?, page.id)))
        .collect();
    dated.sort_by(|a, b| b.0.cmp(a.0));

    let mut groups = Vec::new();
    if !visited.is_empty() {
        groups.push(Group {
            heading: Heading::Visited,
            pages: visited,
        });
    }
    for (date, page) in dated {
        match groups.last_mut() {
            Some(Group {
                heading: Heading::Updated(last),
                pages,
            }) if last == date => pages.push(page),
            _ => groups.push(Group {
                heading: Heading::Updated(date.to_string()),
                pages: vec![page],
            }),
        }
    }
    groups
}
