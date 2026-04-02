use monocoil_runtime::Watermarks;
use serde::Deserialize;
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
pub struct KernelConfig {
    #[serde(default)]
    pub scheduling: SchedulingConfig,
    #[serde(default)]
    pub watermarks: Watermarks,
}

impl Default for KernelConfig {
    fn default() -> Self {
        Self { scheduling: SchedulingConfig::default(), watermarks: Watermarks::default() }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SchedulingConfig {
    #[serde(default = "default_idle_timeout_ms")]
    pub idle_timeout_ms: u64,
    #[serde(default = "default_aging_interval_s")]
    pub aging_interval_s: u64,
    #[serde(default)]
    pub priority_defaults: PriorityDefaultsConfig,
}

impl Default for SchedulingConfig {
    fn default() -> Self {
        Self { idle_timeout_ms: 5000, aging_interval_s: 30, priority_defaults: PriorityDefaultsConfig::default() }
    }
}

impl SchedulingConfig {
    pub fn idle_timeout(&self) -> Duration { Duration::from_millis(self.idle_timeout_ms) }
    pub fn aging_interval(&self) -> Duration { Duration::from_secs(self.aging_interval_s) }
}

#[derive(Debug, Clone, Deserialize)]
pub struct PriorityDefaultsConfig {
    #[serde(default = "default_200")]
    pub user_interactive: u8,
    #[serde(default = "default_150")]
    pub user_background: u8,
    #[serde(default = "default_120")]
    pub external_message: u8,
    #[serde(default = "default_100")]
    pub agent_ipc: u8,
    #[serde(default = "default_50")]
    pub heartbeat: u8,
    #[serde(default = "default_10")]
    pub housekeeping: u8,
}

impl Default for PriorityDefaultsConfig {
    fn default() -> Self {
        Self { user_interactive: 200, user_background: 150, external_message: 120, agent_ipc: 100, heartbeat: 50, housekeeping: 10 }
    }
}

fn default_idle_timeout_ms() -> u64 { 5000 }
fn default_aging_interval_s() -> u64 { 30 }
fn default_200() -> u8 { 200 }
fn default_150() -> u8 { 150 }
fn default_120() -> u8 { 120 }
fn default_100() -> u8 { 100 }
fn default_50() -> u8 { 50 }
fn default_10() -> u8 { 10 }
