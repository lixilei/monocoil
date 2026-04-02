use serde::{Deserialize, Serialize};

/// An agent-proposed action that must pass verification before execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    pub tool_name: String,
    pub arguments: serde_json::Value,
    /// Estimated cost of executing this action, in USD.
    pub estimated_cost: f64,
}

/// Runtime context available to verification rules.
#[derive(Debug, Clone)]
pub struct VerificationContext {
    pub agent_id: String,
    pub budget_remaining: f64,
}

/// Type of escalation requested when a rule cannot make a final decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EscalationType {
    /// Request human review before proceeding.
    HumanReview,
    /// Escalate to a higher-privilege agent.
    SupervisorAgent,
    /// Log and defer for async review; block execution for now.
    DeferredReview,
}

/// The outcome of running a single verification rule.
#[derive(Debug, Clone)]
pub enum Verdict {
    /// The action is permitted as-is.
    Allow,
    /// The action is denied. The `String` is a human-readable reason.
    Deny(String),
    /// The action is permitted but must be replaced with the modified version.
    Modify(Action),
    /// The rule cannot decide; escalate to the given channel.
    Escalate(EscalationType),
}

/// A composable, deterministic verification rule.
///
/// Every implementation must be `Send + Sync` so the engine can be shared
/// across async tasks. No `.unwrap()` or `.expect()` is permitted here —
/// all errors must map to a `Verdict`.
pub trait VerificationRule: Send + Sync {
    /// Short identifier used in audit logs (e.g. `"tool-allowlist"`).
    fn name(&self) -> &str;

    /// Evaluate the rule. Must be deterministic and infallible.
    fn verify(&self, action: &Action, context: &VerificationContext) -> Verdict;
}
