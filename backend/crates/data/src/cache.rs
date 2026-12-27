//! Redis: short-lived data only. Losing it must never lose a durable write.
use redis::{
    aio::{ConnectionManager, ConnectionManagerConfig},
    Client, RedisResult, Script,
};
use std::time::Duration;

#[derive(Clone)]
pub struct Cache(ConnectionManager);

impl Cache {
    /// Connects on first use and reconnects by itself, so Redis can be down at startup.
    /// Must be called inside a Tokio runtime.
    pub fn new(url: &str) -> RedisResult<Self> {
        let limits = ConnectionManagerConfig::new()
            .set_number_of_retries(1)
            .set_connection_timeout(Some(Duration::from_millis(500)))
            .set_response_timeout(Some(Duration::from_millis(500)));
        ConnectionManager::new_lazy_with_config(Client::open(url)?, limits).map(Self)
    }

    pub async fn ping(&self) -> RedisResult<()> {
        redis::cmd("PING").query_async(&mut self.0.clone()).await
    }

    /// Counts one use of `key` and says whether it is within `max` per window.
    /// Allows the request if Redis is unavailable, so do not use it as the only
    /// guard on anything security-critical (OTP limits live in PostgreSQL).
    pub async fn allow(&self, key: &str, max: u32, window: Duration) -> bool {
        // One script, so a counter can never be left without an expiry.
        let count: RedisResult<u32> = Script::new(
            "local n = redis.call('INCR', KEYS[1])
             if n == 1 then redis.call('PEXPIRE', KEYS[1], ARGV[1]) end
             return n",
        )
        .key(format!("twc:rate:{key}"))
        .arg(window.as_millis() as u64)
        .invoke_async(&mut self.0.clone())
        .await;
        match count {
            Ok(n) => n <= max,
            Err(e) => {
                tracing::warn!(error = %e, "rate limit skipped, Redis unavailable");
                true
            }
        }
    }
}
