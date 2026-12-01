use agen_tagihan_pribadi::logic::*;

fn tagihan(id: &str, pelanggan: &str, jumlah: u64, jatuh_tempo: &str, status: Status) -> Tagihan {
    Tagihan {
        id: id.to_string(),
        pelanggan: pelanggan.to_string(),
        jumlah_rupiah: jumlah,
        jatuh_tempo: jatuh_tempo.to_string(),
        status,
        catatan: String::new(),
        dibuat_pada: "2026-12-01".to_string(),
    }
}

#[test]
fn parse_date_accepts_real_dates_and_rejects_impossible_ones() {
    assert_eq!(parse_date("2026-12-01"), Some((2026, 12, 1)));
    assert_eq!(parse_date("2024-02-29"), Some((2024, 2, 29))); // leap year
    assert_eq!(parse_date("2025-02-29"), None); // not a leap year
    assert_eq!(parse_date("2026-13-01"), None);
    assert_eq!(parse_date("2026-04-31"), None);
    assert_eq!(parse_date("01-12-2026"), None);
    assert_eq!(parse_date("2026/12/01"), None);
}

#[test]
fn days_from_civil_matches_known_epochs() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(days_from_civil(2026, 12, 1), days_of("2026-12-01").unwrap());
    assert!(days_from_civil(2026, 12, 10) > days_from_civil(2026, 12, 1));
}

#[test]
fn validate_record_rejects_bad_fields() {
    let mut t = tagihan("INV-1", "Warung Bu Siti", 250_000, "2026-12-10", Status::BelumLunas);
    assert!(validate_record(&t).is_ok());
    t.jumlah_rupiah = 0;
    assert_eq!(validate_record(&t), Err(TagihanError::InvalidField("jumlah_rupiah")));
    t.jumlah_rupiah = 250_000;
    t.jatuh_tempo = "2026-02-30".to_string();
    assert_eq!(validate_record(&t), Err(TagihanError::InvalidField("jatuh_tempo")));
    t.jatuh_tempo = "2026-12-10".to_string();
    t.id = "INV 1".to_string(); // space is not allowed in an id
    assert_eq!(validate_record(&t), Err(TagihanError::InvalidField("id")));
}

#[test]
fn overdue_and_rules_answer_only_booleans() {
    let today = days_of("2026-12-01").unwrap();
    let invoices = vec![
        tagihan("INV-1", "Warung Bu Siti", 250_000, "2026-11-28", Status::BelumLunas),
        tagihan("INV-2", "Toko Pak Budi", 100_000, "2026-12-10", Status::BelumLunas),
        tagihan("INV-3", "Warung Bu Siti", 50_000, "2026-11-20", Status::Lunas),
    ];
    assert!(is_overdue(&invoices[0], today));
    assert!(!is_overdue(&invoices[1], today));
    assert!(!is_overdue(&invoices[2], today)); // paid is never overdue

    let rules = Rules {
        any_overdue: Some(true),
        total_outstanding_at_least: Some(300_000),
        unpaid_count_at_least: Some(3),
        customer_has_unpaid: Some("Warung Bu Siti".to_string()),
    };
    let answers = evaluate(&invoices, &rules, today);
    assert_eq!(answers["any_overdue"], true);
    assert_eq!(answers["total_outstanding_at_least"], true); // 350.000
    assert_eq!(answers["unpaid_count_at_least"], false); // only 2 unpaid
    assert_eq!(answers["customer_has_unpaid"], true);
}

#[test]
fn summary_counts_and_totals() {
    let today = days_of("2026-12-01").unwrap();
    let invoices = vec![
        tagihan("INV-1", "Warung Bu Siti", 250_000, "2026-11-28", Status::BelumLunas),
        tagihan("INV-2", "Toko Pak Budi", 100_000, "2026-12-10", Status::BelumLunas),
        tagihan("INV-3", "Warung Bu Siti", 50_000, "2026-11-20", Status::Lunas),
    ];
    let s = summarize(&invoices, today);
    assert_eq!(s.jumlah_tagihan, 3);
    assert_eq!(s.jumlah_belum_lunas, 2);
    assert_eq!(s.jumlah_lunas, 1);
    assert_eq!(s.total_belum_lunas_rupiah, 350_000);
    assert_eq!(s.total_lunas_rupiah, 50_000);
    assert_eq!(s.jumlah_jatuh_tempo, 1);
}

#[test]
fn self_only_refuses_delegated_calls() {
    let did = [0xabu8; 32];
    assert!(self_only_key(Some(&did), false).is_ok());
    assert_eq!(
        self_only_key(Some(&did), true),
        Err(TagihanError::InvalidField("delegated"))
    );
    assert_eq!(self_only_key(None, false), Err(TagihanError::NoRecord));
    assert_eq!(subject_key(Some(&did)).unwrap(), hex::encode(did));
}

#[test]
fn parse_rules_rejects_unknown_fields() {
    let bad = br#"{"rules": {"any_overdue": true, "nope": 1}}"#;
    assert!(parse_rules(bad).is_err());
    let good = br#"{"rules": {"any_overdue": true}}"#;
    let rules = parse_rules(good).unwrap();
    assert_eq!(rules.any_overdue, Some(true));
    assert_eq!(rules.total_outstanding_at_least, None);
}
