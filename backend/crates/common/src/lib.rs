//! Settings read from environment variables, shared by the API and the worker.
use tracing_subscriber::EnvFilter;

const RETIRED_DEV_SECRET: &str = "development-only-secret-not-for-production";
const DEV_REDIS_URL: &str = "redis://127.0.0.1:6380";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Env {
    Development,
    Production,
}

/// What every process needs. No Debug: the URLs can contain passwords.
pub struct Config {
    pub env: Env,
    pub database_url: String,
    pub db_max_connections: u32,
    pub redis_url: String,
}

pub struct ApiConfig {
    pub common: Config,
    pub addr: String,
    pub otp_secret: String,
}

pub struct WorkerConfig {
    pub common: Config,
    /// Jobs run at the same time.
    pub concurrency: usize,
}

type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

fn from_process(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

fn positive<T: std::str::FromStr + PartialOrd + From<u8>>(
    get: Lookup,
    key: &str,
    default: T,
) -> Result<T, String> {
    match get(key) {
        None => Ok(default),
        Some(v) => v
            .parse()
            .ok()
            .filter(|n| *n >= T::from(1))
            .ok_or(format!("{key} must be a positive whole number")),
    }
}

impl Config {
    fn read(get: Lookup) -> Result<Self, String> {
        // Unset means production, so a forgotten variable never enables mocks.
        let env = match get("TWC_ENV").as_deref() {
            Some("development") => Env::Development,
            Some("production") | None => Env::Production,
            Some(other) => return Err(format!("unknown TWC_ENV: {other}")),
        };
        let redis_url = match (get("REDIS_URL"), env) {
            (Some(url), _) => url,
            (None, Env::Development) => DEV_REDIS_URL.into(),
            (None, Env::Production) => return Err("REDIS_URL is not set".into()),
        };
        Ok(Self {
            env,
            database_url: get("DATABASE_URL").ok_or("DATABASE_URL is not set")?,
            db_max_connections: positive(get, "TWC_DB_MAX_CONNECTIONS", 10)?,
            redis_url,
        })
    }
}

impl ApiConfig {
    pub fn from_env() -> Result<Self, String> {
        Self::read(&from_process)
    }

    fn read(get: Lookup) -> Result<Self, String> {
        let common = Config::read(get)?;
        let otp_secret = match (get("TWC_OTP_SECRET"), common.env) {
            (Some(s), _) if s.len() >= 32 => s,
            (None, Env::Development) => {
                let mut bytes = [0; 32];
                getrandom::fill(&mut bytes).map_err(|_| "system randomness unavailable")?;
                hex::encode(bytes)
            }
            _ => return Err("TWC_OTP_SECRET must be at least 32 characters".into()),
        };
        if common.env == Env::Production && otp_secret == RETIRED_DEV_SECRET {
            return Err("TWC_OTP_SECRET is the public development value".into());
        }
        Ok(Self {
            addr: get("TWC_ADDR").unwrap_or_else(|| "127.0.0.1:8080".into()),
            common,
            otp_secret,
        })
    }
}

impl WorkerConfig {
    pub fn from_env() -> Result<Self, String> {
        Self::read(&from_process)
    }

    fn read(get: Lookup) -> Result<Self, String> {
        Ok(Self {
            common: Config::read(get)?,
            concurrency: positive(get, "TWC_WORKER_CONCURRENCY", 4)?,
        })
    }
}

/// Readable logs in development, JSON lines in production. `RUST_LOG` overrides the level.
pub fn init_logging(env: Env) {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,tower_http=debug".into());
    let logs = tracing_subscriber::fmt().with_env_filter(filter);
    match env {
        Env::Development => logs.init(),
        Env::Production => logs.json().init(),
    }
}

/// Resolves on Ctrl-C or SIGTERM, which is what process managers send.
pub async fn shutdown_signal() {
    use tokio::signal::unix::{signal, SignalKind};
    let mut term = signal(SignalKind::terminate()).expect("SIGTERM handler");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = term.recv() => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(vars: &[(&str, &str)]) -> Result<ApiConfig, String> {
        ApiConfig::read(&|key| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        })
    }

    #[test]
    fn production_is_the_default_and_needs_real_settings() {
        let db = ("DATABASE_URL", "postgres://x");
        let redis = ("REDIS_URL", "redis://x");
        assert!(api(&[db]).is_err());
        assert!(api(&[db, redis]).is_err());
        assert!(api(&[db, redis, ("TWC_OTP_SECRET", "short")]).is_err());
        assert!(api(&[db, redis, ("TWC_OTP_SECRET", RETIRED_DEV_SECRET)]).is_err());
        let ok = api(&[db, redis, ("TWC_OTP_SECRET", &"s".repeat(32))]).ok();
        assert_eq!(ok.unwrap().common.env, Env::Production);
    }

    #[test]
    fn development_only_needs_a_database() {
        let dev = ("TWC_ENV", "development");
        assert!(api(&[dev]).is_err());
        let db = ("DATABASE_URL", "postgres://x");
        assert_eq!(api(&[dev, db]).ok().unwrap().addr, "127.0.0.1:8080");
        assert!(api(&[dev, db, ("TWC_DB_MAX_CONNECTIONS", "0")]).is_err());
        assert!(api(&[("TWC_ENV", "staging"), db]).is_err());
    }
}
