use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalModelConfig {
    pub model_path: String,
    pub backend: ModelBackend,
    pub quantization: Option<Quantization>,
    pub max_context_tokens: u64,
    pub max_output_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModelBackend {
    LlamaCpp,
    Candle,
    Ort,
    CoreML,
    Custom(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quantization {
    F16,
    Q8,
    Q4,
    Q2,
}

impl LocalModelConfig {
    /// Estimate memory footprint in bytes based on quantization and model size.
    pub fn estimated_memory_bytes(&self) -> u64 {
        // Rough estimate: context_tokens * bytes_per_token based on quantization
        let bytes_per_param = match self.quantization {
            Some(Quantization::Q2) => 0.25,
            Some(Quantization::Q4) => 0.5,
            Some(Quantization::Q8) => 1.0,
            Some(Quantization::F16) | None => 2.0,
        };
        (self.max_context_tokens as f64 * bytes_per_param * 128.0) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_config(quantization: Option<Quantization>) -> LocalModelConfig {
        LocalModelConfig {
            model_path: "/models/test.gguf".to_string(),
            backend: ModelBackend::LlamaCpp,
            quantization,
            max_context_tokens: 4096,
            max_output_tokens: 512,
        }
    }

    #[test]
    fn memory_estimate_q2() {
        let cfg = base_config(Some(Quantization::Q2));
        // 4096 * 0.25 * 128 = 131072
        assert_eq!(cfg.estimated_memory_bytes(), 131_072);
    }

    #[test]
    fn memory_estimate_q4() {
        let cfg = base_config(Some(Quantization::Q4));
        // 4096 * 0.5 * 128 = 262144
        assert_eq!(cfg.estimated_memory_bytes(), 262_144);
    }

    #[test]
    fn memory_estimate_q8() {
        let cfg = base_config(Some(Quantization::Q8));
        // 4096 * 1.0 * 128 = 524288
        assert_eq!(cfg.estimated_memory_bytes(), 524_288);
    }

    #[test]
    fn memory_estimate_f16() {
        let cfg = base_config(Some(Quantization::F16));
        // 4096 * 2.0 * 128 = 1048576
        assert_eq!(cfg.estimated_memory_bytes(), 1_048_576);
    }

    #[test]
    fn memory_estimate_no_quantization_same_as_f16() {
        let cfg_none = base_config(None);
        let cfg_f16 = base_config(Some(Quantization::F16));
        assert_eq!(cfg_none.estimated_memory_bytes(), cfg_f16.estimated_memory_bytes());
    }

    #[test]
    fn q2_uses_less_memory_than_f16() {
        let q2 = base_config(Some(Quantization::Q2)).estimated_memory_bytes();
        let f16 = base_config(Some(Quantization::F16)).estimated_memory_bytes();
        assert!(q2 < f16);
    }

    #[test]
    fn backend_serialization_roundtrip() {
        let backends = vec![
            ModelBackend::LlamaCpp,
            ModelBackend::Candle,
            ModelBackend::Ort,
            ModelBackend::CoreML,
            ModelBackend::Custom("mybackend".to_string()),
        ];
        for backend in backends {
            let json = serde_json::to_string(&backend).unwrap();
            let back: ModelBackend = serde_json::from_str(&json).unwrap();
            // Compare via re-serialization
            assert_eq!(serde_json::to_string(&back).unwrap(), json);
        }
    }

    #[test]
    fn quantization_serialization_roundtrip() {
        let quants = vec![
            Quantization::F16,
            Quantization::Q8,
            Quantization::Q4,
            Quantization::Q2,
        ];
        for q in quants {
            let json = serde_json::to_string(&q).unwrap();
            let back: Quantization = serde_json::from_str(&json).unwrap();
            assert_eq!(serde_json::to_string(&back).unwrap(), json);
        }
    }

    #[test]
    fn quantization_serialized_names() {
        assert_eq!(serde_json::to_string(&Quantization::F16).unwrap(), "\"f16\"");
        assert_eq!(serde_json::to_string(&Quantization::Q8).unwrap(), "\"q8\"");
        assert_eq!(serde_json::to_string(&Quantization::Q4).unwrap(), "\"q4\"");
        assert_eq!(serde_json::to_string(&Quantization::Q2).unwrap(), "\"q2\"");
    }

    #[test]
    fn backend_serialized_names() {
        assert_eq!(serde_json::to_string(&ModelBackend::LlamaCpp).unwrap(), "\"llamacpp\"");
        assert_eq!(serde_json::to_string(&ModelBackend::Candle).unwrap(), "\"candle\"");
        assert_eq!(serde_json::to_string(&ModelBackend::Ort).unwrap(), "\"ort\"");
        assert_eq!(serde_json::to_string(&ModelBackend::CoreML).unwrap(), "\"coreml\"");
    }

    #[test]
    fn local_model_config_serialization_roundtrip() {
        let cfg = LocalModelConfig {
            model_path: "/models/llama3.gguf".to_string(),
            backend: ModelBackend::LlamaCpp,
            quantization: Some(Quantization::Q4),
            max_context_tokens: 8192,
            max_output_tokens: 1024,
        };
        let json = serde_json::to_string(&cfg).unwrap();
        let back: LocalModelConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.model_path, cfg.model_path);
        assert_eq!(back.max_context_tokens, cfg.max_context_tokens);
        assert_eq!(back.max_output_tokens, cfg.max_output_tokens);
    }
}
