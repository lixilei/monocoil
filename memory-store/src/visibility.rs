use std::collections::HashSet;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Visibility {
    Public,
    Restricted(HashSet<String>), // agent IDs that can access
    Private,
    Encrypted { key_id: String },
}

impl Visibility {
    pub fn can_access(&self, agent_id: &str) -> bool {
        match self {
            Visibility::Public => true,
            Visibility::Restricted(allowed) => allowed.contains(agent_id),
            Visibility::Private => false,   // caller must be owner
            Visibility::Encrypted { .. } => false, // needs key
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_visible_to_anyone() {
        assert!(Visibility::Public.can_access("any-agent"));
        assert!(Visibility::Public.can_access(""));
    }

    #[test]
    fn restricted_allows_listed_agents() {
        let mut allowed = HashSet::new();
        allowed.insert("agent-a".to_string());
        allowed.insert("agent-b".to_string());
        let vis = Visibility::Restricted(allowed);
        assert!(vis.can_access("agent-a"));
        assert!(vis.can_access("agent-b"));
        assert!(!vis.can_access("agent-c"));
    }

    #[test]
    fn private_blocks_all() {
        assert!(!Visibility::Private.can_access("owner"));
        assert!(!Visibility::Private.can_access("anyone"));
    }

    #[test]
    fn encrypted_blocks_all() {
        let vis = Visibility::Encrypted { key_id: "key-123".to_string() };
        assert!(!vis.can_access("owner"));
        assert!(!vis.can_access("anyone"));
    }
}
