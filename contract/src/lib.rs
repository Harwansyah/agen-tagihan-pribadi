//! Agen Tagihan Pribadi — brankas tagihan pribadi di TEE Terminal 3.
//!
//! The seller stores their invoices in a private vault on T3N. The agent can
//! only ask yes/no questions (`check`) or read owner-only aggregates
//! (`summary`). It never sees a customer name, a date, or an individual
//! amount. `store`, `summary` and `forget` refuse delegated calls: only the
//! seller writes, reads aggregates of, or deletes their own data.
//!
//! The Guest implementation lives in a `wasm32`-only module so `cargo test`
//! can run the pure logic in `logic.rs` natively.

pub mod logic;

use serde_json::json;

#[cfg(target_arch = "wasm32")]
mod guest {
    use super::*;
    use exports::z::tagihan_vault::contracts::{GenericInput, Guest};
    use host::interfaces::{kv_store, logging};
    use host::tenant::tenant_context;

    wit_bindgen::generate!({
        world: "tagihan-vault",
        path: "wit",
        generate_all,
    });

    // kv-store calls take the FULL map name: z:<hex tenant DID>:tagihan.
    fn tagihan_map() -> String {
        format!("z:{}:tagihan", hex::encode(tenant_context::tenant_did()))
    }

    fn input(req: &GenericInput) -> Result<Vec<u8>, String> {
        req.input
            .clone()
            .ok_or_else(|| "missing input".to_string())
    }

    fn reply(value: serde_json::Value) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&value).map_err(|e| e.to_string())
    }

    /// Load every invoice of the caller, via the id index stored under
    /// `idx:<did-hex>`. Returns an empty list when nothing was stored yet.
    fn load_invoices(did_hex: &str) -> Result<Vec<logic::Tagihan>, String> {
        let map = tagihan_map();
        let index_key = logic::index_key(did_hex);
        let index_bytes = kv_store::get(&map, index_key.as_bytes())?;
        let ids: Vec<String> = match index_bytes {
            Some(bytes) => {
                serde_json::from_slice(&bytes).map_err(|_| logic::TagihanError::CorruptRecord.to_string())?
            }
            None => Vec::new(),
        };
        let mut invoices = Vec::new();
        for id in &ids {
            let key = logic::invoice_key(did_hex, id);
            if let Some(bytes) = kv_store::get(&map, key.as_bytes())? {
                let tagihan: logic::Tagihan = serde_json::from_slice(&bytes)
                    .map_err(|_| logic::TagihanError::CorruptRecord.to_string())?;
                invoices.push(tagihan);
            }
        }
        Ok(invoices)
    }

    fn save_index(did_hex: &str, ids: &[String]) -> Result<(), String> {
        let map = tagihan_map();
        let bytes = serde_json::to_vec(ids).map_err(|e| e.to_string())?;
        kv_store::put(&map, logic::index_key(did_hex).as_bytes(), &bytes)?;
        Ok(())
    }

    struct Component;

    impl Guest for Component {
        fn store(req: GenericInput) -> Result<Vec<u8>, String> {
            // Refused on a delegated call: only the seller writes their own rows.
            let did_hex = logic::self_only_key(
                tenant_context::calling_user_did().as_deref(),
                tenant_context::is_delegated(),
            )
            .map_err(|e| e.to_string())?;

            let tagihan = logic::parse_record(&input(&req)?).map_err(|e| e.to_string())?;

            let invoices = load_invoices(&did_hex)?;
            if invoices.iter().any(|t| t.id == tagihan.id) {
                return Err(logic::TagihanError::DuplicateId.to_string());
            }
            let bytes = serde_json::to_vec(&tagihan).map_err(|e| e.to_string())?;
            kv_store::put(&tagihan_map(), logic::invoice_key(&did_hex, &tagihan.id).as_bytes(), &bytes)?;
            let mut ids: Vec<String> = invoices.iter().map(|t| t.id.clone()).collect();
            ids.push(tagihan.id.clone());
            save_index(&did_hex, &ids)?;

            logging::info("store: invoice saved")?; // never log a value
            reply(json!({ "stored": true, "id": tagihan.id, "custom": { "vault_op": "store" } }))
        }

        fn check(req: GenericInput) -> Result<Vec<u8>, String> {
            // The record owner — on an agent's call, the customer who granted
            // it. The agent cannot name anyone else.
            let did_hex = logic::subject_key(tenant_context::calling_user_did().as_deref())
                .map_err(|e| e.to_string())?;
            let rules = logic::parse_rules(&input(&req)?).map_err(|e| e.to_string())?;
            let invoices = load_invoices(&did_hex)?;
            let today = (tenant_context::cluster_timestamp_secs() / 86_400) as i64;
            let answers = logic::evaluate(&invoices, &rules, today);
            let all_passed = answers.values().all(|ok| *ok);
            reply(json!({
                "answers": answers,
                // Lifted off the response by the node and stored as labels on
                // this call's activity-log entry.
                "custom": { "vault_op": "check", "rules_asked": answers.len().to_string(), "all_passed": all_passed.to_string() },
            }))
        }

        fn summary(_req: GenericInput) -> Result<Vec<u8>, String> {
            // Owner only: aggregates of your own invoices, never anyone else's.
            let did_hex = logic::self_only_key(
                tenant_context::calling_user_did().as_deref(),
                tenant_context::is_delegated(),
            )
            .map_err(|e| e.to_string())?;
            let invoices = load_invoices(&did_hex)?;
            let today = (tenant_context::cluster_timestamp_secs() / 86_400) as i64;
            let summary = logic::summarize(&invoices, today);
            reply(json!({
                "summary": summary,
                "custom": { "vault_op": "summary" },
            }))
        }

        fn forget(req: GenericInput) -> Result<Vec<u8>, String> {
            let did_hex = logic::self_only_key(
                tenant_context::calling_user_did().as_deref(),
                tenant_context::is_delegated(),
            )
            .map_err(|e| e.to_string())?;
            #[derive(serde::Deserialize)]
            struct ForgetInput {
                id: String,
            }
            let input: ForgetInput = serde_json::from_slice(&input(&req)?)
                .map_err(|_| logic::TagihanError::InvalidField("id").to_string())?;
            let map = tagihan_map();
            let deleted = kv_store::delete(&map, logic::invoice_key(&did_hex, &input.id).as_bytes())?;
            if deleted {
                let mut invoices = load_invoices(&did_hex)?;
                invoices.retain(|t| t.id != input.id);
                let ids: Vec<String> = invoices.iter().map(|t| t.id.clone()).collect();
                save_index(&did_hex, &ids)?;
            }
            logging::info("forget: invoice deleted")?;
            reply(json!({ "deleted": deleted, "custom": { "vault_op": "forget" } }))
        }
    }

    export!(Component);
}
