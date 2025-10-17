use crate::blockchain::BlockchainClient;
use crate::db::Database;
use crate::models::RequestStatus;
use teloxide::prelude::*;
use tokio::task::JoinHandle;
use tracing::{error, warn};

pub fn spawn_scheduler(db: Database, bc: BlockchainClient, bot: Bot) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300)); // 5 minutes
        loop {
            interval.tick().await;

            // 1) Timeout old requests
            match db.timeout_old_requests(1).await {
                Ok(timed_out) => {
                    for req in timed_out {
                        let _ = bot
                            .send_message(ChatId(req.user_id), "Время на оплату истекло. Пожалуйста, создайте новый запрос.")
                            .await;
                    }
                }
                Err(e) => warn!(error=?e, "timeout_old_requests failed"),
            }

            // 2) Poll for payments
            let active = match db.list_active_for_polling().await {
                Ok(v) => v,
                Err(e) => {
                    warn!(error=?e, "list_active_for_polling failed");
                    continue;
                }
            };
            for req in active {
                match bc.check_payment(&req.btc_address, req.amount_btc).await {
                    Ok(Some(info)) => {
                        if info.confirmations >= 1 {
                            if let Err(e) = db.update_request_status(req.id, RequestStatus::Completed).await {
                                error!(error=?e, request_id=req.id, "update to completed failed");
                                continue;
                            }
                            let _ = bot
                                .send_message(ChatId(req.user_id), format!("🎉 Bitcoin получен! Hash: {}. Спасибо за использование сервиса!", info.tx_hash))
                                .await;
                        } else {
                            if req.status != RequestStatus::Paid {
                                if let Err(e) = db.update_request_status(req.id, RequestStatus::Paid).await {
                                    error!(error=?e, request_id=req.id, "update to paid failed");
                                    continue;
                                }
                                let _ = bot
                                    .send_message(ChatId(req.user_id), "Платёж обнаружен, ожидаем 1 подтверждение сети Bitcoin.")
                                    .await;
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(e) => warn!(error=?e, request_id=req.id, "blockchain check failed"),
                }
            }
        }
    })
}
