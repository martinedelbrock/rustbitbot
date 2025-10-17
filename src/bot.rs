use crate::blockchain::validate_btc_address;
use crate::blockchain::BlockchainClient;
use crate::db::Database;
use crate::models::RequestStatus;
use crate::state::{AppState, StateStore, UserState};
use anyhow::Result;
use teloxide::dispatching::UpdateFilterExt;
use teloxide::dptree;
use teloxide::prelude::*;
use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup, Me};

pub async fn run_bot(
    bot: Bot,
    db: Database,
    fsm: StateStore,
    _bc: BlockchainClient,
    admin_ids: Vec<i64>,
) -> Result<()> {
    let handler = dptree::entry()
        .branch(Update::filter_message().endpoint(handle_message))
        .branch(Update::filter_callback_query().endpoint(handle_callback));

    Dispatcher::builder(bot.clone(), handler)
        .dependencies(dptree::deps![db, fsm, admin_ids])
        .build()
        .dispatch()
        .await;

    Ok(())
}

async fn handle_message(
    bot: Bot,
    _me: Me,
    msg: Message,
    db: Database,
    fsm: StateStore,
    admin_ids: Vec<i64>,
) -> Result<()> {
    if let Some(text) = msg.text() {
        if text.starts_with("/start") {
            bot.send_message(msg.chat.id, format!(
                "Здравствуйте! Я бот для P2P-обмена Bitcoin.\n\nВведите сумму и BTC-адрес одной строкой, например:\n\n0.0004 bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080\n\nПосле одобрения админом у вас будет 1 час на оплату."
            ))
            .await?;
            return Ok(());
        }

        if let Some((amount, address)) = parse_amount_and_address(text) {
            if !validate_btc_address(&address) {
                bot.send_message(msg.chat.id, "Неверный BTC-адрес. Попробуйте снова.").await?;
                return Ok(());
            }
            let user_id = msg.chat.id.0;
            let request_id = db.create_request(user_id, amount, &address).await?;
            fsm.set_state(user_id, AppState::User(UserState::UserAwaitingApproval { request_id }));
            bot.send_message(msg.chat.id, format!("Ваш запрос на {:.8} BTC принят. Ожидайте решения админа.", amount))
                .reply_markup(user_cancel_kb(request_id))
                .await?;

            let text = format!(
                "Новая заявка #{} от пользователя {}:\nСумма: {:.8} BTC\nАдрес: {}",
                request_id, user_id, amount, address
            );
            for admin in &admin_ids {
                bot.send_message(ChatId(*admin), &text)
                    .reply_markup(admin_review_kb(request_id))
                    .await?;
            }
            return Ok(());
        }

        // Fallback message
        let _ = bot
            .send_message(msg.chat.id, format!(
                "Не понял формат. Отправьте одним сообщением: СУММА BTC_АДРЕС\nНапример:\n0.0004 bc1q..."
            ))
            .await;
    }
    Ok(())
}

async fn handle_callback(
    bot: Bot,
    q: CallbackQuery,
    db: Database,
    fsm: StateStore,
    _admin_ids: Vec<i64>,
) -> Result<()> {
    if let Some(data) = q.data.clone() {
        match parse_callback(&data) {
            Callback::UserPaid { request_id } => {
                db.update_request_status(request_id, RequestStatus::Paid).await?;
                let from_id = q.from.id.0 as i64;
                fsm.set_state(from_id, AppState::User(UserState::UserUploadingReceipt { request_id }));
                if let Some(msg) = q.message {
                    bot.edit_message_reply_markup(msg.chat.id, msg.id).await.ok();
                }
                bot.answer_callback_query(&q.id).await.ok();
                let user_id = q.from.id.0 as i64;
                bot
                    .send_message(ChatId(user_id), "Статус обновлён на Paid. Загрузите чек (фото/документ).")
                    .await?;
            }
            Callback::UserCancel { request_id } => {
                db.update_request_status(request_id, RequestStatus::Rejected).await?;
                let from_id = q.from.id.0 as i64;
                fsm.clear_state(from_id);
                if let Some(msg) = q.message {
                    bot.edit_message_reply_markup(msg.chat.id, msg.id).await.ok();
                }
                bot.answer_callback_query(&q.id).await.ok();
            }
            Callback::AdminAccept { request_id } => {
                db.update_request_status(request_id, RequestStatus::Approved).await?;
                // Fetch request to get user_id
                if let Some(req) = db.get_request(request_id).await? {
                    fsm.set_state(req.user_id, AppState::User(UserState::UserAwaitingPayment {
                        request_id,
                        expires_at: chrono::Utc::now() + chrono::Duration::hours(1),
                    }));
                    bot.send_message(ChatId(req.user_id), format!(
                        "Ваш запрос одобрен! Инструкции по оплате: Оплатите {:.8} BTC на адрес {} в течение 1 часа, затем нажмите I Paid.",
                        req.amount_btc, req.btc_address
                    ))
                    .reply_markup(user_payment_kb(request_id))
                    .await?;
                }
                if let Some(msg) = q.message { bot.edit_message_reply_markup(msg.chat.id, msg.id).await.ok(); }
                bot.answer_callback_query(&q.id).await.ok();
            }
            Callback::AdminReject { request_id } => {
                db.update_request_status(request_id, RequestStatus::Rejected).await?;
                if let Some(req) = db.get_request(request_id).await? {
                    bot.send_message(ChatId(req.user_id), "Извините, ваш запрос отклонён. Причина: manual review.")
                        .await?;
                }
                if let Some(msg) = q.message { bot.edit_message_reply_markup(msg.chat.id, msg.id).await.ok(); }
                bot.answer_callback_query(&q.id).await.ok();
            }
            Callback::AdminSent { request_id: _ } => {
                if let Some(msg) = q.message { bot.edit_message_reply_markup(msg.chat.id, msg.id).await.ok(); }
                bot.answer_callback_query(&q.id).await.ok();
            }
            Callback::AdminSendIn { request_id: _, minutes: _ } => {
                if let Some(msg) = q.message { bot.edit_message_reply_markup(msg.chat.id, msg.id).await.ok(); }
                bot.answer_callback_query(&q.id).await.ok();
            }
            Callback::Unknown => {
                bot.answer_callback_query(&q.id).text("Unknown action").await.ok();
            }
        }
    }

    Ok(())
}

