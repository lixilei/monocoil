/// Persistent KV cache across requests — avoids re-prefill of system prompt.
pub struct PersistentKVCache {
    /// Cached prefix tokens (e.g., system prompt)
    cached_prefix_tokens: usize,
    /// Whether the cache is warm (has been filled at least once)
    warm: bool,
}

impl PersistentKVCache {
    pub fn new() -> Self {
        Self {
            cached_prefix_tokens: 0,
            warm: false,
        }
    }

    pub fn is_warm(&self) -> bool {
        self.warm
    }

    pub fn cached_tokens(&self) -> usize {
        self.cached_prefix_tokens
    }

    /// Mark cache as warm with N prefix tokens cached.
    pub fn warm_up(&mut self, prefix_tokens: usize) {
        self.cached_prefix_tokens = prefix_tokens;
        self.warm = true;
    }

    /// Invalidate cache (model swap, config change).
    pub fn invalidate(&mut self) {
        self.cached_prefix_tokens = 0;
        self.warm = false;
    }

    /// Estimated latency savings from cache hit (ms).
    pub fn estimated_savings_ms(&self, total_tokens: usize) -> f64 {
        if !self.warm || total_tokens == 0 {
            return 0.0;
        }
        // Estimate: cached tokens skip prefill at ~0.1ms per token
        (self.cached_prefix_tokens as f64 / total_tokens as f64) * 100.0
    }
}

impl Default for PersistentKVCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_cache_is_cold() {
        let cache = PersistentKVCache::new();
        assert!(!cache.is_warm());
        assert_eq!(cache.cached_tokens(), 0);
    }

    #[test]
    fn warm_up_sets_warm_state() {
        let mut cache = PersistentKVCache::new();
        cache.warm_up(512);
        assert!(cache.is_warm());
        assert_eq!(cache.cached_tokens(), 512);
    }

    #[test]
    fn invalidate_resets_to_cold() {
        let mut cache = PersistentKVCache::new();
        cache.warm_up(256);
        cache.invalidate();
        assert!(!cache.is_warm());
        assert_eq!(cache.cached_tokens(), 0);
    }

    #[test]
    fn invalidate_on_cold_cache_is_safe() {
        let mut cache = PersistentKVCache::new();
        cache.invalidate(); // should not panic
        assert!(!cache.is_warm());
        assert_eq!(cache.cached_tokens(), 0);
    }

    #[test]
    fn savings_cold_cache_returns_zero() {
        let cache = PersistentKVCache::new();
        assert_eq!(cache.estimated_savings_ms(1000), 0.0);
    }

    #[test]
    fn savings_zero_total_tokens_returns_zero() {
        let mut cache = PersistentKVCache::new();
        cache.warm_up(512);
        assert_eq!(cache.estimated_savings_ms(0), 0.0);
    }

    #[test]
    fn savings_full_cache_returns_100ms() {
        let mut cache = PersistentKVCache::new();
        cache.warm_up(1000);
        // cached == total → 100% of 100ms = 100.0
        let savings = cache.estimated_savings_ms(1000);
        assert!((savings - 100.0).abs() < 1e-9);
    }

    #[test]
    fn savings_half_cache_returns_50ms() {
        let mut cache = PersistentKVCache::new();
        cache.warm_up(500);
        let savings = cache.estimated_savings_ms(1000);
        assert!((savings - 50.0).abs() < 1e-9);
    }

    #[test]
    fn warm_up_overwrites_previous_value() {
        let mut cache = PersistentKVCache::new();
        cache.warm_up(100);
        cache.warm_up(800);
        assert_eq!(cache.cached_tokens(), 800);
        assert!(cache.is_warm());
    }

    #[test]
    fn default_same_as_new() {
        let cache = PersistentKVCache::default();
        assert!(!cache.is_warm());
        assert_eq!(cache.cached_tokens(), 0);
    }
}
