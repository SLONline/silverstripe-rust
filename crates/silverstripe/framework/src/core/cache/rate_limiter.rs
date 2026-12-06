//! SilverStripe\Core\Cache\RateLimiter – counts the hits of an identifier in a cache, with a timer
//! (`<identifier>-timer`) that ends the lockout after `decay` minutes

use super::CacheInterface;
use crate::php_serialize::PhpValue;

/// DBDatetime::now()->getTimestamp()
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// `SilverStripe\Core\Cache\RateLimiter`: limits the attempts of an identifier within a decay period.
pub struct RateLimiter {
    cache: Option<crate::control::rate_limit::SharedCache>,
    identifier: String,
    max_attempts: i64,
    decay: i64,
}

impl RateLimiter {
    /// __construct($identifier, $maxAttempts, $decay)
    pub fn new(identifier: &str, max_attempts: i64, decay: i64) -> Self {
        RateLimiter { cache: None, identifier: identifier.to_string(), max_attempts, decay }
    }

    /// getCache(): the `CacheInterface.RateLimiter` service by default
    pub fn get_cache(&mut self) -> crate::control::rate_limit::SharedCache {
        if self.cache.is_none() {
            self.cache = Some(crate::control::rate_limit::RateLimiter::service());
        }
        self.cache.clone().unwrap()
    }

    /// `setCache($cache)`
    pub fn set_cache(&mut self, cache: crate::control::rate_limit::SharedCache) -> &mut Self {
        self.cache = Some(cache);
        self
    }

    /// `getIdentifier()`
    pub fn get_identifier(&self) -> &str {
        &self.identifier
    }

    /// `setIdentifier($identifier)`
    pub fn set_identifier(&mut self, identifier: &str) -> &mut Self {
        self.identifier = identifier.to_string();
        self
    }

    /// `getMaxAttempts()`
    pub fn get_max_attempts(&self) -> i64 {
        self.max_attempts
    }

    /// `setMaxAttempts($maxAttempts)`
    pub fn set_max_attempts(&mut self, max_attempts: i64) -> &mut Self {
        self.max_attempts = max_attempts;
        self
    }

    /// `getDecay()`: the lockout period in minutes.
    pub fn get_decay(&self) -> i64 {
        self.decay
    }

    /// `setDecay($decay)`: the lockout period in minutes.
    pub fn set_decay(&mut self, decay: i64) -> &mut Self {
        self.decay = decay;
        self
    }

    /// getNumAttempts()
    pub fn get_num_attempts(&mut self) -> i64 {
        let id = self.identifier.clone();
        self.get_cache().get(&id, PhpValue::Int(0)).to_int()
    }

    /// getNumAttemptsRemaining()
    pub fn get_num_attempts_remaining(&mut self) -> i64 {
        (self.get_max_attempts() - self.get_num_attempts()).max(0)
    }

    /// getTimeToReset()
    pub fn get_time_to_reset(&mut self) -> i64 {
        let timer = format!("{}-timer", self.identifier);
        match Some(self.get_cache().get(&timer, PhpValue::Int(0)).to_int()).filter(|e| *e != 0) {
            Some(expiry) => expiry - now(),
            None => 0,
        }
    }

    /// clearAttempts()
    pub fn clear_attempts(&mut self) -> &mut Self {
        let id = self.identifier.clone();
        self.get_cache().delete(&id);
        self
    }

    /// hit()
    pub fn hit(&mut self) -> &mut Self {
        let id = self.identifier.clone();
        let timer = format!("{id}-timer");
        let cache = self.get_cache();
        let ttl = if !cache.has(&id) {
            let ttl = self.get_decay() * 60;
            let expiry = now() + ttl;
            cache.set(&timer, PhpValue::Int(expiry), Some(ttl));
            ttl
        } else {
            let expiry = cache.get(&timer, PhpValue::Int(0)).to_int();
            expiry - now()
        };
        let attempts = self.get_num_attempts() + 1;
        cache.set(&id, PhpValue::Int(attempts), Some(ttl));
        self
    }

    /// canAccess()
    pub fn can_access(&mut self) -> bool {
        if self.get_num_attempts() >= self.get_max_attempts() {
            // if the timer cache item still exists then they are locked out
            let timer = format!("{}-timer", self.identifier);
            if self.get_cache().has(&timer) {
                return false;
            }
            // the timer key has expired so we can clear their attempts and start again
            self.clear_attempts();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locks_out_after_max_attempts() {
        let cache: crate::control::rate_limit::SharedCache = std::sync::Arc::new(crate::control::rate_limit::RateLimiter::default());
        let mut l = RateLimiter::new("k", 2, 1);
        l.set_cache(cache);
        assert!(l.can_access());
        l.hit();
        assert_eq!(l.get_num_attempts_remaining(), 1);
        l.hit();
        assert!(!l.can_access());
        assert_eq!(l.get_num_attempts_remaining(), 0);
        let ttl = l.get_time_to_reset();
        assert!((59..=60).contains(&ttl), "{ttl}");
    }
}
