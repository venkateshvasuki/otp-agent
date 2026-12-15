use otp_core::config::Config;
use otp_core::extract::extract_codes;

fn cfg() -> Config {
    Config::default()
}

#[test]
fn extracts_code_after_keyword() {
    let c = cfg();
    let codes = extract_codes("Your OTP is 123456. Do not share it.", &c);
    assert_eq!(codes.len(), 1);
    assert_eq!(codes[0].code, "123456");
}

#[test]
fn all_seven_keywords_extract() {
    let c = cfg();
    let cases = [
        ("OTP: 123456", "123456"),
        ("Verification code: 654321", "654321"),
        ("Security code: 8888", "8888"),
        ("Login code: 99999", "99999"),
        ("Authentication code: 777777", "777777"),
        ("One-time password: 4444", "4444"),
        ("Passcode: 3333", "3333"),
    ];
    for (text, expected) in cases {
        let codes = extract_codes(text, &c);
        assert!(
            codes.iter().any(|c| c.code == expected),
            "keyword case failed for: {text}, got {:?}",
            codes.iter().map(|c| &c.code).collect::<Vec<_>>()
        );
    }
}

#[test]
fn all_lengths_4_to_8() {
    let c = cfg();
    for len in 4..=8 {
        let digits: String = "1".repeat(len);
        let text = format!("OTP: {digits}");
        let codes = extract_codes(&text, &c);
        assert_eq!(codes.len(), 1, "failed for length {len}");
        assert_eq!(codes[0].code, digits);
    }
}

#[test]
fn rejects_3_and_9_digit() {
    let c = cfg();
    assert!(extract_codes("OTP: 123", &c).is_empty());
    assert!(extract_codes("OTP: 123456789", &c).is_empty());
}

#[test]
fn rejects_phone_numbers() {
    let c = cfg();
    assert!(extract_codes("Verification code: 555-123-4567", &c).is_empty());
    assert!(extract_codes("Your OTP: +15551234", &c).is_empty());
    assert!(extract_codes("Security code: (555) 123-4567", &c).is_empty());
}

#[test]
fn rejects_dates() {
    let c = cfg();
    assert!(extract_codes("Your OTP: 20241231", &c).is_empty());
    assert!(extract_codes("One-time password: 19991231", &c).is_empty());
}

#[test]
fn rejects_currency_amounts() {
    let c = cfg();
    assert!(extract_codes("OTP: $123456", &c).is_empty());
    assert!(extract_codes("Passcode: €1234", &c).is_empty());
    assert!(extract_codes("Security code: £5678", &c).is_empty());
    assert!(extract_codes("Verification code: ¥9999", &c).is_empty());
}

#[test]
fn rejects_transaction_and_account_ids() {
    let c = cfg();
    assert!(extract_codes("OTP: transaction 12345678", &c).is_empty());
    assert!(extract_codes("Security code: Reference 123456", &c).is_empty());
    assert!(extract_codes("Login code: account 78901234", &c).is_empty());
    assert!(extract_codes("Passcode: order 1234", &c).is_empty());
}

#[test]
fn no_keyword_no_extraction() {
    let c = cfg();
    assert!(extract_codes("Here is 123456 for you", &c).is_empty());
    assert!(extract_codes("Call me at 5551234567", &c).is_empty());
}

#[test]
fn trailing_slash_after_code_no_panic() {
    let c = cfg();
    let codes = extract_codes("OTP: 1234/", &c);
    assert_eq!(codes.len(), 1);
    assert_eq!(codes[0].code, "1234");
}

#[test]
fn trailing_dash_after_code_no_panic() {
    let c = cfg();
    let codes = extract_codes("OTP: 1234-", &c);
    assert_eq!(codes.len(), 1);
    assert_eq!(codes[0].code, "1234");
}

#[test]
fn trailing_slash_after_code_with_multibyte_prefix_no_panic() {
    let c = cfg();
    let codes = extract_codes("OTP: 😀 1234/", &c);
    assert_eq!(codes.len(), 1);
    assert_eq!(codes[0].code, "1234");
}
