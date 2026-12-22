use super::*;
use soroban_sdk::{testutils::Address as _, BytesN, Env};

fn hash(env: &Env, byte: u8) -> BytesN<32> {
    BytesN::from_array(env, &[byte; 32])
}

#[test]
fn list_approved_wasm_hashes_empty() {
    let env = Env::default();
    let factory_id = env.register_contract(None, Factory);
    let client = FactoryClient::new(&env, &factory_id);

    assert_eq!(client.list_approved_wasm_hashes().len(), 0);
}

#[test]
fn list_approved_wasm_hashes_matches_membership() {
    let env = Env::default();
    let factory_id = env.register_contract(None, Factory);
    let client = FactoryClient::new(&env, &factory_id);

    let h1 = hash(&env, 1);
    let h2 = hash(&env, 2);

    client.approve_wasm_hash(&h1);
    client.approve_wasm_hash(&h2);

    let listed = client.list_approved_wasm_hashes();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed.get(0).unwrap(), h1);
    assert_eq!(listed.get(1).unwrap(), h2);
    assert!(client.is_wasm_hash_approved(&h1));
    assert!(client.is_wasm_hash_approved(&h2));

    // Repeat approval is idempotent and does not duplicate.
    client.approve_wasm_hash(&h1);
    let listed = client.list_approved_wasm_hashes();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed.get(0).unwrap(), h1);
    assert_eq!(listed.get(1).unwrap(), h2);

    // Revocation removes the hash from both list and membership.
    client.revoke_wasm_hash(&h1);
    let listed = client.list_approved_wasm_hashes();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed.get(0).unwrap(), h2);
    assert!(!client.is_wasm_hash_approved(&h1));
    assert!(client.is_wasm_hash_approved(&h2));
}
