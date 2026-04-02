use crate::agent::Message;
use crate::vm::{AgentVM, Budget};
use monocoil_common::{AgentId, TaskId};

pub fn spawn_vm(task_id: TaskId, agent_id: AgentId, system_prompt: String, user_input: String, budget: Budget) -> AgentVM {
    let mut vm = AgentVM::new(task_id, agent_id, system_prompt, budget);
    vm.messages.push(Message {
        role: crate::agent::Role::User,
        content: user_input,
        tool_calls: vec![],
        tool_call_id: None,
    });
    vm
}
