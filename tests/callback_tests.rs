use p2p_btc_bot::bot::parse_callback;
use p2p_btc_bot::bot::Callback;

#[test]
fn test_parse_admin_accept() {
    assert_eq!(parse_callback("admin_accept:123"), Callback::AdminAccept { request_id: 123 });
}

#[test]
fn test_parse_user_paid() {
    assert_eq!(parse_callback("user_paid:999"), Callback::UserPaid { request_id: 999 });
}
