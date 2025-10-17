use std::env;

use anyhow::{anyhow, Result};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub bot_token: String,
    pub admin_ids: Vec<i64>,
    pub database_url: String,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let _ = dotenvy::dotenv();

        let bot_token = env::var("TELOXIDE_TOKEN")
            .map_err(|_| anyhow!("TELOXIDE_TOKEN is not set in environment"))?;

        let admin_ids_raw = env::var("ADMIN_IDS")
            .map_err(|_| anyhow!("ADMIN_IDS is not set in environment"))?;
        let admin_ids = admin_ids_raw
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim().parse::<i64>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| anyhow!("failed to parse ADMIN_IDS: {e}"))?;

        let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite:./data.db".to_string());

        Ok(Self {
            bot_token,
            admin_ids,
            database_url,
        })
    }
}
