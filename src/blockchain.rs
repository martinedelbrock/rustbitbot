use anyhow::{anyhow, Result};
use regex::Regex;
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;
use tracing::{debug, error, warn};

#[derive(Debug, Clone)]
pub struct BlockchainClient {
    http: Client,
}

#[derive(Debug, Clone)]
pub struct PaymentInfo {
    pub tx_hash: String,
    pub confirmations: u32,
}

impl BlockchainClient {
    pub fn new() -> Self {
        let http = Client::builder()
            .user_agent("p2p-btc-bot/0.1")
            .timeout(Duration::from_secs(30))
            .build()
            .expect("reqwest client build");
        Self { http }
    }

    pub async fn check_payment(&self, address: &str, expected_btc: f64) -> Result<Option<PaymentInfo>> {
        let expected_sats = btc_to_sats(expected_btc);
        // Try blockchain.com first
        match self.check_blockchain_info(address, expected_sats).await {
            Ok(opt) => return Ok(opt),
            Err(e) => {
                warn!(error=?e, "blockchain.info failed, falling back to blockchair");
            }
        }
        // Fallback: blockchair
        self.check_blockchair(address, expected_sats).await
    }

    async fn check_blockchain_info(&self, address: &str, expected_sats: i64) -> Result<Option<PaymentInfo>> {
        let url = format!("https://blockchain.info/rawaddr/{}?limit=50", address);
        let body = self.get_with_retry(&url).await?;
        let json: Value = serde_json::from_str(&body)?;
        let txs = json
            .get("txs")
            .and_then(|v| v.as_array())
            .ok_or_else(|| anyhow!("unexpected blockchain.info response: no txs"))?;
        for tx in txs {
            let hash = tx
                .get("hash")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let outs: Vec<serde_json::Value> = tx
                .get("out")
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            for out in &outs {
                let addr_match = out.get("addr").and_then(|v| v.as_str()).unwrap_or("");
                if addr_match == address {
                    if let Some(value) = out.get("value").and_then(|v| v.as_i64()) {
                        if within_tolerance(expected_sats, value) {
                            // confirmations: treat presence of block_height as >= 1
                            let confirmations = if tx.get("block_height").is_some() { 1 } else { 0 };
                            return Ok(Some(PaymentInfo { tx_hash: hash, confirmations }));
                        }
                    }
                }
            }
        }
        Ok(None)
    }

    async fn check_blockchair(&self, address: &str, expected_sats: i64) -> Result<Option<PaymentInfo>> {
        // Query outputs for recipient address
        let url = format!(
            "https://api.blockchair.com/bitcoin/outputs?q=recipient({}),value({}-{})&limit=100",
            address,
            (expected_sats as f64 * 0.95) as i64,
            (expected_sats as f64 * 1.05) as i64
        );
        let body = self.get_with_retry(&url).await?;
        let json: Value = serde_json::from_str(&body)?;
        let data: Vec<serde_json::Value> = json
            .get("data")
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default();
        for out in &data {
            let tx_hash = out.get("transaction_hash").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if tx_hash.is_empty() { continue; }
            // block_id >= 0 means confirmed; if missing, assume 0 conf
            let confirmations = if out.get("block_id").and_then(|v| v.as_i64()).unwrap_or(0) > 0 { 1 } else { 0 };
            return Ok(Some(PaymentInfo { tx_hash, confirmations }));
        }
        Ok(None)
    }

    async fn get_with_retry(&self, url: &str) -> Result<String> {
        let mut delay = Duration::from_secs(1);
        let max = Duration::from_secs(60);
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            debug!(%url, attempt, "HTTP GET attempt");
            match self.http.get(url).send().await {
                Ok(resp) => {
                    if resp.status().is_success() {
                        let text = resp.text().await?;
                        return Ok(text);
                    } else {
                        let status = resp.status();
                        error!(%url, %status, "HTTP error status");
                    }
                }
                Err(err) => {
                    warn!(%url, error=?err, "HTTP request error");
                }
            }
            if delay >= max {
                return Err(anyhow!("failed to GET {} after retries", url));
            }
            tokio::time::sleep(delay).await;
            delay = std::cmp::min(max, delay * 2);
        }
    }
}

pub fn validate_btc_address(address: &str) -> bool {
    is_base58_p2pkh(address) || is_base58_p2sh(address) || is_bech32(address)
}

fn is_base58_p2pkh(address: &str) -> bool {
    // Starts with 1, 26-35 chars
    let re = Regex::new(r"^[13][a-km-zA-HJ-NP-Z1-9]{25,34}$").unwrap();
    re.is_match(address) && address.starts_with('1')
}

fn is_base58_p2sh(address: &str) -> bool {
    let re = Regex::new(r"^[13][a-km-zA-HJ-NP-Z1-9]{25,34}$").unwrap();
    re.is_match(address) && address.starts_with('3')
}

fn is_bech32(address: &str) -> bool {
    // bc1q... or bc1p...  (ignore testnet here)
    // Very light validation (length and charset)
    let re = Regex::new(r"^(bc1)[0-9a-z]{25,62}$").unwrap();
    re.is_match(address)
}

pub fn within_tolerance(expected_sats: i64, actual_sats: i64) -> bool {
    let lower = (expected_sats as f64 * 0.95).floor() as i64;
    let upper = (expected_sats as f64 * 1.05).ceil() as i64;
    actual_sats >= lower && actual_sats <= upper
}

pub fn btc_to_sats(btc: f64) -> i64 {
    (btc * 100_000_000f64).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_addresses() {
        assert!(validate_btc_address("1BoatSLRHtKNngkdXEeobR76b53LETtpyT"));
        assert!(validate_btc_address("3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy"));
        assert!(validate_btc_address("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080"));
        assert!(!validate_btc_address("not-an-address"));
    }

    #[test]
    fn test_tolerance() {
        let expected = btc_to_sats(0.0004);
        assert!(within_tolerance(expected, expected));
        assert!(within_tolerance(expected, (expected as f64 * 1.049).floor() as i64));
        assert!(within_tolerance(expected, (expected as f64 * 0.951).ceil() as i64));
        assert!(!within_tolerance(expected, (expected as f64 * 1.06).floor() as i64));
        assert!(!within_tolerance(expected, (expected as f64 * 0.94).ceil() as i64));
    }
}
