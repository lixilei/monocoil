use std::path::Path;
use monocoil_common::{AgentId, ComputeRequirement, ModelCapability, Modality, Tier, SelectionStrategy};
use crate::vm::Budget;
use serde::Deserialize;

/// Fully loaded agent specification, ready for VM creation.
#[derive(Debug, Clone)]
pub struct AgentSpec {
    pub id: AgentId,
    pub description: String,
    pub system_prompt: String,
    pub budget: Budget,
    pub compute: ComputeRequirement,
    pub allowed_tools: Vec<String>,
    pub default_urgency: u8,
    pub preemptible: bool,
}

// --- TOML deserialization structures ---

#[derive(Debug, Deserialize)]
struct AgentToml {
    agent: AgentSection,
    budget: Option<BudgetSection>,
    compute: Option<ComputeSection>,
    tools: Option<ToolsSection>,
    scheduling: Option<SchedulingSection>,
}

#[derive(Debug, Deserialize)]
struct AgentSection {
    name: String,
    description: String,
}

#[derive(Debug, Deserialize)]
struct BudgetSection {
    max_tokens: Option<u64>,
    max_cost_microdollars: Option<u64>,
    max_steps: Option<u32>,
    max_wall_time_s: Option<u64>,
    max_concurrent_tools: Option<u8>,
}

#[derive(Debug, Deserialize)]
struct ComputeSection {
    modality: Option<String>,
    min_tier: Option<String>,
    required_capabilities: Option<Vec<String>>,
    preferred_capabilities: Option<Vec<String>>,
    context_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct ToolsSection {
    allowed: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct SchedulingSection {
    urgency: Option<u8>,
    preemptible: Option<bool>,
}

fn parse_modality(s: &str) -> Modality {
    match s.to_lowercase().as_str() {
        "text" => Modality::Text,
        "vision" => Modality::Vision,
        "audio" => Modality::Audio,
        "video" => Modality::Video,
        "code" => Modality::Code,
        other => Modality::Custom(other.to_string()),
    }
}

fn parse_tier(s: &str) -> Tier {
    match s.to_lowercase().as_str() {
        "low" => Tier::Low,
        "medium" | "med" => Tier::Medium,
        "high" => Tier::High,
        _ => Tier::Low,
    }
}

fn parse_capability(s: &str) -> ModelCapability {
    match s.to_lowercase().as_str() {
        "streaming" => ModelCapability::Streaming,
        "tool_use" | "tooluse" => ModelCapability::ToolUse,
        "vision" => ModelCapability::Vision,
        "thinking" => ModelCapability::Thinking,
        "structured_output" | "structuredoutput" => ModelCapability::StructuredOutput,
        "prompt_caching" | "promptcaching" => ModelCapability::PromptCaching,
        "batching" => ModelCapability::Batching,
        "computer_use" | "computeruse" => ModelCapability::ComputerUse,
        "code_execution" | "codeexecution" => ModelCapability::CodeExecution,
        "audio_input" | "audioinput" => ModelCapability::AudioInput,
        "audio_output" | "audiooutput" => ModelCapability::AudioOutput,
        other => ModelCapability::Custom(other.to_string()),
    }
}

/// Load a single agent from `agents_dir/{name}/agent.toml` and `system.md`.
pub fn load_agent(agents_dir: &Path, name: &str) -> monocoil_common::Result<AgentSpec> {
    let agent_dir = agents_dir.join(name);
    let toml_path = agent_dir.join("agent.toml");
    let system_path = agent_dir.join("system.md");

    let toml_str = std::fs::read_to_string(&toml_path)?;
    let agent_toml: AgentToml = toml::from_str(&toml_str)?;

    let system_prompt = if system_path.exists() {
        std::fs::read_to_string(&system_path)?
    } else {
        String::new()
    };

    let budget = match agent_toml.budget {
        Some(b) => {
            let default = Budget::default();
            Budget {
                max_tokens: b.max_tokens.unwrap_or(default.max_tokens),
                max_cost_microdollars: b.max_cost_microdollars.unwrap_or(default.max_cost_microdollars),
                max_steps: b.max_steps.unwrap_or(default.max_steps),
                max_wall_time_s: b.max_wall_time_s.unwrap_or(default.max_wall_time_s),
                max_concurrent_tools: b.max_concurrent_tools.unwrap_or(default.max_concurrent_tools),
            }
        }
        None => Budget::default(),
    };

    let compute = match agent_toml.compute {
        Some(c) => ComputeRequirement {
            modality: c.modality.as_deref().map(parse_modality).unwrap_or(Modality::Text),
            min_tier: c.min_tier.as_deref().map(parse_tier).unwrap_or(Tier::Low),
            required_capabilities: c.required_capabilities
                .unwrap_or_default()
                .iter()
                .map(|s| parse_capability(s))
                .collect(),
            preferred_capabilities: c.preferred_capabilities
                .unwrap_or_default()
                .iter()
                .map(|s| parse_capability(s))
                .collect(),
            context_size: c.context_size.unwrap_or(0),
            strategy: SelectionStrategy::CostOptimal,
        },
        None => ComputeRequirement::default(),
    };

    let allowed_tools = agent_toml.tools
        .and_then(|t| t.allowed)
        .unwrap_or_default();

    let default_urgency = agent_toml.scheduling.as_ref()
        .and_then(|s| s.urgency)
        .unwrap_or(5);

    let preemptible = agent_toml.scheduling.as_ref()
        .and_then(|s| s.preemptible)
        .unwrap_or(true);

    Ok(AgentSpec {
        id: AgentId(agent_toml.agent.name),
        description: agent_toml.agent.description,
        system_prompt,
        budget,
        compute,
        allowed_tools,
        default_urgency,
        preemptible,
    })
}

/// Load all agents from subdirectories of `agents_dir`.
pub fn load_all_agents(agents_dir: &Path) -> monocoil_common::Result<Vec<AgentSpec>> {
    let mut agents = Vec::new();
    if !agents_dir.exists() {
        return Ok(agents);
    }

    let entries = std::fs::read_dir(agents_dir)?;
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            let agent_toml = entry.path().join("agent.toml");
            if agent_toml.exists() {
                match load_agent(agents_dir, &name) {
                    Ok(spec) => agents.push(spec),
                    Err(e) => {
                        tracing::warn!(agent = %name, error = %e, "Failed to load agent, skipping");
                    }
                }
            }
        }
    }

