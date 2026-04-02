use crate::{LocalModelConfig, PersistentKVCache};

/// Status of a local model.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelStatus {
    NotLoaded,
    Loading,
    Ready,
    Error(String),
}

/// Edge runtime manager — handles local model lifecycle.
pub struct EdgeModelManager {
    config: LocalModelConfig,
    status: ModelStatus,
    cache: PersistentKVCache,
}

impl EdgeModelManager {
    pub fn new(config: LocalModelConfig) -> Self {
        Self {
            config,
            status: ModelStatus::NotLoaded,
            cache: PersistentKVCache::new(),
        }
    }

    pub fn status(&self) -> &ModelStatus {
        &self.status
    }

    pub fn config(&self) -> &LocalModelConfig {
        &self.config
    }

    pub fn cache(&self) -> &PersistentKVCache {
        &self.cache
    }

    pub fn cache_mut(&mut self) -> &mut PersistentKVCache {
        &mut self.cache
    }

    /// Simulate model loading (real impl would load GGUF/ONNX).
    pub fn load(&mut self) -> Result<(), String> {
        self.status = ModelStatus::Loading;
        // TODO: actual model loading via llama.cpp/candle/ort bindings
        self.status = ModelStatus::Ready;
        Ok(())
    }

    /// Unload model, free memory.
    pub fn unload(&mut self) {
        self.status = ModelStatus::NotLoaded;
        self.cache.invalidate();
    }

    /// Hot-swap: replace model without kernel restart.
    pub fn swap(&mut self, new_config: LocalModelConfig) -> Result<(), String> {
        self.unload();
        self.config = new_config;
        self.load()
    }

    pub fn estimated_memory(&self) -> u64 {
        self.config.estimated_memory_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ModelBackend, Quantization};

    fn test_config(model_path: &str, quantization: Option<Quantization>) -> LocalModelConfig {
        LocalModelConfig {
            model_path: model_path.to_string(),
            backend: ModelBackend::LlamaCpp,
            quantization,
            max_context_tokens: 4096,
            max_output_tokens: 512,
        }
    }

    #[test]
    fn new_manager_is_not_loaded() {
        let mgr = EdgeModelManager::new(test_config("/models/a.gguf", Some(Quantization::Q4)));
        assert_eq!(mgr.status(), &ModelStatus::NotLoaded);
    }

    #[test]
    fn load_transitions_to_ready() {
        let mut mgr = EdgeModelManager::new(test_config("/models/a.gguf", Some(Quantization::Q4)));
        let result = mgr.load();
        assert!(result.is_ok());
        assert_eq!(mgr.status(), &ModelStatus::Ready);
    }

    #[test]
    fn unload_transitions_to_not_loaded() {
        let mut mgr = EdgeModelManager::new(test_config("/models/a.gguf", Some(Quantization::Q4)));
        mgr.load().unwrap();
        mgr.unload();
        assert_eq!(mgr.status(), &ModelStatus::NotLoaded);
    }

    #[test]
    fn unload_invalidates_cache() {
        let mut mgr = EdgeModelManager::new(test_config("/models/a.gguf", Some(Quantization::Q4)));
        mgr.load().unwrap();
        mgr.cache_mut().warm_up(1024);
        assert!(mgr.cache().is_warm());
        mgr.unload();
        assert!(!mgr.cache().is_warm());
        assert_eq!(mgr.cache().cached_tokens(), 0);
    }

    #[test]
    fn swap_replaces_config_and_reloads() {
        let mut mgr = EdgeModelManager::new(test_config("/models/a.gguf", Some(Quantization::Q4)));
        mgr.load().unwrap();
        mgr.cache_mut().warm_up(512);

        let new_cfg = test_config("/models/b.gguf", Some(Quantization::Q8));
        let result = mgr.swap(new_cfg);
        assert!(result.is_ok());
        assert_eq!(mgr.status(), &ModelStatus::Ready);
        assert_eq!(mgr.config().model_path, "/models/b.gguf");
        // Cache must be invalidated after swap
        assert!(!mgr.cache().is_warm());
    }

    #[test]
    fn swap_updates_memory_estimate() {
        let mut mgr = EdgeModelManager::new(test_config("/models/a.gguf", Some(Quantization::Q2)));
        let mem_q2 = mgr.estimated_memory();

        let new_cfg = test_config("/models/b.gguf", Some(Quantization::F16));
        mgr.swap(new_cfg).unwrap();
        let mem_f16 = mgr.estimated_memory();

        assert!(mem_f16 > mem_q2, "F16 should use more memory than Q2");
    }

    #[test]
    fn load_then_unload_then_load_again() {
        let mut mgr = EdgeModelManager::new(test_config("/models/a.gguf", None));
        mgr.load().unwrap();
        assert_eq!(mgr.status(), &ModelStatus::Ready);
        mgr.unload();
        assert_eq!(mgr.status(), &ModelStatus::NotLoaded);
        mgr.load().unwrap();
        assert_eq!(mgr.status(), &ModelStatus::Ready);
    }

    #[test]
    fn cache_survives_across_requests_without_swap() {
        let mut mgr = EdgeModelManager::new(test_config("/models/a.gguf", Some(Quantization::Q4)));
        mgr.load().unwrap();
        mgr.cache_mut().warm_up(256);
        // Simulate multiple requests — cache stays warm
        assert!(mgr.cache().is_warm());
        assert_eq!(mgr.cache().cached_tokens(), 256);
        // Still warm after accessing cache again
        assert!(mgr.cache().is_warm());
    }

    #[test]
    fn model_status_error_variant_holds_message() {
        let err = ModelStatus::Error("file not found".to_string());
        assert_eq!(err, ModelStatus::Error("file not found".to_string()));
        assert_ne!(err, ModelStatus::Error("other error".to_string()));
    }
}
