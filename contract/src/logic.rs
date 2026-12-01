//! Pure logic for the private invoice vault: record validation, date math,
//! yes/no rules and aggregate summaries. No host calls here, so this file is
//! unit-testable natively with `cargo test`.
//!
//! Privacy rule: the contract only ever returns booleans (`check`) or
//! owner-only aggregates (`summary`). It never returns a single invoice, a
//! customer name, or an individual amount.

use std::collections::BTreeMap;
use std::fmt;
use serde::{Deserialize, Serialize};

/// Maximum amount for one invoice: Rp 10.000.000.000.000 (10 triliun).
/// A sanity cap, not a business rule — it catches typos, not real sales.
pub const MAX_JUMLAH_RUPIAH: u64 = 10_000_000_000_000;
/// Maximum length of a customer name or invoice id.
pub const MAX_NAMA: usize = 100;
pub const MAX_ID: usize = 64;

/// One invoice (tagihan) owed to the seller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tagihan {
    /// Seller-chosen id, e.g. "INV-2026-0001". Unique per seller.
    pub id: String,
    /// Customer name, e.g. "Warung Bu Siti".
    pub pelanggan: String,
    /// Amount in rupiah (whole rupiah, no decimals).
    pub jumlah_rupiah: u64,
    /// Due date, YYYY-MM-DD.
    pub jatuh_tempo: String,
    /// "belum_lunas" or "lunas".
    pub status: Status,
    /// Optional note. Defaults to "".
    #[serde(default)]
    pub catatan: String,
    /// Date the invoice was created, YYYY-MM-DD.
    pub dibuat_pada: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    BelumLunas,
    Lunas,
}

impl Status {
    pub fn is_unpaid(&self) -> bool {
        matches!(self, Status::BelumLunas)
    }
}

/// Errors name the field, never the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagihanError {
    InvalidField(&'static str),
    NoRecord,
    CorruptRecord,
    DuplicateId,
    UnknownRule(String),
}

impl fmt::Display for TagihanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TagihanError::InvalidField(field) => write!(f, "invalid field: {}", field),
            TagihanError::NoRecord => write!(f, "no record"),
            TagihanError::CorruptRecord => write!(f, "corrupt record"),
            TagihanError::DuplicateId => write!(f, "duplicate id"),
            TagihanError::UnknownRule(rule) => write!(f, "unknown rule: {}", rule),
        }
    }
}

impl From<TagihanError> for String {
    fn from(e: TagihanError) -> String {
        e.to_string()
    }
}

/// Parse and validate a record from the `store` input bytes.
pub fn parse_record(bytes: &[u8]) -> Result<Tagihan, TagihanError> {
    let record: Tagihan =
        serde_json::from_slice(bytes).map_err(|_| TagihanError::InvalidField("record"))?;
    validate_record(&record)?;
    Ok(record)
}

pub fn validate_record(r: &Tagihan) -> Result<(), TagihanError> {
    if r.id.is_empty()
        || r.id.len() > MAX_ID
        || !r.id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(TagihanError::InvalidField("id"));
    }
    if r.pelanggan.trim().is_empty() || r.pelanggan.len() > MAX_NAMA {
        return Err(TagihanError::InvalidField("pelanggan"));
    }
    if r.jumlah_rupiah == 0 || r.jumlah_rupiah > MAX_JUMLAH_RUPIAH {
        return Err(TagihanError::InvalidField("jumlah_rupiah"));
    }
    if parse_date(&r.jatuh_tempo).is_none() {
        return Err(TagihanError::InvalidField("jatuh_tempo"));
    }
    if parse_date(&r.dibuat_pada).is_none() {
        return Err(TagihanError::InvalidField("dibuat_pada"));
    }
    if r.catatan.len() > 500 {
        return Err(TagihanError::InvalidField("catatan"));
    }
    Ok(())
}

/// Parse "YYYY-MM-DD" into (year, month, day). None when malformed or the
/// date does not exist (including 29 Feb on non-leap years).
pub fn parse_date(s: &str) -> Option<(i64, u32, u32)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |a: u8, b: u8| -> Option<u32> {
        if !a.is_ascii_digit() || !b.is_ascii_digit() {
            return None;
        }
        Some(((a - b'0') as u32) * 10 + ((b - b'0') as u32))
    };
    let year = num(b[0], b[1])? * 100 + num(b[2], b[3])?;
    let month = num(b[5], b[6])?;
    let day = num(b[8], b[9])?;
    if !(2000..=2100).contains(&year) || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let dim = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    if day > dim {
        return None;
    }
    Some((year as i64, month, day))
}

/// Days from civil (Howard Hinnant's algorithm). 1970-01-01 is day 0.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Days since the Unix epoch for a "YYYY-MM-DD" date.
pub fn days_of(date: &str) -> Option<i64> {
    parse_date(date).map(|(y, m, d)| days_from_civil(y, m, d))
}

