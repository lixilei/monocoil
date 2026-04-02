use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Hash, Eq, PartialEq, Serialize, Deserialize)]
pub enum Modality {
    Text,
    Vision,
    Audio,
    Video,
    Code,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Tier {
    Low = 0,
    Medium = 1,
    High = 2,
}

#[derive(Debug, Clone, Hash, Eq, PartialEq, Serialize, Deserialize)]
pub enum ModelCapability {
    Streaming,
    ToolUse,
    Vision,
    Thinking,
    StructuredOutput,
    PromptCaching,
    Batching,
    ComputerUse,
    CodeExecution,
    AudioInput,
    AudioOutput,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelLimits {
    pub max_context_tokens: u64,
    pub max_input_tokens: u64,
    pub max_output_tokens: u64,
    pub capabilities: HashSet<ModelCapability>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostModel {
    pub input_per_mtok: f64,
    pub output_per_mtok: f64,
    pub per_request: f64,
    #[serde(default)]
    pub per_second: Option<f64>,
}

impl CostModel {
    pub fn estimate(&self, input_tokens: u64, output_tokens: u64) -> f64 {
        (input_tokens as f64 * self.input_per_mtok / 1_000_000.0)
            + (output_tokens as f64 * self.output_per_mtok / 1_000_000.0)
            + self.per_request
    }
}

/// API configuration for a provider — how to reach the LLM endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiConfig {
    pub base_url: String,
    pub key_env: String,
    pub format: ApiFormat,
    pub model_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApiFormat {
    OpenAI,
    Anthropic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComputeUnit {
    pub name: String,
    pub modality: Modality,
    pub tier: Tier,
    pub concurrency: usize,
    #[serde(default = "default_latency_ms")]
    pub latency_hint_ms: u64,
    pub limits: ModelLimits,
    pub cost: CostModel,
    pub api: Option<ApiConfig>,
}

fn default_latency_ms() -> u64 {
    2000
}

#[derive(Debug, Clone)]
pub struct ComputeRequirement {
    pub modality: Modality,
    pub min_tier: Tier,
    pub required_capabilities: HashSet<ModelCapability>,
    pub preferred_capabilities: HashSet<ModelCapability>,
    pub context_size: u64,
    pub strategy: SelectionStrategy,
}

impl Default for ComputeRequirement {
    fn default() -> Self {
        Self {
            modality: Modality::Text,
            min_tier: Tier::Low,
            required_capabilities: HashSet::new(),
            preferred_capabilities: HashSet::new(),
            context_size: 0,
            strategy: SelectionStrategy::CostOptimal,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub enum SelectionStrategy {
    #[default]
    CostOptimal,
    LatencyOptimal,
    CapabilityOptimal,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_model_estimates_correctly() {
        let cost = CostModel {
            input_per_mtok: 15.0,
            output_per_mtok: 75.0,
            per_request: 0.0,
            per_second: None,
        };
        let estimate = cost.estimate(1000, 500);
        assert!((estimate - 0.0525).abs() < 1e-10);
    }

    #[test]
    fn tier_ordering() {
        assert!(Tier::Low < Tier::Medium);
        assert!(Tier::Medium < Tier::High);
    }

    #[test]
    fn capability_set_subset_check() {
        let model_caps: HashSet<ModelCapability> = [
            ModelCapability::Streaming,
            ModelCapability::ToolUse,
            ModelCapability::Vision,
        ].into_iter().collect();

        let required: HashSet<ModelCapability> = [
            ModelCapability::ToolUse,
        ].into_iter().collect();

        assert!(required.is_subset(&model_caps));
    }

    #[test]
    fn default_compute_requirement() {
        let req = ComputeRequirement::default();
        assert_eq!(req.modality, Modality::Text);
        assert_eq!(req.min_tier, Tier::Low);
        assert!(req.required_capabilities.is_empty());
    }
}