fn user_cancel_kb(request_id: i64) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![vec![InlineKeyboardButton::callback(
        "Cancel",
        format!("user_cancel:{}", request_id),
    )]])
}

fn user_payment_kb(request_id: i64) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![vec![
        InlineKeyboardButton::callback("I Paid", format!("user_paid:{}", request_id)),
        InlineKeyboardButton::callback("Cancel", format!("user_cancel:{}", request_id)),
    ]])
}

fn admin_review_kb(request_id: i64) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![
            InlineKeyboardButton::callback("Accept", format!("admin_accept:{}", request_id)),
            InlineKeyboardButton::callback("Reject", format!("admin_reject:{}", request_id)),
        ],
        vec![
            InlineKeyboardButton::callback("Sent", format!("admin_sent:{}", request_id)),
            InlineKeyboardButton::callback("Send in 15 minutes", format!("admin_send_in:{}:15", request_id)),
            InlineKeyboardButton::callback("Cancel", format!("admin_reject:{}", request_id)),
        ],
    ])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Callback {
    UserPaid { request_id: i64 },
    UserCancel { request_id: i64 },
    AdminAccept { request_id: i64 },
    AdminReject { request_id: i64 },
    AdminSent { request_id: i64 },
    AdminSendIn { request_id: i64, minutes: i64 },
    Unknown,
}

pub fn parse_callback(data: &str) -> Callback {
    let parts: Vec<&str> = data.split(':').collect();
    match parts.as_slice() {
        ["user_paid", req] => req.parse().ok().map(|request_id| Callback::UserPaid { request_id }).unwrap_or(Callback::Unknown),
        ["user_cancel", req] => req.parse().ok().map(|request_id| Callback::UserCancel { request_id }).unwrap_or(Callback::Unknown),
        ["admin_accept", req] => req.parse().ok().map(|request_id| Callback::AdminAccept { request_id }).unwrap_or(Callback::Unknown),
        ["admin_reject", req] => req.parse().ok().map(|request_id| Callback::AdminReject { request_id }).unwrap_or(Callback::Unknown),
        ["admin_sent", req] => req.parse().ok().map(|request_id| Callback::AdminSent { request_id }).unwrap_or(Callback::Unknown),
        ["admin_send_in", req, mins] => match (req.parse::<i64>(), mins.parse::<i64>()) {
            (Ok(request_id), Ok(minutes)) => Callback::AdminSendIn { request_id, minutes },
            _ => Callback::Unknown,
        },
        _ => Callback::Unknown,
    }
}

fn parse_amount_and_address(text: &str) -> Option<(f64, String)> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() >= 2 {
        if let Ok(amount) = parts[0].replace(',', ".").parse::<f64>() {
            let address = parts[1].to_string();
            return Some((amount, address));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::parse_callback;
    use super::Callback;

    #[test]
    fn test_parse_callback() {
        assert_eq!(parse_callback("user_paid:12"), Callback::UserPaid { request_id: 12 });
        assert_eq!(parse_callback("admin_send_in:7:15"), Callback::AdminSendIn { request_id: 7, minutes: 15 });
        assert_eq!(parse_callback("bad"), Callback::Unknown);
    }
}
