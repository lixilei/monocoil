use async_trait::async_trait;
use crate::spec::{ToolCall, ToolResult, ToolSpec};

#[async_trait]
pub trait ToolExecutor: Send + Sync {
    fn available_tools(&self) -> Vec<ToolSpec>;
    async fn execute(&self, call: &ToolCall) -> ToolResult;
}

pub struct ToolRegistry {
    executors: Vec<Box<dyn ToolExecutor>>,
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self { executors: Vec::new() }
    }

    pub fn register(&mut self, executor: Box<dyn ToolExecutor>) {
        self.executors.push(executor);
    }

    pub fn all_tools(&self) -> Vec<ToolSpec> {
        self.executors.iter().flat_map(|e| e.available_tools()).collect()
    }

    pub async fn execute(&self, call: &ToolCall) -> Option<ToolResult> {
        for executor in &self.executors {
            let tools = executor.available_tools();
            if tools.iter().any(|t| t.name == call.tool_name) {
                return Some(executor.execute(call).await);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::*;

    struct EchoTool;

    #[async_trait]
    impl ToolExecutor for EchoTool {
        fn available_tools(&self) -> Vec<ToolSpec> {
            vec![ToolSpec {
                name: "echo".into(),
                description: "Echoes input".into(),
                parameters_schema: serde_json::json!({"type": "object"}),
            }]
        }
        async fn execute(&self, call: &ToolCall) -> ToolResult {
            ToolResult {
                call_id: call.id.clone(),
                output: ToolOutput::Success(call.arguments.clone()),
            }
        }
    }

    #[tokio::test]
    async fn registry_dispatches_to_correct_executor() {
        let mut registry = ToolRegistry::new();
        registry.register(Box::new(EchoTool));
        let call = ToolCall { id: "c1".into(), tool_name: "echo".into(), arguments: serde_json::json!({"msg": "hello"}) };
        let result = registry.execute(&call).await.unwrap();
        assert!(matches!(result.output, ToolOutput::Success(_)));
    }

    #[tokio::test]
    async fn unknown_tool_returns_none() {
        let registry = ToolRegistry::new();
        let call = ToolCall { id: "c1".into(), tool_name: "nonexistent".into(), arguments: serde_json::Value::Null };
        assert!(registry.execute(&call).await.is_none());
    }
}
