use p2p_btc_bot::blockchain::{btc_to_sats, within_tolerance, validate_btc_address};

#[test]
fn test_addr_and_tol() {
    assert!(validate_btc_address("1BoatSLRHtKNngkdXEeobR76b53LETtpyT"));
    assert!(validate_btc_address("3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy"));
    assert!(validate_btc_address("bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080"));
    let sats = btc_to_sats(0.0004);
    assert!(within_tolerance(sats, sats));
}