    Ok(agents)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup_test_agent(dir: &Path) {
        let agent_dir = dir.join("test-agent");
        fs::create_dir_all(&agent_dir).unwrap();

        fs::write(agent_dir.join("agent.toml"), r#"
[agent]
name = "test-agent"
description = "A test agent for unit testing"

[budget]
max_tokens = 500000
max_steps = 50

[compute]
modality = "text"
min_tier = "high"
required_capabilities = ["tool_use"]

[tools]
allowed = ["echo", "shell"]

[scheduling]
urgency = 8
preemptible = false
"#).unwrap();

        fs::write(agent_dir.join("system.md"), "You are a test agent. Follow instructions carefully.").unwrap();
    }

    #[test]
    fn loads_agent_from_filesystem() {
        let dir = std::env::temp_dir().join(format!("monocoil-loader-test-{}", uuid::Uuid::new_v4()));
        setup_test_agent(&dir);

        let spec = load_agent(&dir, "test-agent").unwrap();
        assert_eq!(spec.id, AgentId("test-agent".into()));
        assert_eq!(spec.description, "A test agent for unit testing");
        assert!(spec.system_prompt.contains("test agent"));
        assert_eq!(spec.budget.max_tokens, 500000);
        assert_eq!(spec.budget.max_steps, 50);
        assert_eq!(spec.budget.max_cost_microdollars, Budget::default().max_cost_microdollars);
        assert_eq!(spec.compute.min_tier, Tier::High);
        assert!(spec.compute.required_capabilities.contains(&ModelCapability::ToolUse));
        assert_eq!(spec.allowed_tools, vec!["echo", "shell"]);
        assert_eq!(spec.default_urgency, 8);
        assert!(!spec.preemptible);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn loads_agent_with_defaults() {
        let dir = std::env::temp_dir().join(format!("monocoil-loader-defaults-{}", uuid::Uuid::new_v4()));
        let agent_dir = dir.join("minimal");
        fs::create_dir_all(&agent_dir).unwrap();

        fs::write(agent_dir.join("agent.toml"), r#"
[agent]
name = "minimal"
description = "Minimal agent"
"#).unwrap();

        let spec = load_agent(&dir, "minimal").unwrap();
        assert_eq!(spec.id, AgentId("minimal".into()));
        assert_eq!(spec.system_prompt, ""); // no system.md
        assert_eq!(spec.budget.max_tokens, Budget::default().max_tokens);
        assert_eq!(spec.default_urgency, 5);
        assert!(spec.preemptible);
        assert!(spec.allowed_tools.is_empty());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_all_agents_finds_multiple() {
        let dir = std::env::temp_dir().join(format!("monocoil-loader-all-{}", uuid::Uuid::new_v4()));
        setup_test_agent(&dir);

        // Add a second agent
        let agent2_dir = dir.join("agent-two");
        fs::create_dir_all(&agent2_dir).unwrap();
        fs::write(agent2_dir.join("agent.toml"), r#"
[agent]
name = "agent-two"
description = "Second agent"
"#).unwrap();

        let agents = load_all_agents(&dir).unwrap();
        assert_eq!(agents.len(), 2);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_all_agents_handles_missing_dir() {
        let dir = std::env::temp_dir().join("monocoil-nonexistent-dir");
        let agents = load_all_agents(&dir).unwrap();
        assert!(agents.is_empty());
    }

    #[test]
    fn parse_modality_variants() {
        assert!(matches!(parse_modality("text"), Modality::Text));
        assert!(matches!(parse_modality("Vision"), Modality::Vision));
        assert!(matches!(parse_modality("CODE"), Modality::Code));
        assert!(matches!(parse_modality("custom_thing"), Modality::Custom(_)));
    }

    #[test]
    fn parse_tier_variants() {
        assert_eq!(parse_tier("low"), Tier::Low);
        assert_eq!(parse_tier("Medium"), Tier::Medium);
        assert_eq!(parse_tier("HIGH"), Tier::High);
        assert_eq!(parse_tier("unknown"), Tier::Low);
    }
}
