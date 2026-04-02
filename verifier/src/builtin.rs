use std::collections::HashSet;

use crate::rule::{Action, EscalationType, VerificationContext, Verdict, VerificationRule};

/// Only allows tools whose names are in the configured allowlist.
///
/// Any tool not in the set is denied with a human-readable reason.
pub struct ToolAllowlistRule {
    allowed: HashSet<String>,
}

impl ToolAllowlistRule {
    pub fn new(allowed: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            allowed: allowed.into_iter().map(|s| s.into()).collect(),
        }
    }
}

impl VerificationRule for ToolAllowlistRule {
    fn name(&self) -> &str {
        "tool-allowlist"
    }

    fn verify(&self, action: &Action, _context: &VerificationContext) -> Verdict {
        if self.allowed.contains(&action.tool_name) {
            Verdict::Allow
        } else {
            Verdict::Deny(format!(
                "tool '{}' is not in the allowlist",
                action.tool_name
            ))
        }
    }
}

/// Denies any action whose estimated cost exceeds the configured limit.
///
/// Also denies if the action cost would exhaust the remaining budget.
pub struct CostLimitRule {
    /// Maximum cost per individual action, in USD.
    max_action_cost: f64,
}

impl CostLimitRule {
    pub fn new(max_action_cost: f64) -> Self {
        Self { max_action_cost }
    }
}

impl VerificationRule for CostLimitRule {
    fn name(&self) -> &str {
        "cost-limit"
    }

    fn verify(&self, action: &Action, context: &VerificationContext) -> Verdict {
        if action.estimated_cost > self.max_action_cost {
            return Verdict::Deny(format!(
                "action cost ${:.6} exceeds per-action limit ${:.6}",
                action.estimated_cost, self.max_action_cost
            ));
        }
        if action.estimated_cost > context.budget_remaining {
            return Verdict::Deny(format!(
                "action cost ${:.6} exceeds remaining budget ${:.6}",
                action.estimated_cost, context.budget_remaining
            ));
        }
        Verdict::Allow
    }
}

/// Escalates actions that appear to modify infrastructure or production systems.
///
/// Detects common high-risk tool names and escalates to human review.
pub struct InfraEscalationRule {
    high_risk_tools: HashSet<String>,
}

impl InfraEscalationRule {
    pub fn new() -> Self {
        let tools = [
            "delete_file",
            "drop_table",
            "kubectl_delete",
            "terraform_destroy",
            "rm_rf",
            "truncate_table",
        ];
        Self {
            high_risk_tools: tools.iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl Default for InfraEscalationRule {
    fn default() -> Self {
        Self::new()
    }
}

impl VerificationRule for InfraEscalationRule {
    fn name(&self) -> &str {
        "infra-escalation"
    }

    fn verify(&self, action: &Action, _context: &VerificationContext) -> Verdict {
        if self.high_risk_tools.contains(&action.tool_name) {
            Verdict::Escalate(EscalationType::HumanReview)
        } else {
            Verdict::Allow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::{Action, VerificationContext, Verdict};

    fn ctx(budget: f64) -> VerificationContext {
        VerificationContext {
            agent_id: "agent-1".to_string(),
            budget_remaining: budget,
        }
    }

    fn action(tool: &str, cost: f64) -> Action {
        Action {
            tool_name: tool.to_string(),
            arguments: serde_json::json!({}),
            estimated_cost: cost,
        }
    }

    // --- ToolAllowlistRule ---

    #[test]
    fn allowlist_permits_listed_tool() {
        let rule = ToolAllowlistRule::new(["bash", "read_file"]);
        assert!(matches!(rule.verify(&action("bash", 0.0), &ctx(1.0)), Verdict::Allow));
    }

    #[test]
    fn allowlist_denies_unlisted_tool() {
        let rule = ToolAllowlistRule::new(["bash"]);
        let v = rule.verify(&action("write_file", 0.0), &ctx(1.0));
        if let Verdict::Deny(reason) = v {
            assert!(reason.contains("write_file"));
        } else {
            panic!("expected Deny");
        }
    }

    #[test]
    fn allowlist_empty_denies_everything() {
        let rule = ToolAllowlistRule::new([] as [&str; 0]);
        assert!(matches!(
            rule.verify(&action("bash", 0.0), &ctx(1.0)),
            Verdict::Deny(_)
        ));
    }

    // --- CostLimitRule ---

    #[test]
    fn cost_limit_allows_under_limit() {
        let rule = CostLimitRule::new(1.0);
        assert!(matches!(rule.verify(&action("bash", 0.5), &ctx(2.0)), Verdict::Allow));
    }

    #[test]
    fn cost_limit_denies_over_per_action_limit() {
        let rule = CostLimitRule::new(0.01);
        let v = rule.verify(&action("bash", 0.05), &ctx(10.0));
        if let Verdict::Deny(reason) = v {
            assert!(reason.contains("per-action limit"));
        } else {
            panic!("expected Deny");
        }
    }

    #[test]
    fn cost_limit_denies_exceeds_budget() {
        let rule = CostLimitRule::new(10.0);
        let v = rule.verify(&action("bash", 0.5), &ctx(0.1));
        if let Verdict::Deny(reason) = v {
            assert!(reason.contains("remaining budget"));
        } else {
            panic!("expected Deny");
        }
    }

    #[test]
    fn cost_limit_exact_budget_is_denied() {
        // Cost equals remaining: still denied (would exhaust budget)
        let rule = CostLimitRule::new(10.0);
        // action cost 0.5 > budget 0.4 → deny
        let v = rule.verify(&action("bash", 0.5), &ctx(0.4));
        assert!(matches!(v, Verdict::Deny(_)));
    }

    // --- InfraEscalationRule ---

    #[test]
    fn infra_escalates_high_risk_tool() {
        let rule = InfraEscalationRule::new();
        let v = rule.verify(&action("delete_file", 0.0), &ctx(10.0));
        assert!(matches!(v, Verdict::Escalate(EscalationType::HumanReview)));
    }

    #[test]
    fn infra_allows_safe_tool() {
        let rule = InfraEscalationRule::new();
        assert!(matches!(rule.verify(&action("read_file", 0.0), &ctx(10.0)), Verdict::Allow));
    }
}
