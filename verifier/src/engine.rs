use tracing::{debug, warn};

use crate::rule::{Action, VerificationContext, Verdict, VerificationRule};

/// Deterministic verification engine.
///
/// Runs a sequential rule chain over each proposed action. Returns the
/// first non-`Allow` verdict encountered, or `Allow` if all rules pass.
///
/// Rules are evaluated in insertion order. The chain is non-bypassable:
/// every `Action` must pass through `verify()` before execution.
///
/// Safety target: ISO 26262 ASIL-B — no panics, no `.unwrap()`.
pub struct VerificationEngine {
    rules: Vec<Box<dyn VerificationRule>>,
}

impl VerificationEngine {
    pub fn new() -> Self {
        Self { rules: Vec::new() }
    }

    /// Append a rule to the chain. Rules are evaluated in insertion order.
    pub fn add_rule(&mut self, rule: Box<dyn VerificationRule>) {
        debug!(rule = rule.name(), "registered verification rule");
        self.rules.push(rule);
    }

    /// Run all rules and return the first non-Allow verdict, or Allow.
    pub fn verify(&self, action: &Action, context: &VerificationContext) -> Verdict {
        for rule in &self.rules {
            let verdict = rule.verify(action, context);
            match &verdict {
                Verdict::Allow => {
                    debug!(
                        rule = rule.name(),
                        tool = action.tool_name,
                        "rule passed"
                    );
                }
                Verdict::Deny(reason) => {
                    warn!(
                        rule = rule.name(),
                        tool = action.tool_name,
                        reason = reason.as_str(),
                        "action denied"
                    );
                    return verdict;
                }
                Verdict::Modify(_) => {
                    debug!(rule = rule.name(), tool = action.tool_name, "action modified");
                    return verdict;
                }
                Verdict::Escalate(esc) => {
                    warn!(
                        rule = rule.name(),
                        tool = action.tool_name,
                        escalation = ?esc,
                        "action escalated"
                    );
                    return verdict;
                }
            }
        }
        Verdict::Allow
    }
}

impl Default for VerificationEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule::{Action, VerificationContext, Verdict, VerificationRule};

    struct AllowAll;
    impl VerificationRule for AllowAll {
        fn name(&self) -> &str { "allow-all" }
        fn verify(&self, _: &Action, _: &VerificationContext) -> Verdict { Verdict::Allow }
    }

    struct DenyAll;
    impl VerificationRule for DenyAll {
        fn name(&self) -> &str { "deny-all" }
        fn verify(&self, _: &Action, _: &VerificationContext) -> Verdict {
            Verdict::Deny("test denial".to_string())
        }
    }

    fn test_action() -> Action {
        Action {
            tool_name: "bash".to_string(),
            arguments: serde_json::json!({}),
            estimated_cost: 0.0,
        }
    }

    fn test_ctx() -> VerificationContext {
        VerificationContext {
            agent_id: "test-agent".to_string(),
            budget_remaining: 1.0,
        }
    }

    #[test]
    fn empty_engine_allows_all() {
        let engine = VerificationEngine::new();
        let verdict = engine.verify(&test_action(), &test_ctx());
        assert!(matches!(verdict, Verdict::Allow));
    }

    #[test]
    fn all_allow_rules_returns_allow() {
        let mut engine = VerificationEngine::new();
        engine.add_rule(Box::new(AllowAll));
        engine.add_rule(Box::new(AllowAll));
        let verdict = engine.verify(&test_action(), &test_ctx());
        assert!(matches!(verdict, Verdict::Allow));
    }

    #[test]
    fn deny_rule_short_circuits() {
        let mut engine = VerificationEngine::new();
        engine.add_rule(Box::new(AllowAll));
        engine.add_rule(Box::new(DenyAll));
        engine.add_rule(Box::new(AllowAll)); // must not be reached
        let verdict = engine.verify(&test_action(), &test_ctx());
        assert!(matches!(verdict, Verdict::Deny(_)));
    }

    #[test]
    fn deny_reason_is_preserved() {
        let mut engine = VerificationEngine::new();
        engine.add_rule(Box::new(DenyAll));
        let verdict = engine.verify(&test_action(), &test_ctx());
        if let Verdict::Deny(reason) = verdict {
            assert_eq!(reason, "test denial");
        } else {
            panic!("expected Deny");
        }
    }
}
