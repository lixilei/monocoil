use async_trait::async_trait;
use crate::spec::{ToolCall, ToolResult, ToolOutput, ToolSpec};
use crate::registry::ToolExecutor;

/// Echo tool: returns the input arguments as output. Useful for testing.
pub struct EchoTool;

#[async_trait]
impl ToolExecutor for EchoTool {
    fn available_tools(&self) -> Vec<ToolSpec> {
        vec![ToolSpec {
            name: "echo".to_string(),
            description: "Returns the input arguments as output. Useful for testing.".to_string(),
            parameters_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "message": {
                        "type": "string",
                        "description": "The message to echo back"
                    }
                },
                "required": ["message"]
            }),
        }]
    }

    async fn execute(&self, call: &ToolCall) -> ToolResult {
        let message = call.arguments.get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        ToolResult {
            call_id: call.id.clone(),
            output: ToolOutput::Success(serde_json::json!({
                "echoed": message
            })),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn echo_returns_input() {
        let tool = EchoTool;
        let call = ToolCall {
            id: "c1".into(),
            tool_name: "echo".into(),
            arguments: serde_json::json!({"message": "hello world"}),
        };
        let result = tool.execute(&call).await;
        assert_eq!(result.call_id, "c1");
        match result.output {
            ToolOutput::Success(v) => assert_eq!(v["echoed"], "hello world"),
            _ => panic!("Expected Success"),
        }
    }

    #[tokio::test]
    async fn echo_handles_missing_message() {
        let tool = EchoTool;
        let call = ToolCall {
            id: "c2".into(),
            tool_name: "echo".into(),
            arguments: serde_json::json!({}),
        };
        let result = tool.execute(&call).await;
        match result.output {
            ToolOutput::Success(v) => assert_eq!(v["echoed"], ""),
            _ => panic!("Expected Success"),
        }
    }

    #[test]
    fn echo_tool_spec() {
        let tool = EchoTool;
        let specs = tool.available_tools();
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].name, "echo");
    }
}
