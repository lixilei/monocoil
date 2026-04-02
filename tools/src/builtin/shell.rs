use async_trait::async_trait;
use crate::spec::{ToolCall, ToolResult, ToolOutput, ToolSpec};
use crate::registry::ToolExecutor;

/// Shell tool: executes a bash command and returns stdout/stderr.
pub struct ShellTool {
    /// Maximum execution time in seconds. Defaults to 30.
    pub timeout_secs: u64,
}

impl Default for ShellTool {
    fn default() -> Self {
        Self { timeout_secs: 30 }
    }
}

#[async_trait]
impl ToolExecutor for ShellTool {
    fn available_tools(&self) -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "shell".to_string(),
            description: "Execute a bash command and return stdout and stderr.".to_string(),
            parameters_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "command": {
                        "type": "string",
                        "description": "The bash command to execute"
                    }
                },
                "required": ["command"]
            }),
        }]
    }

    async fn execute(&self, call: &ToolCall) -> ToolResult {
        let command = match call.arguments.get("command").and_then(|v| v.as_str()) {
            Some(cmd) => cmd,
            None => {
                return ToolResult {
                    call_id: call.id.clone(),
                    output: ToolOutput::Error("Missing required parameter: command".to_string()),
                };
            }
        };

        let result = tokio::process::Command::new("bash")
            .arg("-c")
            .arg(command)
            .output()
            .await;

        match result {
            Ok(output) => {
                let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).to_string();
                let exit_code = output.status.code().unwrap_or(-1);

                ToolResult {
                    call_id: call.id.clone(),
                    output: ToolOutput::Success(serde_json::json!({
                        "stdout": stdout,
                        "stderr": stderr,
                        "exit_code": exit_code
                    })),
                }
            }
            Err(e) => {
                ToolResult {
                    call_id: call.id.clone(),
                    output: ToolOutput::Error(format!("Failed to execute command: {}", e)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn shell_executes_simple_command() {
        let tool = ShellTool::default();
        let call = ToolCall {
            id: "s1".into(),
            tool_name: "shell".into(),
            arguments: serde_json::json!({"command": "echo hello"}),
        };
        let result = tool.execute(&call).await;
        match &result.output {
            ToolOutput::Success(v) => {
                assert_eq!(v["stdout"].as_str().unwrap().trim(), "hello");
                assert_eq!(v["exit_code"], 0);
            }
            ToolOutput::Error(e) => panic!("Expected success, got error: {}", e),
        }
    }

    #[tokio::test]
    async fn shell_captures_stderr() {
        let tool = ShellTool::default();
        let call = ToolCall {
            id: "s2".into(),
            tool_name: "shell".into(),
            arguments: serde_json::json!({"command": "echo error >&2"}),
        };
        let result = tool.execute(&call).await;
        match &result.output {
            ToolOutput::Success(v) => {
                assert_eq!(v["stderr"].as_str().unwrap().trim(), "error");
            }
            ToolOutput::Error(e) => panic!("Expected success, got error: {}", e),
        }
    }

    #[tokio::test]
    async fn shell_reports_exit_code() {
        let tool = ShellTool::default();
        let call = ToolCall {
            id: "s3".into(),
            tool_name: "shell".into(),
            arguments: serde_json::json!({"command": "exit 42"}),
        };
        let result = tool.execute(&call).await;
        match &result.output {
            ToolOutput::Success(v) => {
                assert_eq!(v["exit_code"], 42);
            }
            ToolOutput::Error(e) => panic!("Expected success, got error: {}", e),
        }
    }

    #[tokio::test]
    async fn shell_missing_command() {
        let tool = ShellTool::default();
        let call = ToolCall {
            id: "s4".into(),
            tool_name: "shell".into(),
            arguments: serde_json::json!({}),
        };
        let result = tool.execute(&call).await;
        assert!(matches!(result.output, ToolOutput::Error(_)));
    }

    #[test]
    fn shell_tool_spec() {
        let tool = ShellTool::default();
        let specs = tool.available_tools();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "shell");
    }
}
