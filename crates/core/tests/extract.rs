use otp_core::extract::extract_codes;

#[test]
fn extracts_code_after_keyword() {
    let codes = extract_codes("Your OTP is 123456. Do not share it.");
    assert_eq!(codes.len(), 1);
    assert_eq!(codes[0].code, "123456");
}

#[test]
fn all_seven_keywords_extract() {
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
        let codes = extract_codes(text);
        assert!(
            codes.iter().any(|c| c.code == expected),
            "keyword case failed for: {text}, got {:?}",
            codes.iter().map(|c| &c.code).collect::<Vec<_>>()
        );
    }
}

#[test]
fn all_lengths_4_to_8() {
    for len in 4..=8 {
        let digits: String = "1".repeat(len);
        let text = format!("OTP: {digits}");
        let codes = extract_codes(&text);
        assert_eq!(codes.len(), 1, "failed for length {len}");
        assert_eq!(codes[0].code, digits);
    }
}

#[test]
fn rejects_3_and_9_digit() {
    assert!(extract_codes("OTP: 123").is_empty());
    assert!(extract_codes("OTP: 123456789").is_empty());
}

#[test]
fn rejects_phone_numbers() {
    assert!(extract_codes("Verification code: 555-123-4567").is_empty());
    assert!(extract_codes("Your OTP: +15551234").is_empty());
    assert!(extract_codes("Security code: (555) 123-4567").is_empty());
}

#[test]
fn rejects_dates() {
    assert!(extract_codes("Your OTP: 20241231").is_empty());
    assert!(extract_codes("One-time password: 19991231").is_empty());
}

#[test]
fn rejects_currency_amounts() {
    assert!(extract_codes("OTP: $123456").is_empty());
    assert!(extract_codes("Passcode: €1234").is_empty());
    assert!(extract_codes("Security code: £5678").is_empty());
    assert!(extract_codes("Verification code: ¥9999").is_empty());
}

#[test]
fn rejects_transaction_and_account_ids() {
    assert!(extract_codes("OTP: transaction 12345678").is_empty());
    assert!(extract_codes("Security code: Reference 123456").is_empty());
    assert!(extract_codes("Login code: account 78901234").is_empty());
    assert!(extract_codes("Passcode: order 1234").is_empty());
}

#[test]
fn no_keyword_no_extraction() {
    assert!(extract_codes("Here is 123456 for you").is_empty());
    assert!(extract_codes("Call me at 5551234567").is_empty());
}
