//! Back and forward through the pages opened this session. Entries are rel_paths, not page
//! ids, so they stay meaningful when a reload renumbers the pages.

#[derive(Default)]
pub struct History {
    back: Vec<String>,
    forward: Vec<String>,
    current: Option<String>,
    /// Every page opened this session, most recent first, each once. Unlike the two stacks,
    /// a new visit does not clear it.
    seen: Vec<String>,
}

impl History {
    /// Record that `page` was opened. A new visit clears the way forward; opening the page
    /// that is already open records nothing.
    pub fn visit(&mut self, page: &str) {
        if self.current.as_deref() == Some(page) {
            return;
        }
        if let Some(left) = self.current.replace(page.to_string()) {
            self.back.push(left);
        }
        self.forward.clear();
        self.saw(page);
    }

    pub fn can_go_back(&self, exists: impl Fn(&str) -> bool) -> bool {
        self.back.iter().rev().any(|path| exists(path))
    }

    pub fn can_go_forward(&self, exists: impl Fn(&str) -> bool) -> bool {
        self.forward.iter().rev().any(|path| exists(path))
    }

    /// Step back to the previous page that still `exists`, dropping the ones that do not.
    pub fn back(&mut self, exists: impl Fn(&str) -> bool) -> Option<String> {
        let target = pop_existing(&mut self.back, exists)?;
        if let Some(left) = self.current.replace(target.clone()) {
            self.forward.push(left);
        }
        self.saw(&target);
        Some(target)
    }

    /// Step forward to the next page that still `exists`, dropping the ones that do not.
    pub fn forward(&mut self, exists: impl Fn(&str) -> bool) -> Option<String> {
        let target = pop_existing(&mut self.forward, exists)?;
        if let Some(left) = self.current.replace(target.clone()) {
            self.back.push(left);
        }
        self.saw(&target);
        Some(target)
    }
}

impl History {
    /// Pages opened this session, most recent first, each once.
    pub fn visited(&self) -> Vec<&str> {
        self.seen.iter().map(String::as_str).collect()
    }

    fn saw(&mut self, page: &str) {
        self.seen.retain(|seen| seen != page);
        self.seen.insert(0, page.to_string());
    }
}

fn pop_existing(stack: &mut Vec<String>, exists: impl Fn(&str) -> bool) -> Option<String> {
    while let Some(page) = stack.pop() {
        if exists(&page) {
            return Some(page);
        }
    }
    None
}
