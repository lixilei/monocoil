use std::collections::HashMap;

use crate::{MemoryEntry, MemoryOwner, Visibility};

pub struct MemoryStore {
    entries: HashMap<String, MemoryEntry>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self { entries: HashMap::new() }
    }

    pub fn insert(&mut self, entry: MemoryEntry) {
        self.entries.insert(entry.id.clone(), entry);
    }

    /// Returns the entry only if `accessor_id` is allowed by its visibility,
    /// or if the accessor is the owner of a `Private` entry.
    pub fn get(&self, id: &str, accessor_id: &str) -> Option<&MemoryEntry> {
        let entry = self.entries.get(id)?;
        if self.can_access(entry, accessor_id) {
            Some(entry)
        } else {
            None
        }
    }

    pub fn query_by_owner(&self, owner: &MemoryOwner, accessor_id: &str) -> Vec<&MemoryEntry> {
        self.entries
            .values()
            .filter(|e| &e.owner == owner && self.can_access(e, accessor_id))
            .collect()
    }

    pub fn query_by_tag(&self, tag: &str, accessor_id: &str) -> Vec<&MemoryEntry> {
        self.entries
            .values()
            .filter(|e| e.tags.iter().any(|t| t == tag) && self.can_access(e, accessor_id))
            .collect()
    }

    /// Returns `true` if the entry was present and removed.
    pub fn delete(&mut self, id: &str) -> bool {
        self.entries.remove(id).is_some()
    }

    pub fn count(&self) -> usize {
        self.entries.len()
    }

    // Private helper: resolves access including owner-based bypass for Private entries.
    fn can_access(&self, entry: &MemoryEntry, accessor_id: &str) -> bool {
        match &entry.visibility {
            Visibility::Private => {
                // Only the owning agent or user may read private entries.
                match &entry.owner {
                    MemoryOwner::Agent(id) => id == accessor_id,
                    MemoryOwner::User(id) => id == accessor_id,
                    MemoryOwner::Shared => false, // shared+private is pathological; deny.
                }
            }
            other => other.can_access(accessor_id),
        }
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use std::collections::HashSet;

    use super::*;
    use crate::Visibility;

    fn make_entry(
        id: &str,
        owner: MemoryOwner,
        visibility: Visibility,
        tags: Vec<&str>,
    ) -> MemoryEntry {
        let now = Utc::now();
        MemoryEntry {
            id: id.to_string(),
            owner,
            visibility,
            content: format!("content of {id}"),
            tags: tags.into_iter().map(|t| t.to_string()).collect(),
            created_at: now,
            updated_at: now,
        }
    }

    // ── CRUD ────────────────────────────────────────────────────────────────

    #[test]
    fn insert_and_count() {
        let mut store = MemoryStore::new();
        assert_eq!(store.count(), 0);
        store.insert(make_entry("e1", MemoryOwner::Shared, Visibility::Public, vec![]));
        assert_eq!(store.count(), 1);
    }

    #[test]
    fn delete_existing_returns_true() {
        let mut store = MemoryStore::new();
        store.insert(make_entry("e1", MemoryOwner::Shared, Visibility::Public, vec![]));
        assert!(store.delete("e1"));
        assert_eq!(store.count(), 0);
    }

    #[test]
    fn delete_missing_returns_false() {
        let mut store = MemoryStore::new();
        assert!(!store.delete("nonexistent"));
    }

    #[test]
    fn insert_overwrites_same_id() {
        let mut store = MemoryStore::new();
        store.insert(make_entry("e1", MemoryOwner::Shared, Visibility::Public, vec!["a"]));
        store.insert(make_entry("e1", MemoryOwner::Shared, Visibility::Public, vec!["b"]));
        assert_eq!(store.count(), 1);
        let e = store.get("e1", "anyone").unwrap();
        assert_eq!(e.tags, vec!["b"]);
    }

    // ── Visibility access control via get() ──────────────────────────────────

    #[test]
    fn public_entry_accessible_by_anyone() {
        let mut store = MemoryStore::new();
        store.insert(make_entry("e1", MemoryOwner::Shared, Visibility::Public, vec![]));
        assert!(store.get("e1", "agent-x").is_some());
    }

    #[test]
    fn restricted_entry_accessible_by_allowed_agent() {
        let mut allowed = HashSet::new();
        allowed.insert("agent-a".to_string());
        let mut store = MemoryStore::new();
        store.insert(make_entry(
            "e1",
            MemoryOwner::Shared,
            Visibility::Restricted(allowed),
            vec![],
        ));
        assert!(store.get("e1", "agent-a").is_some());
        assert!(store.get("e1", "agent-b").is_none());
    }

    #[test]
    fn private_entry_accessible_only_by_owner_agent() {
        let mut store = MemoryStore::new();
        store.insert(make_entry(
            "e1",
            MemoryOwner::Agent("agent-owner".to_string()),
            Visibility::Private,
            vec![],
        ));
        assert!(store.get("e1", "agent-owner").is_some());
        assert!(store.get("e1", "agent-other").is_none());
    }

    #[test]
    fn private_entry_accessible_only_by_owner_user() {
        let mut store = MemoryStore::new();
        store.insert(make_entry(
            "e1",
            MemoryOwner::User("user-1".to_string()),
            Visibility::Private,
            vec![],
        ));
        assert!(store.get("e1", "user-1").is_some());
        assert!(store.get("e1", "agent-x").is_none());
    }

    #[test]
    fn encrypted_entry_inaccessible_to_all() {
        let mut store = MemoryStore::new();
        store.insert(make_entry(
            "e1",
            MemoryOwner::Agent("agent-owner".to_string()),
            Visibility::Encrypted { key_id: "k1".to_string() },
            vec![],
        ));
        assert!(store.get("e1", "agent-owner").is_none());
        assert!(store.get("e1", "anyone").is_none());
    }

    // ── query_by_owner with visibility filtering ─────────────────────────────

    #[test]
    fn query_by_owner_filters_visibility() {
        let mut store = MemoryStore::new();
        let owner = MemoryOwner::Agent("agent-a".to_string());

        // Public entry owned by agent-a
        store.insert(make_entry("e1", owner.clone(), Visibility::Public, vec![]));
        // Private entry owned by agent-a
        store.insert(make_entry(
            "e2",
            owner.clone(),
            Visibility::Private,
            vec![],
        ));
        // Public entry owned by agent-b (different owner)
        store.insert(make_entry(
            "e3",
            MemoryOwner::Agent("agent-b".to_string()),
            Visibility::Public,
            vec![],
        ));

        // agent-a queries its own entries
        let mut results: Vec<_> = store
            .query_by_owner(&owner, "agent-a")
            .into_iter()
            .map(|e| e.id.as_str())
            .collect();
        results.sort();
        assert_eq!(results, vec!["e1", "e2"], "agent-a should see both its public and private entries");

        // agent-b queries agent-a's entries
        let mut results: Vec<_> = store
            .query_by_owner(&owner, "agent-b")
            .into_iter()
            .map(|e| e.id.as_str())
            .collect();
        results.sort();
        assert_eq!(results, vec!["e1"], "agent-b should only see the public entry");
    }

    // ── query_by_tag with visibility filtering ───────────────────────────────

    #[test]
    fn query_by_tag_filters_visibility() {
        let mut allowed = HashSet::new();
        allowed.insert("agent-allowed".to_string());

        let mut store = MemoryStore::new();
        store.insert(make_entry("e1", MemoryOwner::Shared, Visibility::Public, vec!["news"]));
        store.insert(make_entry(
            "e2",
            MemoryOwner::Agent("agent-owner".to_string()),
            Visibility::Private,
            vec!["news"],
        ));
        store.insert(make_entry(
            "e3",
            MemoryOwner::Shared,
            Visibility::Restricted(allowed),
            vec!["news"],
        ));

        // agent-x sees only the public entry
        let results: Vec<_> = store.query_by_tag("news", "agent-x").iter().map(|e| e.id.as_str()).collect();
        assert!(results.contains(&"e1"), "should see public");
        assert!(!results.contains(&"e2"), "should not see private");
        assert!(!results.contains(&"e3"), "should not see restricted");

        // agent-allowed sees public + restricted
        let mut results: Vec<_> = store
            .query_by_tag("news", "agent-allowed")
            .into_iter()
            .map(|e| e.id.as_str())
            .collect();
        results.sort();
        assert_eq!(results, vec!["e1", "e3"]);

        // agent-owner sees public + its own private
        let mut results: Vec<_> = store
            .query_by_tag("news", "agent-owner")
            .into_iter()
            .map(|e| e.id.as_str())
            .collect();
        results.sort();
        assert_eq!(results, vec!["e1", "e2"]);
    }

    #[test]
    fn query_by_tag_no_match_returns_empty() {
        let mut store = MemoryStore::new();
        store.insert(make_entry("e1", MemoryOwner::Shared, Visibility::Public, vec!["alpha"]));
        assert!(store.query_by_tag("beta", "anyone").is_empty());
    }
}
