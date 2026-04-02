use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::Visibility;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub id: String,
    pub owner: MemoryOwner,
    pub visibility: Visibility,
    pub content: String,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MemoryOwner {
    Shared,
    Agent(String),
    User(String),
}
