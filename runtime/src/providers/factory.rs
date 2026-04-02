use monocoil_common::{ApiFormat, ComputeUnit};
use monocoil_tools::ToolSpec;
use crate::agent::AgentRuntime;
use super::openai::OpenAIRuntime;
use super::anthropic::AnthropicRuntime;

/// Create an AgentRuntime from a ComputeUnit's API config.
pub fn create_runtime(unit: &ComputeUnit, tools: Vec<ToolSpec>) -> Option<Box<dyn AgentRuntime>> {
    let api = unit.api.as_ref()?;
    Some(match api.format {
        ApiFormat::OpenAI => Box::new(OpenAIRuntime::new(api.clone(), tools)),
        ApiFormat::Anthropic => Box::new(AnthropicRuntime::new(api.clone(), tools)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_common::*;
    use std::collections::HashSet;

    fn test_unit(format: ApiFormat) -> ComputeUnit {
        ComputeUnit {
            name: "test-unit".to_string(),
            modality: Modality::Text,
            tier: Tier::High,
            concurrency: 4,
            latency_hint_ms: 2000,
            limits: ModelLimits {
                max_context_tokens: 200000,
                max_input_tokens: 200000,
                max_output_tokens: 128000,
                capabilities: HashSet::new(),
            },
            cost: CostModel {
                input_per_mtok: 15.0,
                output_per_mtok: 75.0,
                per_request: 0.0,
                per_second: None,
            },
            api: Some(ApiConfig {
                base_url: "https://api.example.com".to_string(),
                key_env: "TEST_KEY".to_string(),
                format,
                model_id: "test-model".to_string(),
            }),
        }
    }

    #[test]
    fn creates_openai_runtime() {
        let unit = test_unit(ApiFormat::OpenAI);
        let runtime = create_runtime(&unit, vec![]);
        assert!(runtime.is_some());
    }

    #[test]
    fn creates_anthropic_runtime() {
        let unit = test_unit(ApiFormat::Anthropic);
        let runtime = create_runtime(&unit, vec![]);
        assert!(runtime.is_some());
    }

    #[test]
    fn returns_none_without_api_config() {
        let mut unit = test_unit(ApiFormat::OpenAI);
        unit.api = None;
        let runtime = create_runtime(&unit, vec![]);
        assert!(runtime.is_none());
    }
}
