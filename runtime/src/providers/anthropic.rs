use crate::agent::*;
use monocoil_common::{ComputeRequirement, ResourceUsage, ApiConfig};
use monocoil_tools::{ToolCall, ToolSpec};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

pub struct AnthropicRuntime {
    client: Client,
    api_config: ApiConfig,
    tools: Vec<ToolSpec>,
}

// --- Request types ---

#[derive(Debug, Serialize)]
struct AnthropicRequest {
    model: String,
    max_tokens: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<AnthropicTool>,
}

#[derive(Debug, Serialize)]
struct AnthropicMessage {
    role: String,
    content: AnthropicContent,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum AnthropicContent {
    Text(String),
    Blocks(Vec<AnthropicBlock>),
}

#[derive(Debug, Serialize)]
#[serde(tag = "type")]
enum AnthropicBlock {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    #[serde(rename = "tool_result")]
    ToolResult {
        tool_use_id: String,
        content: String,
    },
}

#[derive(Debug, Serialize)]
struct AnthropicTool {
    name: String,
    description: String,
    input_schema: serde_json::Value,
}

// --- Response types ---

#[derive(Debug, Deserialize)]
struct AnthropicResponse {
    content: Vec<AnthropicResponseBlock>,
    #[allow(dead_code)]
    stop_reason: Option<String>,
    usage: Option<AnthropicUsage>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum AnthropicResponseBlock {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "tool_use")]
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
}

#[derive(Debug, Deserialize)]
struct AnthropicUsage {
    input_tokens: u64,
    output_tokens: u64,
}

impl AnthropicRuntime {
    pub fn new(api_config: ApiConfig, tools: Vec<ToolSpec>) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            api_config,
            tools,
        }
    }

    fn build_request(&self, messages: &[Message]) -> AnthropicRequest {
        // Extract system prompt from messages
        let system_prompt = messages.iter()
            .find(|m| matches!(m.role, Role::System))
            .map(|m| m.content.clone());

        // Convert non-system messages to Anthropic format.
        // Anthropic expects tool results inside the *user* message content array,
        // and tool_use blocks inside assistant content arrays.
        let mut anthropic_messages: Vec<AnthropicMessage> = Vec::new();

        for msg in messages {
            match msg.role {
                Role::System => continue, // handled as top-level field
                Role::User => {
                    anthropic_messages.push(AnthropicMessage {
                        role: "user".to_string(),
                        content: AnthropicContent::Text(msg.content.clone()),
                    });
                }
                Role::Assistant => {
                    let mut blocks = Vec::new();
                    if !msg.content.is_empty() {
                        blocks.push(AnthropicBlock::Text { text: msg.content.clone() });
                    }
                    for tc in &msg.tool_calls {
                        blocks.push(AnthropicBlock::ToolUse {
                            id: tc.id.clone(),
                            name: tc.tool_name.clone(),
                            input: tc.arguments.clone(),
                        });
                    }
                    if blocks.is_empty() {
                        blocks.push(AnthropicBlock::Text { text: String::new() });
                    }
                    anthropic_messages.push(AnthropicMessage {
                        role: "assistant".to_string(),
                        content: AnthropicContent::Blocks(blocks),
                    });
                }
                Role::Tool => {
                    // Tool results become part of a user message content array.
                    // If the previous message is already a user-role with blocks,
                    // append to it; otherwise create a new user message.
                    let block = AnthropicBlock::ToolResult {
                        tool_use_id: msg.tool_call_id.clone().unwrap_or_default(),
                        content: msg.content.clone(),
                    };
                    if let Some(last) = anthropic_messages.last_mut() {
                        if last.role == "user" {
                            if let AnthropicContent::Blocks(ref mut blocks) = last.content {
                                blocks.push(block);
                                continue;
                            }
                        }
                    }
                    anthropic_messages.push(AnthropicMessage {
                        role: "user".to_string(),
                        content: AnthropicContent::Blocks(vec![block]),
                    });
                }
            }
        }

        let tools: Vec<AnthropicTool> = self.tools.iter().map(|t| AnthropicTool {
            name: t.name.clone(),
            description: t.description.clone(),
            input_schema: t.parameters_schema.clone(),
        }).collect();

        AnthropicRequest {
            model: self.api_config.model_id.clone(),
            max_tokens: 128000,
            system: system_prompt,
            messages: anthropic_messages,
            tools,
        }
    }

    fn parse_response(&self, response: AnthropicResponse) -> StepResult {
        let usage = response.usage.map(|u| ResourceUsage {
            input_tokens: u.input_tokens,
            output_tokens: u.output_tokens,
            cost_microdollars: 0, // Caller should compute cost via CostModel
        }).unwrap_or_default();

        let mut text_parts: Vec<String> = Vec::new();
        let mut tool_calls: Vec<ToolCall> = Vec::new();

        for block in response.content {
            match block {
                AnthropicResponseBlock::Text { text } => {
                    text_parts.push(text);
                }
                AnthropicResponseBlock::ToolUse { id, name, input } => {
                    tool_calls.push(ToolCall {
                        id,
                        tool_name: name,
                        arguments: input,
                    });
                }
            }
        }

        if !tool_calls.is_empty() {
            return StepResult::ToolCall { calls: tool_calls, usage };
        }

        StepResult::Complete {
            output: Output { content: text_parts.join("") },
            usage,
        }
    }
}

