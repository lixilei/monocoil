use monocoil_common::{AgentId, Modality, ResourceUsage};
use std::collections::HashMap;
use serde::Serialize;

#[derive(Debug, Default)]
pub struct AccountingLedger {
    agents: HashMap<AgentId, AgentAccount>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct AgentAccount {
    pub total_tokens: u64,
    pub total_cost_microdollars: u64,
    pub total_steps: u32,
    pub by_modality: HashMap<String, ModalityUsage>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct ModalityUsage {
    pub tokens: u64,
    pub cost_microdollars: u64,
    pub invocations: u32,
}

impl AccountingLedger {
    pub fn new() -> Self { Self::default() }

    pub fn record(&mut self, agent_id: &AgentId, modality: &Modality, usage: &ResourceUsage) {
        let account = self.agents.entry(agent_id.clone()).or_default();
        account.total_tokens += usage.total_tokens();
        account.total_cost_microdollars += usage.cost_microdollars;
        account.total_steps += 1;

        let mod_key = format!("{:?}", modality);
        let mod_usage = account.by_modality.entry(mod_key).or_default();
        mod_usage.tokens += usage.total_tokens();
        mod_usage.cost_microdollars += usage.cost_microdollars;
        mod_usage.invocations += 1;
    }

    pub fn get_account(&self, agent_id: &AgentId) -> Option<&AgentAccount> {
        self.agents.get(agent_id)
    }

    pub fn total_cost(&self) -> u64 {
        self.agents.values().map(|a| a.total_cost_microdollars).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_and_query_agent_costs() {
        let mut ledger = AccountingLedger::new();
        let agent = AgentId("research".into());
        ledger.record(&agent, &Modality::Text, &ResourceUsage { input_tokens: 1000, output_tokens: 500, cost_microdollars: 100 });
        ledger.record(&agent, &Modality::Text, &ResourceUsage { input_tokens: 2000, output_tokens: 1000, cost_microdollars: 200 });
        let account = ledger.get_account(&agent).unwrap();
        assert_eq!(account.total_tokens, 4500);
        assert_eq!(account.total_cost_microdollars, 300);
        assert_eq!(account.total_steps, 2);
    }

    #[test]
    fn multiple_agents_isolated() {
        let mut ledger = AccountingLedger::new();
        let a1 = AgentId("agent1".into());
        let a2 = AgentId("agent2".into());
        ledger.record(&a1, &Modality::Text, &ResourceUsage { input_tokens: 100, output_tokens: 50, cost_microdollars: 10 });
        ledger.record(&a2, &Modality::Vision, &ResourceUsage { input_tokens: 200, output_tokens: 100, cost_microdollars: 50 });
        assert_eq!(ledger.get_account(&a1).unwrap().total_cost_microdollars, 10);
        assert_eq!(ledger.get_account(&a2).unwrap().total_cost_microdollars, 50);
        assert_eq!(ledger.total_cost(), 60);
    }
}
