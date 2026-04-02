use crate::agent::*;
use monocoil_common::{ComputeRequirement, ResourceUsage, ApiConfig};
use monocoil_tools::{ToolCall, ToolSpec};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

pub struct OpenAIRuntime {
    client: Client,
    api_config: ApiConfig,
    tools: Vec<ToolSpec>,
}

// --- Request types ---

#[derive(Debug, Serialize)]
struct OpenAIRequest {
    model: String,
    messages: Vec<OpenAIMessage>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<OpenAITool>,
    max_tokens: u64,
}

#[derive(Debug, Serialize)]
struct OpenAIMessage {
    role: String,
    content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_calls: Option<Vec<OpenAIToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tool_call_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct OpenAIToolCall {
    id: String,
    #[serde(rename = "type")]
    call_type: String,
    function: OpenAIFunction,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct OpenAIFunction {
    name: String,
    arguments: String,
}

#[derive(Debug, Serialize)]
struct OpenAITool {
    #[serde(rename = "type")]
    tool_type: String,
    function: OpenAIFunctionDef,
}

#[derive(Debug, Serialize)]
struct OpenAIFunctionDef {
    name: String,
    description: String,
    parameters: serde_json::Value,
}

// --- Response types ---

#[derive(Debug, Deserialize)]
struct OpenAIResponse {
    choices: Vec<OpenAIChoice>,
    usage: Option<OpenAIUsage>,
}

#[derive(Debug, Deserialize)]
struct OpenAIChoice {
    message: OpenAIResponseMessage,
    #[allow(dead_code)]
    finish_reason: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAIResponseMessage {
    content: Option<String>,
    tool_calls: Option<Vec<OpenAIToolCall>>,
}

#[derive(Debug, Deserialize)]
struct OpenAIUsage {
    prompt_tokens: u64,
    completion_tokens: u64,
}

impl OpenAIRuntime {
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

    fn build_request(&self, messages: &[Message]) -> OpenAIRequest {
        let oai_messages: Vec<OpenAIMessage> = messages.iter().map(|m| {
            let role = match m.role {
                Role::System => "system",
                Role::User => "user",
                Role::Assistant => "assistant",
                Role::Tool => "tool",
            };

            let tool_calls = if m.tool_calls.is_empty() {
                None
            } else {
                Some(m.tool_calls.iter().map(|tc| OpenAIToolCall {
                    id: tc.id.clone(),
                    call_type: "function".to_string(),
                    function: OpenAIFunction {
                        name: tc.tool_name.clone(),
                        arguments: tc.arguments.to_string(),
                    },
                }).collect())
            };

            OpenAIMessage {
                role: role.to_string(),
                content: m.content.clone(),
                tool_calls,
                tool_call_id: m.tool_call_id.clone(),
            }
        }).collect();

        let oai_tools: Vec<OpenAITool> = self.tools.iter().map(|t| OpenAITool {
            tool_type: "function".to_string(),
            function: OpenAIFunctionDef {
                name: t.name.clone(),
                description: t.description.clone(),
                parameters: t.parameters_schema.clone(),
            },
        }).collect();

        OpenAIRequest {
            model: self.api_config.model_id.clone(),
            messages: oai_messages,
            tools: oai_tools,
            max_tokens: 32000,
        }
    }

    fn parse_response(&self, response: OpenAIResponse) -> StepResult {
        let usage = response.usage.map(|u| ResourceUsage {
            input_tokens: u.prompt_tokens,
            output_tokens: u.completion_tokens,
            cost_microdollars: 0, // Caller should compute cost via CostModel
        }).unwrap_or_default();

        let choice = match response.choices.into_iter().next() {
            Some(c) => c,
            None => return StepResult::Complete {
                output: Output { content: "No response from model".to_string() },
                usage,
            },
        };

        // Check for tool calls
        if let Some(tool_calls) = choice.message.tool_calls {
            if !tool_calls.is_empty() {
                let calls: Vec<ToolCall> = tool_calls.into_iter().map(|tc| {
                    let arguments = serde_json::from_str(&tc.function.arguments)
                        .unwrap_or(serde_json::Value::Object(serde_json::Map::new()));
                    ToolCall {
                        id: tc.id,
                        tool_name: tc.function.name,
                        arguments,
                    }
                }).collect();
                return StepResult::ToolCall { calls, usage };
            }
        }

        // Text response
        let content = choice.message.content.unwrap_or_default();
        StepResult::Complete {
            output: Output { content },
            usage,
        }
    }
}

#[async_trait]
impl AgentRuntime for OpenAIRuntime {
    async fn step(&self, messages: &[Message]) -> StepResult {
        let api_key = std::env::var(&self.api_config.key_env).unwrap_or_default();
        let url = format!("{}/chat/completions", self.api_config.base_url);

        let request = self.build_request(messages);

        let response = self.client.post(&url)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await;

        let response = match response {
            Ok(resp) => resp,
            Err(e) => {
                tracing::error!(error = %e, url = %url, model = %self.api_config.model_id, "OpenAI API request failed");
                return StepResult::Complete {
                    output: Output { content: format!("API request failed ({}): {}", self.api_config.model_id, e) },
                    usage: ResourceUsage::default(),
                };
            }
        };

        let status = response.status();
        let body = match response.text().await {
            Ok(b) => b,
            Err(e) => {
                tracing::error!(error = %e, "Failed to read OpenAI response body");
                return StepResult::Complete {
                    output: Output { content: format!("Failed to read response: {}", e) },
                    usage: ResourceUsage::default(),
                };
            }
        };

        if !status.is_success() {
            tracing::error!(status = %status, body = %body, "OpenAI API returned error");
            return StepResult::Complete {
                output: Output { content: format!("API error ({}): {}", status, body) },
                usage: ResourceUsage::default(),
            };
        }

        match serde_json::from_str::<OpenAIResponse>(&body) {
            Ok(parsed) => self.parse_response(parsed),
            Err(e) => {
                tracing::error!(error = %e, body = %body, "Failed to parse OpenAI response");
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
            base_url: "https://api.example.com/v1".to_string(),
            key_env: "TEST_API_KEY".to_string(),
            format: ApiFormat::OpenAI,
            model_id: "test-model".to_string(),
        }
    }

    fn test_tools() -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "echo".to_string(),
            description: "Echoes input back".to_string(),
            parameters_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "msg": { "type": "string" }
                }
            }),
        }]
    }

    #[test]
    fn build_request_converts_messages() {
        let runtime = OpenAIRuntime::new(test_config(), test_tools());
        let messages = vec![
            Message { role: Role::System, content: "You are a helper.".into(), tool_calls: vec![], tool_call_id: None },
            Message { role: Role::User, content: "Hello".into(), tool_calls: vec![], tool_call_id: None },
        ];
        let req = runtime.build_request(&messages);
        assert_eq!(req.model, "test-model");
        assert_eq!(req.messages.len(), 2);
        assert_eq!(req.messages[0].role, "system");
        assert_eq!(req.messages[1].role, "user");
        assert_eq!(req.tools.len(), 1);
        assert_eq!(req.tools[0].function.name, "echo");
    }

    #[test]
    fn build_request_includes_tool_calls() {
        let runtime = OpenAIRuntime::new(test_config(), vec![]);
        let messages = vec![
            Message {
                role: Role::Assistant,
                content: String::new(),
                tool_calls: vec![ToolCall {
                    id: "call_1".into(),
                    tool_name: "echo".into(),
                    arguments: serde_json::json!({"msg": "hi"}),
                }],
                tool_call_id: None,
            },
            Message {
                role: Role::Tool,
                content: r#"{"msg":"hi"}"#.into(),
                tool_calls: vec![],
                tool_call_id: Some("call_1".into()),
            },
        ];
        let req = runtime.build_request(&messages);
        assert_eq!(req.messages[0].role, "assistant");
        assert!(req.messages[0].tool_calls.is_some());
        assert_eq!(req.messages[1].role, "tool");
        assert_eq!(req.messages[1].tool_call_id.as_deref(), Some("call_1"));
    }

    #[test]
    fn parse_response_text_completion() {
        let runtime = OpenAIRuntime::new(test_config(), vec![]);
        let response = OpenAIResponse {
            choices: vec![OpenAIChoice {
                message: OpenAIResponseMessage {
                    content: Some("Hello back!".to_string()),
                    tool_calls: None,
                },
                finish_reason: Some("stop".to_string()),
            }],
            usage: Some(OpenAIUsage { prompt_tokens: 100, completion_tokens: 50 }),
        };
        let result = runtime.parse_response(response);
        match result {
            StepResult::Complete { output, usage } => {
                assert_eq!(output.content, "Hello back!");
                assert_eq!(usage.input_tokens, 100);
                assert_eq!(usage.output_tokens, 50);
            }
            _ => panic!("Expected Complete"),
        }
    }

    #[test]
    fn parse_response_tool_call() {
        let runtime = OpenAIRuntime::new(test_config(), vec![]);
        let response = OpenAIResponse {
            choices: vec![OpenAIChoice {
                message: OpenAIResponseMessage {
                    content: None,
                    tool_calls: Some(vec![OpenAIToolCall {
                        id: "call_abc".to_string(),
                        call_type: "function".to_string(),
                        function: OpenAIFunction {
                            name: "echo".to_string(),
                            arguments: r#"{"msg":"hello"}"#.to_string(),
                        },
                    }]),
                },
                finish_reason: Some("tool_calls".to_string()),
            }],
            usage: Some(OpenAIUsage { prompt_tokens: 80, completion_tokens: 30 }),
        };
        let result = runtime.parse_response(response);
        match result {
            StepResult::ToolCall { calls, usage } => {
                assert_eq!(calls.len(), 1);
                assert_eq!(calls[0].id, "call_abc");
                assert_eq!(calls[0].tool_name, "echo");
                assert_eq!(calls[0].arguments["msg"], "hello");
                assert_eq!(usage.input_tokens, 80);
                assert_eq!(usage.output_tokens, 30);
            }
            _ => panic!("Expected ToolCall"),
        }
    }

    #[test]
    fn parse_response_empty_choices() {
        let runtime = OpenAIRuntime::new(test_config(), vec![]);
        let response = OpenAIResponse {
            choices: vec![],
            usage: None,
        };
        let result = runtime.parse_response(response);
        match result {
            StepResult::Complete { output, .. } => {
                assert_eq!(output.content, "No response from model");
            }
            _ => panic!("Expected Complete"),
        }
    }
}
