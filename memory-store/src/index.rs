/// Placeholder for future SQLite + vector search integration.
///
/// Full implementation will use SQLite with the `vec` extension for
/// semantic similarity search over embedded memory entries.
pub struct MemoryIndex;

impl MemoryIndex {
    pub fn new() -> Self {
        Self
    }

    pub fn search(&self, _query: &str, _limit: usize) -> Vec<String> {
        // TODO: Implement with SQLite + vec extension
        vec![]
    }
}

impl Default for MemoryIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_returns_empty_stub() {
        let idx = MemoryIndex::new();
        assert!(idx.search("anything", 10).is_empty());
    }
}
