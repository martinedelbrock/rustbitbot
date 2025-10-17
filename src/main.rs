mod bot;
mod blockchain;
mod config;
mod db;
mod models;
mod scheduler;
mod state;

use anyhow::Result;
use config::Config;
use db::Database;
use teloxide::prelude::*;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> Result<()> {
    // Logging setup
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info,sqlx=warn,reqwest=warn".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Config::from_env()?;

    let db = Database::connect(&config.database_url).await?;
    db.init().await?;

    let bot = Bot::new(config.bot_token.clone());

    // Shared state for FSM
    let fsm = state::StateStore::default();

    // Blockchain client
    let bc = blockchain::BlockchainClient::new();

    // Start scheduler
    let scheduler_handle = scheduler::spawn_scheduler(db.clone(), bc.clone(), bot.clone());

    // Start bot
    bot::run_bot(bot, db.clone(), fsm, bc, config.admin_ids.clone()).await?;

    // Keep scheduler running; if bot stops, shutdown scheduler
    scheduler_handle.abort();

    Ok(())
}
