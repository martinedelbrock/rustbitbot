use p2p_btc_bot::state::{StateStore, UserState, AppState};

#[test]
fn test_fsm_set_get() {
    let fsm = StateStore::default();
    fsm.set_state(42, AppState::User(UserState::Idle));
    let st = fsm.get_state(42);
    assert!(matches!(st, Some(AppState::User(UserState::Idle))));
}
