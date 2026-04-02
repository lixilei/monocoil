use monocoil_common::*;
use ordered_float::OrderedFloat;
use std::collections::HashMap;
use std::path::Path;
use tokio::sync::Semaphore;
use std::sync::Arc;

pub struct ComputeLease {
    pub unit: ComputeUnit,
    _permit: tokio::sync::OwnedSemaphorePermit,
}

pub struct ComputePool {
    units: Vec<ComputeUnit>,
    semaphores: HashMap<String, Arc<Semaphore>>,
}

#[derive(Debug, serde::Deserialize)]
struct ProviderToml {
    provider: ProviderSection,
    limits: LimitsSection,
    cost: CostSection,
    api: Option<ApiSection>,
}

#[derive(Debug, serde::Deserialize)]
struct ApiSection {
    base_url: String,
    key_env: String,
    format: String,
    model_id: String,
}

#[derive(Debug, serde::Deserialize)]
struct ProviderSection {
    name: String,
    modality: String,
    tier: String,
    concurrency: usize,
}

#[derive(Debug, serde::Deserialize)]
struct LimitsSection {
    max_context_tokens: u64,
    max_input_tokens: u64,
    max_output_tokens: u64,
    #[serde(default)]
    capabilities: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct CostSection {
    input_per_mtok: f64,
    output_per_mtok: f64,
    per_request: f64,
    #[serde(default)]
    per_second: Option<f64>,
}

fn parse_modality(s: &str) -> Modality {
    match s.to_lowercase().as_str() {
        "text" => Modality::Text, "vision" => Modality::Vision,
        "audio" => Modality::Audio, "video" => Modality::Video,
        "code" => Modality::Code, other => Modality::Custom(other.to_string()),
    }
}

fn parse_tier(s: &str) -> Tier {
    match s.to_lowercase().as_str() {
        "low" => Tier::Low, "medium" => Tier::Medium, "high" => Tier::High, _ => Tier::Medium,
    }
}

fn parse_capability(s: &str) -> ModelCapability {
    match s.to_lowercase().as_str() {
        "streaming" => ModelCapability::Streaming, "tool_use" => ModelCapability::ToolUse,
        "vision" => ModelCapability::Vision, "thinking" => ModelCapability::Thinking,
        "structured_output" => ModelCapability::StructuredOutput, "prompt_caching" => ModelCapability::PromptCaching,
        "batching" => ModelCapability::Batching, "computer_use" => ModelCapability::ComputerUse,
        "code_execution" => ModelCapability::CodeExecution, "audio_input" => ModelCapability::AudioInput,
        "audio_output" => ModelCapability::AudioOutput, other => ModelCapability::Custom(other.to_string()),
    }
}

impl ComputePool {
    pub fn from_filesystem(providers_dir: &Path) -> monocoil_common::Result<Self> {
        let mut units = Vec::new();
        let mut semaphores = HashMap::new();
        if !providers_dir.exists() { return Ok(Self { units, semaphores }); }
        for modality_entry in std::fs::read_dir(providers_dir)? {
            let modality_entry = modality_entry?;
            if !modality_entry.file_type()?.is_dir() { continue; }
            for provider_entry in std::fs::read_dir(modality_entry.path())? {
                let provider_entry = provider_entry?;
                if !provider_entry.file_type()?.is_dir() { continue; }
                let toml_path = provider_entry.path().join("provider.toml");
                if !toml_path.exists() { continue; }
                let content = std::fs::read_to_string(&toml_path)?;
                let parsed: ProviderToml = toml::from_str(&content).map_err(|e| {
                    MonocoilError::ProviderConfig(format!("{}: {}", toml_path.display(), e))
                })?;
                let unit = ComputeUnit {
                    name: parsed.provider.name.clone(),
                    modality: parse_modality(&parsed.provider.modality),
                    tier: parse_tier(&parsed.provider.tier),
                    concurrency: parsed.provider.concurrency,
                    latency_hint_ms: 2000,
                    limits: ModelLimits {
                        max_context_tokens: parsed.limits.max_context_tokens,
                        max_input_tokens: parsed.limits.max_input_tokens,
                        max_output_tokens: parsed.limits.max_output_tokens,
                        capabilities: parsed.limits.capabilities.iter().map(|s| parse_capability(s)).collect(),
                    },
                    cost: CostModel {
                        input_per_mtok: parsed.cost.input_per_mtok,
                        output_per_mtok: parsed.cost.output_per_mtok,
                        per_request: parsed.cost.per_request,
                        per_second: parsed.cost.per_second,
                    },
                    api: parsed.api.map(|a| monocoil_common::ApiConfig {
                        base_url: a.base_url,
                        key_env: a.key_env,
                        format: match a.format.to_lowercase().as_str() {
                            "anthropic" => monocoil_common::ApiFormat::Anthropic,
                            _ => monocoil_common::ApiFormat::OpenAI,
                        },
                        model_id: a.model_id,
                    }),
                };
                semaphores.insert(unit.name.clone(), Arc::new(Semaphore::new(unit.concurrency)));
                units.push(unit);
            }
        }
        Ok(Self { units, semaphores })
    }

    pub fn from_units(units: Vec<ComputeUnit>) -> Self {
        let semaphores = units.iter().map(|u| (u.name.clone(), Arc::new(Semaphore::new(u.concurrency)))).collect();
        Self { units, semaphores }
    }