/// True when the invoice is unpaid and its due date is before `today_days`.
pub fn is_overdue(t: &Tagihan, today_days: i64) -> bool {
    if !t.status.is_unpaid() {
        return false;
    }
    match days_of(&t.jatuh_tempo) {
        Some(due) => due < today_days,
        None => false,
    }
}

/// Yes/no rules the agent may ask. Only the rules present are answered.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Rules {
    /// True when any unpaid invoice is past its due date.
    #[serde(default)]
    pub any_overdue: Option<bool>,
    /// True when the total unpaid amount is at least this many rupiah.
    #[serde(default)]
    pub total_outstanding_at_least: Option<u64>,
    /// True when the number of unpaid invoices is at least this many.
    #[serde(default)]
    pub unpaid_count_at_least: Option<u64>,
    /// True when this customer has at least one unpaid invoice.
    #[serde(default)]
    pub customer_has_unpaid: Option<String>,
}

pub fn parse_rules(bytes: &[u8]) -> Result<Rules, TagihanError> {
    #[derive(Deserialize)]
    struct Envelope {
        rules: Rules,
    }
    let env: Envelope =
        serde_json::from_slice(bytes).map_err(|_| TagihanError::InvalidField("rules"))?;
    if let Some(name) = &env.rules.customer_has_unpaid {
        if name.trim().is_empty() || name.len() > MAX_NAMA {
            return Err(TagihanError::InvalidField("customer_has_unpaid"));
        }
    }
    Ok(env.rules)
}

/// Evaluate the asked rules over the seller's invoices. Only booleans come
/// back — never a name, date or amount.
pub fn evaluate(
    invoices: &[Tagihan],
    rules: &Rules,
    today_days: i64,
) -> BTreeMap<String, bool> {
    let mut answers: BTreeMap<String, bool> = BTreeMap::new();
    let unpaid: Vec<&Tagihan> = invoices.iter().filter(|t| t.status.is_unpaid()).collect();
    let total_outstanding: u64 = unpaid.iter().map(|t| t.jumlah_rupiah).sum();

    if rules.any_overdue.is_some() {
        answers.insert(
            "any_overdue".to_string(),
            unpaid.iter().any(|t| is_overdue(t, today_days)),
        );
    }
    if let Some(min) = rules.total_outstanding_at_least {
        answers.insert(
            "total_outstanding_at_least".to_string(),
            total_outstanding >= min,
        );
    }
    if let Some(min) = rules.unpaid_count_at_least {
        answers.insert(
            "unpaid_count_at_least".to_string(),
            unpaid.len() as u64 >= min,
        );
    }
    if let Some(name) = &rules.customer_has_unpaid {
        answers.insert(
            "customer_has_unpaid".to_string(),
            unpaid.iter().any(|t| &t.pelanggan == name),
        );
    }
    answers
}

/// Owner-only aggregates. Numbers only, no names and no per-invoice amounts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub jumlah_tagihan: u64,
    pub jumlah_belum_lunas: u64,
    pub jumlah_lunas: u64,
    pub total_belum_lunas_rupiah: u64,
    pub total_lunas_rupiah: u64,
    pub jumlah_jatuh_tempo: u64,
}

pub fn summarize(invoices: &[Tagihan], today_days: i64) -> Summary {
    let mut s = Summary {
        jumlah_tagihan: invoices.len() as u64,
        jumlah_belum_lunas: 0,
        jumlah_lunas: 0,
        total_belum_lunas_rupiah: 0,
        total_lunas_rupiah: 0,
        jumlah_jatuh_tempo: 0,
    };
    for t in invoices {
        if t.status.is_unpaid() {
            s.jumlah_belum_lunas += 1;
            s.total_belum_lunas_rupiah += t.jumlah_rupiah;
            if is_overdue(t, today_days) {
                s.jumlah_jatuh_tempo += 1;
            }
        } else {
            s.jumlah_lunas += 1;
            s.total_lunas_rupiah += t.jumlah_rupiah;
        }
    }
    s
}

/// Key helpers. Records are keyed by the caller's DID so an agent can only
/// ever reach the customer who granted it.
pub fn invoice_key(did_hex: &str, id: &str) -> String {
    format!("inv:{}:{}", did_hex, id)
}

pub fn index_key(did_hex: &str) -> String {
    format!("idx:{}", did_hex)
}

/// The caller may only act for themselves: a delegated call (an agent acting
/// for a customer) is refused for store/forget/summary.
pub fn self_only_key(
    calling_user_did: Option<&[u8]>,
    is_delegated: bool,
) -> Result<String, TagihanError> {
    if is_delegated {
        return Err(TagihanError::InvalidField("delegated"));
    }
    let did = calling_user_did.ok_or(TagihanError::NoRecord)?;
    Ok(hex::encode(did))
}

/// The record owner for a check: on an agent's call, the customer who
/// granted it. The agent cannot name anyone else.
pub fn subject_key(calling_user_did: Option<&[u8]>) -> Result<String, TagihanError> {
    let did = calling_user_did.ok_or(TagihanError::NoRecord)?;
    Ok(hex::encode(did))
}
