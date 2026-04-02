use chrono::{DateTime, Utc};
use monocoil_common::{ResourceUsage, TaskId};
use serde::{Deserialize, Serialize};
use std::io::{BufWriter, Write};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EntryType {
    UserInput, AgentThink, ToolCall, ToolResult, SystemEvent, Compression, Migration,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub seq: u64,
    pub timestamp: DateTime<Utc>,
    pub entry_type: EntryType,
    pub model_used: String,
    pub modality: String,
    pub usage: ResourceUsage,
    pub content: String,
}

pub struct ConversationJournal {
    pub task_id: TaskId,
    entries: Vec<JournalEntry>,
    next_seq: u64,
}

impl ConversationJournal {
    pub fn new(task_id: TaskId) -> Self {
        Self { task_id, entries: Vec::new(), next_seq: 0 }
    }

    pub fn append(&mut self, entry_type: EntryType, model_used: String, modality: String, usage: ResourceUsage, content: String) -> u64 {
        let seq = self.next_seq;
        self.entries.push(JournalEntry { seq, timestamp: Utc::now(), entry_type, model_used, modality, usage, content });
        self.next_seq += 1;
        seq
    }

    pub fn len(&self) -> usize { self.entries.len() }

    pub fn replay_from(&self, from_seq: u64) -> impl Iterator<Item = &JournalEntry> {
        self.entries.iter().filter(move |e| e.seq >= from_seq)
    }

    pub fn save_to(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("journal.jsonl");
        let file = std::fs::File::create(&path)?;
        let mut writer = BufWriter::new(file);
        for entry in &self.entries {
            let line = serde_json::to_string(entry).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            writeln!(writer, "{}", line)?;
        }
        Ok(())
    }

    pub fn entries(&self) -> &[JournalEntry] { &self.entries }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_assigns_sequential_ids() {
        let mut journal = ConversationJournal::new(TaskId::new());
        let s0 = journal.append(EntryType::UserInput, "opus".into(), "text".into(), ResourceUsage::default(), "hello".into());
        let s1 = journal.append(EntryType::AgentThink, "opus".into(), "text".into(),
            ResourceUsage { input_tokens: 10, output_tokens: 5, cost_microdollars: 1 }, "thinking...".into());
        assert_eq!(s0, 0);
        assert_eq!(s1, 1);
        assert_eq!(journal.len(), 2);
    }

    #[test]
    fn replay_from_filters_correctly() {
        let mut journal = ConversationJournal::new(TaskId::new());
        for i in 0..5 {
            journal.append(EntryType::AgentThink, "opus".into(), "text".into(), ResourceUsage::default(), format!("step {}", i));
        }
        let replayed: Vec<_> = journal.replay_from(3).collect();
        assert_eq!(replayed.len(), 2);
        assert_eq!(replayed[0].seq, 3);
        assert_eq!(replayed[1].seq, 4);
    }

    #[test]
    fn save_to_creates_jsonl() {
        let mut journal = ConversationJournal::new(TaskId::new());
        journal.append(EntryType::UserInput, "opus".into(), "text".into(), ResourceUsage::default(), "test".into());
        let dir = std::env::temp_dir().join(format!("monocoil-test-{}", uuid::Uuid::new_v4()));
        journal.save_to(&dir).unwrap();
        let content = std::fs::read_to_string(dir.join("journal.jsonl")).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        let parsed: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(parsed["content"], "test");
        std::fs::remove_dir_all(&dir).ok();
    }
}