    pub async fn acquire(&self, req: &ComputeRequirement) -> monocoil_common::Result<ComputeLease> {
        let unit = self.units.iter()
            .filter(|u| u.modality == req.modality)
            .filter(|u| u.tier >= req.min_tier)
            .filter(|u| u.limits.max_context_tokens >= req.context_size)
            .filter(|u| req.required_capabilities.is_subset(&u.limits.capabilities))
            .min_by_key(|u| match req.strategy {
                SelectionStrategy::CostOptimal => OrderedFloat(u.cost.input_per_mtok),
                SelectionStrategy::LatencyOptimal => OrderedFloat(u.latency_hint_ms as f64),
                SelectionStrategy::CapabilityOptimal => OrderedFloat(-(u.tier as i32 as f64)),
            })
            .cloned()
            .ok_or_else(|| MonocoilError::NoSuitableUnit {
                reason: format!("modality={:?} min_tier={:?}", req.modality, req.min_tier),
            })?;
        let sem = self.semaphores[&unit.name].clone();
        let permit = sem.acquire_owned().await.map_err(|_| MonocoilError::NoSuitableUnit { reason: "semaphore closed".into() })?;
        Ok(ComputeLease { unit, _permit: permit })
    }

    pub fn units(&self) -> &[ComputeUnit] { &self.units }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opus_unit() -> ComputeUnit {
        ComputeUnit {
            name: "claude-opus".into(), modality: Modality::Text, tier: Tier::High,
            concurrency: 5, latency_hint_ms: 3000,
            limits: ModelLimits {
                max_context_tokens: 200_000, max_input_tokens: 200_000, max_output_tokens: 32_000,
                capabilities: [ModelCapability::Streaming, ModelCapability::ToolUse, ModelCapability::Vision, ModelCapability::Thinking].into_iter().collect(),
            },
            cost: CostModel { input_per_mtok: 15.0, output_per_mtok: 75.0, per_request: 0.0, per_second: None },
            api: None,
        }
    }

    fn haiku_unit() -> ComputeUnit {
        ComputeUnit {
            name: "claude-haiku".into(), modality: Modality::Text, tier: Tier::Low,
            concurrency: 50, latency_hint_ms: 500,
            limits: ModelLimits {
                max_context_tokens: 200_000, max_input_tokens: 200_000, max_output_tokens: 8_192,
                capabilities: [ModelCapability::Streaming, ModelCapability::ToolUse].into_iter().collect(),
            },
            cost: CostModel { input_per_mtok: 0.80, output_per_mtok: 4.0, per_request: 0.0, per_second: None },
            api: None,
        }
    }

    #[tokio::test]
    async fn acquire_selects_cheapest_matching() {
        let pool = ComputePool::from_units(vec![opus_unit(), haiku_unit()]);
        let req = ComputeRequirement { modality: Modality::Text, min_tier: Tier::Low, strategy: SelectionStrategy::CostOptimal, ..Default::default() };
        let lease = pool.acquire(&req).await.unwrap();
        assert_eq!(lease.unit.name, "claude-haiku");
    }

    #[tokio::test]
    async fn acquire_respects_min_tier() {
        let pool = ComputePool::from_units(vec![opus_unit(), haiku_unit()]);
        let req = ComputeRequirement { modality: Modality::Text, min_tier: Tier::High, strategy: SelectionStrategy::CostOptimal, ..Default::default() };
        let lease = pool.acquire(&req).await.unwrap();
        assert_eq!(lease.unit.name, "claude-opus");
    }

    #[tokio::test]
    async fn acquire_respects_capability_requirements() {
        let pool = ComputePool::from_units(vec![opus_unit(), haiku_unit()]);
        let req = ComputeRequirement {
            modality: Modality::Text, min_tier: Tier::Low,
            required_capabilities: [ModelCapability::Thinking].into_iter().collect(),
            strategy: SelectionStrategy::CostOptimal, ..Default::default()
        };
        let lease = pool.acquire(&req).await.unwrap();
        assert_eq!(lease.unit.name, "claude-opus");
    }

    #[tokio::test]
    async fn acquire_respects_context_size() {
        let mut small = haiku_unit();
        small.limits.max_context_tokens = 8_000;
        small.name = "small-model".into();
        let pool = ComputePool::from_units(vec![opus_unit(), small]);
        let req = ComputeRequirement { modality: Modality::Text, min_tier: Tier::Low, context_size: 50_000, strategy: SelectionStrategy::CostOptimal, ..Default::default() };
        let lease = pool.acquire(&req).await.unwrap();
        assert_eq!(lease.unit.name, "claude-opus");
    }

    #[tokio::test]
    async fn acquire_fails_when_no_match() {
        let pool = ComputePool::from_units(vec![opus_unit()]);
        let req = ComputeRequirement { modality: Modality::Audio, min_tier: Tier::Low, ..Default::default() };
        assert!(pool.acquire(&req).await.is_err());
    }

    #[test]
    fn from_filesystem_with_test_fixtures() {
        let dir = std::env::temp_dir().join(format!("monocoil-providers-{}", uuid::Uuid::new_v4()));
        let opus_dir = dir.join("text").join("claude-opus");
        std::fs::create_dir_all(&opus_dir).unwrap();
        std::fs::write(opus_dir.join("provider.toml"), r#"
[provider]
name = "claude-opus"
modality = "text"
tier = "high"
concurrency = 5
[limits]
max_context_tokens = 200000
max_input_tokens = 200000
max_output_tokens = 32000
capabilities = ["streaming", "tool_use", "thinking"]
[cost]
input_per_mtok = 15.0
output_per_mtok = 75.0
per_request = 0.0
"#).unwrap();
        let pool = ComputePool::from_filesystem(&dir).unwrap();
        assert_eq!(pool.units().len(), 1);
        assert_eq!(pool.units()[0].name, "claude-opus");
        assert_eq!(pool.units()[0].tier, Tier::High);
        assert!(pool.units()[0].limits.capabilities.contains(&ModelCapability::Thinking));
        std::fs::remove_dir_all(&dir).ok();
    }
}
