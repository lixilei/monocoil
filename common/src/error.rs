use thiserror::Error;
use crate::compute::Modality;

#[derive(Debug, Error)]
pub enum MonocoilError {
    #[error("no compute units available for modality {0:?}")]
    NoModality(Modality),

    #[error("no compute unit satisfies requirements: {reason}")]
    NoSuitableUnit { reason: String },

    #[error("agent budget exhausted: {detail}")]
    BudgetExhausted { detail: String },

    #[error("context pressure critical: {detail}")]
    ContextExhausted { detail: String },

    #[error("agent not found: {0}")]
    AgentNotFound(String),

    #[error("provider config error: {0}")]
    ProviderConfig(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("toml parse error: {0}")]
    TomlParse(#[from] toml::de::Error),
}

pub type Result<T> = std::result::Result<T, MonocoilError>;