#[async_trait]
impl AgentRuntime for AnthropicRuntime {
    async fn step(&self, messages: &[Message]) -> StepResult {
        let api_key = std::env::var(&self.api_config.key_env).unwrap_or_default();
        let url = format!("{}/messages", self.api_config.base_url);

        let request = self.build_request(messages);

        let response = self.client.post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&request)
            .send()
            .await;

        let response = match response {
            Ok(resp) => resp,
            Err(e) => {
                tracing::error!(error = %e, "Anthropic API request failed");
                return StepResult::Complete {
                    output: Output { content: format!("API request failed: {}", e) },
                    usage: ResourceUsage::default(),
                };
            }
        };

        let status = response.status();
        let body = match response.text().await {
            Ok(b) => b,
            Err(e) => {
                tracing::error!(error = %e, "Failed to read Anthropic response body");
                return StepResult::Complete {
                    output: Output { content: format!("Failed to read response: {}", e) },
                    usage: ResourceUsage::default(),
                };
            }
        };

        if !status.is_success() {
            tracing::error!(status = %status, body = %body, "Anthropic API returned error");
            return StepResult::Complete {
                output: Output { content: format!("API error ({}): {}", status, body) },
                usage: ResourceUsage::default(),
            };
        }

        match serde_json::from_str::<AnthropicResponse>(&body) {
            Ok(parsed) => self.parse_response(parsed),
            Err(e) => {
                tracing::error!(error = %e, body = %body, "Failed to parse Anthropic response");
                StepResult::Complete {
                    output: Output { content: format!("Failed to parse response: {}", e) },
                    usage: ResourceUsage::default(),
                }
            }
        }
    }

    fn compute_requirements(&self) -> Vec<ComputeRequirement> {
        vec![ComputeRequirement::default()]
    }

    fn tools(&self) -> Vec<ToolSpec> {
        self.tools.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use monocoil_common::ApiFormat;

    fn test_config() -> ApiConfig {
        ApiConfig {
            base_url: "https://api.anthropic.com/v1".to_string(),
            key_env: "ANTHROPIC_API_KEY".to_string(),
            format: ApiFormat::Anthropic,
            model_id: "example-model".to_string(),
        }
    }

    fn test_tools() -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "shell".to_string(),
            description: "Execute a shell command".to_string(),
            parameters_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" }
                },
                "required": ["command"]
            }),
        }]
    }

    #[test]
    fn build_request_extracts_system_prompt() {
        let runtime = AnthropicRuntime::new(test_config(), test_tools());
        let messages = vec![
            Message { role: Role::System, content: "You are helpful.".into(), tool_calls: vec![], tool_call_id: None },
            Message { role: Role::User, content: "Hi".into(), tool_calls: vec![], tool_call_id: None },
        ];
        let req = runtime.build_request(&messages);
        assert_eq!(req.system.as_deref(), Some("You are helpful."));
        // System message should not appear in messages array
        assert_eq!(req.messages.len(), 1);
        assert_eq!(req.messages[0].role, "user");
    }

    #[test]
    fn build_request_converts_tool_calls() {
        let runtime = AnthropicRuntime::new(test_config(), vec![]);
        let messages = vec![
            Message { role: Role::System, content: "sys".into(), tool_calls: vec![], tool_call_id: None },
            Message { role: Role::User, content: "run echo".into(), tool_calls: vec![], tool_call_id: None },
            Message {
                role: Role::Assistant,
                content: "I'll run that.".into(),
                tool_calls: vec![ToolCall {
                    id: "toolu_1".into(),
                    tool_name: "echo".into(),
                    arguments: serde_json::json!({"msg": "hello"}),
                }],
                tool_call_id: None,
            },
            Message {
                role: Role::Tool,
                content: r#"{"msg":"hello"}"#.into(),
                tool_calls: vec![],
                tool_call_id: Some("toolu_1".into()),
            },
        ];
        let req = runtime.build_request(&messages);
        assert_eq!(req.messages.len(), 3); // user, assistant, user(tool_result)
        assert_eq!(req.messages[1].role, "assistant");
        assert_eq!(req.messages[2].role, "user");
    }

    #[test]
    fn build_request_merges_consecutive_tool_results() {
        let runtime = AnthropicRuntime::new(test_config(), vec![]);
        let messages = vec![
            Message {
                role: Role::Assistant,
                content: String::new(),
                tool_calls: vec![
                    ToolCall { id: "t1".into(), tool_name: "echo".into(), arguments: serde_json::json!({}) },
                    ToolCall { id: "t2".into(), tool_name: "echo".into(), arguments: serde_json::json!({}) },
                ],
                tool_call_id: None,
            },
            Message { role: Role::Tool, content: "r1".into(), tool_calls: vec![], tool_call_id: Some("t1".into()) },
            Message { role: Role::Tool, content: "r2".into(), tool_calls: vec![], tool_call_id: Some("t2".into()) },
        ];
        let req = runtime.build_request(&messages);
        // Both tool results should be merged into one user message
        assert_eq!(req.messages.len(), 2); // assistant + user(2 tool_results)
        if let AnthropicContent::Blocks(ref blocks) = req.messages[1].content {
            assert_eq!(blocks.len(), 2);
        } else {
            panic!("Expected Blocks content");
        }
    }

    #[test]
    fn parse_response_text_only() {
        let runtime = AnthropicRuntime::new(test_config(), vec![]);
        let response = AnthropicResponse {
            content: vec![AnthropicResponseBlock::Text { text: "Hello!".to_string() }],
            stop_reason: Some("end_turn".to_string()),
            usage: Some(AnthropicUsage { input_tokens: 200, output_tokens: 10 }),
        };
        let result = runtime.parse_response(response);
        match result {
            StepResult::Complete { output, usage } => {
                assert_eq!(output.content, "Hello!");
                assert_eq!(usage.input_tokens, 200);
                assert_eq!(usage.output_tokens, 10);
            }
            _ => panic!("Expected Complete"),
        }
    }

    #[test]
    fn parse_response_tool_use() {
        let runtime = AnthropicRuntime::new(test_config(), vec![]);
        let response = AnthropicResponse {
            content: vec![
                AnthropicResponseBlock::Text { text: "Let me run that.".to_string() },
                AnthropicResponseBlock::ToolUse {
                    id: "toolu_abc".to_string(),
                    name: "shell".to_string(),
                    input: serde_json::json!({"command": "ls"}),
                },
            ],
            stop_reason: Some("tool_use".to_string()),
            usage: Some(AnthropicUsage { input_tokens: 150, output_tokens: 40 }),
        };
        let result = runtime.parse_response(response);
        match result {
            StepResult::ToolCall { calls, usage } => {
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0].id, "toolu_abc");
                assert_eq!(calls[0].tool_name, "shell");
                assert_eq!(calls[0].arguments["command"], "ls");
                assert_eq!(usage.input_tokens, 150);
            }
            _ => panic!("Expected ToolCall"),
        }
    }

    #[test]
    fn parse_response_empty_content() {
        let runtime = AnthropicRuntime::new(test_config(), vec![]);
        let response = AnthropicResponse {
            content: vec![],
            stop_reason: Some("end_turn".to_string()),
            usage: None,
        };
        let result = runtime.parse_response(response);
        match result {
            StepResult::Complete { output, .. } => {
                assert_eq!(output.content, "");
            }
            _ => panic!("Expected Complete"),
        }
    }
}
