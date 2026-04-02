use monocoil_common::ModelLimits;
use crate::agent::Message;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContextPressure {
    Normal,
    Low,
    High,
    Critical,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Watermarks {
    pub low: f32,
    pub high: f32,
    pub critical: f32,
}

impl Default for Watermarks {
    fn default() -> Self { Self { low: 0.60, high: 0.80, critical: 0.90 } }
}

pub struct ContextManager {
    pub watermarks: Watermarks,
}

impl ContextManager {
    pub fn new(watermarks: Watermarks) -> Self { Self { watermarks } }

    pub fn check_pressure(&self, messages: &[Message], model_limits: &ModelLimits) -> ContextPressure {
        let current_tokens = estimate_tokens(messages);
        let usage = current_tokens as f32 / model_limits.max_context_tokens as f32;
        if usage >= self.watermarks.critical { ContextPressure::Critical }
        else if usage >= self.watermarks.high { ContextPressure::High }
        else if usage >= self.watermarks.low { ContextPressure::Low }
        else { ContextPressure::Normal }
    }

    pub fn tokens_to_free(&self, messages: &[Message], model_limits: &ModelLimits, target: f32) -> u64 {
        let current = estimate_tokens(messages);
        let target_tokens = (model_limits.max_context_tokens as f32 * target) as u64;
        current.saturating_sub(target_tokens)
    }
}

pub fn estimate_tokens(messages: &[Message]) -> u64 {
    messages.iter().map(|m| {
        let content_len = m.content.len() as u64;
        let tool_len: u64 = m.tool_calls.iter().map(|tc| tc.arguments.to_string().len() as u64).sum();
        (content_len + tool_len) / 4
    }).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Role;
    use std::collections::HashSet;

    fn make_messages(total_chars: usize) -> Vec<Message> {
        vec![Message { role: Role::User, content: "x".repeat(total_chars), tool_calls: vec![], tool_call_id: None }]
    }

    fn model_limits(max_ctx: u64) -> ModelLimits {
        ModelLimits { max_context_tokens: max_ctx, max_input_tokens: max_ctx, max_output_tokens: max_ctx / 4, capabilities: HashSet::new() }
    }

    #[test]
    fn normal_pressure_below_low_watermark() {
        let mgr = ContextManager::new(Watermarks::default());
        assert_eq!(mgr.check_pressure(&make_messages(1000), &model_limits(1000)), ContextPressure::Normal);
    }

    #[test]
    fn low_pressure_at_60_percent() {
        let mgr = ContextManager::new(Watermarks::default());
        assert_eq!(mgr.check_pressure(&make_messages(2400), &model_limits(1000)), ContextPressure::Low);
    }

    #[test]
    fn high_pressure_at_80_percent() {
        let mgr = ContextManager::new(Watermarks::default());
        assert_eq!(mgr.check_pressure(&make_messages(3200), &model_limits(1000)), ContextPressure::High);
    }

    #[test]
    fn critical_pressure_at_90_percent() {
        let mgr = ContextManager::new(Watermarks::default());
        assert_eq!(mgr.check_pressure(&make_messages(3600), &model_limits(1000)), ContextPressure::Critical);
    }
}
