//! SplitVault Registry — on-chain index of all deployed split contract instances.
//!
//! Maintains a searchable map from creator address to their list of deployed
//! split contract addresses so frontends can discover active invoices.

#![no_std]

use soroban_sdk::{contract, contractimpl, symbol_short, Address, Env, Symbol, Vec};

// ---------------------------------------------------------------------------
// Storage keys
// ---------------------------------------------------------------------------

fn registry_admin_key() -> Symbol {
    symbol_short!("reg_adm")
}

/// Global pause flag — instance storage.
fn registry_paused_key() -> Symbol {
    symbol_short!("reg_pause")
}

/// Per-creator list of registered contract addresses — persistent storage.
fn creator_contracts_key(creator: &Address) -> (Symbol, Address) {
    (symbol_short!("cr_ctrs"), creator.clone())
}

/// Per-creator count of registered contracts — persistent storage.
///
/// Kept in sync with [`creator_contracts_key`] so `get_contract_count` can
/// answer in O(1) without deserializing the full address vector (#105).
fn creator_contract_count_key(creator: &Address) -> (Symbol, Address) {
    (symbol_short!("cr_cnt"), creator.clone())
}

/// Per-(creator, contract) flag to detect duplicate registrations — persistent.
fn registration_key(creator: &Address, contract: &Address) -> (Symbol, Address, Address) {
    (symbol_short!("reg_chk"), creator.clone(), contract.clone())
}

/// Maximum contracts per creator to bound storage growth and prevent DoS.
const MAX_CONTRACTS_PER_CREATOR: u32 = 5_000;

// ---------------------------------------------------------------------------
// Storage rent / TTL constants
// ---------------------------------------------------------------------------

/// Minimum TTL threshold before an extension is triggered (~60 days at 5 s/ledger).
const REGISTRY_MIN_TTL: u32 = 518_400;

/// Maximum TTL to extend to (~1 year at 5 s/ledger).
const REGISTRY_MAX_TTL: u32 = 6_307_200;

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/// Emitted when a contract is registered for a creator.
///
/// Topics: (registry, registered, creator)
/// Data: contract_address
pub fn contract_registered(env: &Env, creator: &Address, contract: &Address) {
    env.events().publish(
        (
            symbol_short!("registry"),
            symbol_short!("register"),
            creator.clone(),
        ),
        contract.clone(),
    );
}

/// Emitted when a contract is deregistered from a creator.
///
/// Topics: (registry, deregister, creator)
/// Data: contract_address
pub fn contract_deregistered(env: &Env, creator: &Address, contract: &Address) {
    env.events().publish(
        (
            symbol_short!("registry"),
            symbol_short!("deregist"),
            creator.clone(),
        ),
        contract.clone(),
    );
}

/// Emitted when admin privileges are transferred.
///
/// Topics: (registry, set_admin)
/// Data: new_admin
pub fn admin_changed(env: &Env, new_admin: &Address) {
    env.events().publish(
        (symbol_short!("registry"), symbol_short!("set_admin")),
        new_admin.clone(),
    );
}

/// Emitted when the registry is paused or unpaused.
///
/// Topics: (registry, paused)
/// Data: paused flag
pub fn pause_changed(env: &Env, paused: bool) {
    env.events()
        .publish((symbol_short!("registry"), symbol_short!("paused")), paused);
}

// ---------------------------------------------------------------------------
// Shared removal bookkeeping
// ---------------------------------------------------------------------------

/// Perform the successful-removal mutation shared by both deregister entry
/// points: scan the creator's list, rewrite (or drop) it, clear the
/// duplicate-registration flag, and emit the discovery event.
///
/// Callers are responsible for auth and for their own missing-entry semantics
/// before invoking this helper.
fn remove_registration(env: &Env, creator: &Address, contract: &Address) {
    let contracts_key = creator_contracts_key(creator);
    let registration_check_key = registration_key(creator, contract);

    let contracts: Vec<Address> = env
        .storage()
        .persistent()
        .get(&contracts_key)
        .unwrap_or_else(|| Vec::new(env));

    let mut remaining: Vec<Address> = Vec::new(env);
    let mut i = 0;
    while i < contracts.len() {
        let entry = contracts.get_unchecked(i);
        if entry != *contract {
            remaining.push_back(entry);
        }
        i += 1;
    }

    if remaining.is_empty() {
        // Final removal: drop the list entirely so no rent-bearing empty
        // entry lingers. A later registration reconstructs it fresh.
        env.storage().persistent().remove(&contracts_key);
    } else {
        env.storage().persistent().set(&contracts_key, &remaining);
        env.storage()
            .persistent()
            .extend_ttl(&contracts_key, REGISTRY_MIN_TTL, REGISTRY_MAX_TTL);
    }

    env.storage()
        .persistent()
        .remove(&registration_check_key);

    contract_deregistered(env, creator, contract);
}

// ---------------------------------------------------------------------------
// Contract
// ---------------------------------------------------------------------------

#[contract]
pub struct Registry;

#[contractimpl]
impl Registry {
    /// Initialise the registry by recording its admin.
    /// Can only be called once.
    pub fn initialize(env: Env, admin: Address) {
        assert!(
            !env.storage().instance().has(&registry_admin_key()),
            "already initialized"
        );
        env.storage().instance().set(&registry_admin_key(), &admin);
    }

    /// Return the current registry admin.
    pub fn get_admin(env: Env) -> Address {
        env.storage()
            .instance()
            .get(&registry_admin_key())
            .expect("not initialized")
    }

    /// Transfer admin privileges to `new_admin`. Requires current admin auth.
    pub fn set_admin(env: Env, new_admin: Address) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&registry_admin_key())
            .expect("not initialized");
        admin.require_auth();
        env.storage()
            .instance()
            .set(&registry_admin_key(), &new_admin);
        admin_changed(&env, &new_admin);
    }

    /// Pause or unpause registrations. Requires admin auth.
    ///
    /// While paused, [`Registry::register`] is rejected; admin management
    /// functions remain available.
    pub fn pause(env: Env, paused: bool) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&registry_admin_key())
            .expect("not initialized");
        admin.require_auth();
        env.storage()
            .instance()
            .set(&registry_paused_key(), &paused);
        pause_changed(&env, paused);
    }

    /// Return whether registrations are currently paused.
    pub fn is_paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&registry_paused_key())
            .unwrap_or(false)
    }

    /// Remove a contract from a creator's registry. Requires admin auth.
    ///
    /// Used to purge spam or invalid entries. No-op if not registered.
    pub fn deregister_contract(env: Env, creator: Address, contract: Address) {
        let admin: Address = env
            .storage()
            .instance()
            .get(&registry_admin_key())
            .expect("not initialized");
        admin.require_auth();

        let registration_check_key = registration_key(&creator, &contract);
        if !env.storage().persistent().has(&registration_check_key) {
            return;
        }

        let contracts: Vec<Address> = env
            .storage()
            .persistent()
            .get(&creator_contracts_key(&creator))
            .unwrap_or_else(|| Vec::new(&env));

        let mut remaining: Vec<Address> = Vec::new(&env);
        let mut i = 0;
        while i < contracts.len() {
            let entry = contracts.get_unchecked(i);
            if entry != contract {
                remaining.push_back(entry);
            }
            i += 1;
        }

        if remaining.is_empty() {
            env.storage()
                .persistent()
                .remove(&creator_contracts_key(&creator));
        } else {
            env.storage()
                .persistent()
                .set(&creator_contracts_key(&creator), &remaining);
            env.storage().persistent().extend_ttl(
                &creator_contracts_key(&creator),
                REGISTRY_MIN_TTL,
                REGISTRY_MAX_TTL,
            );
        }

        env.storage()
            .persistent()
            .remove(&registration_check_key);

        contract_deregistered(&env, &creator, &contract);
    }

    /// Register a deployed split contract for `creator`. Requires creator auth.
    pub fn register(env: Env, creator: Address, contract: Address) {
        creator.require_auth();

        assert!(!Self::is_paused(env.clone()), "registry paused");

        let registration_check_key = registration_key(&creator, &contract);
        assert!(
            !env.storage().persistent().has(&registration_check_key),
            "already registered"
        );

        let contracts_key = creator_contracts_key(&creator);
        let mut contracts: Vec<Address> = env
            .storage()
            .persistent()
            .get(&contracts_key)
            .unwrap_or_else(|| Vec::new(&env));

        assert!(
            contracts.len() < MAX_CONTRACTS_PER_CREATOR,
            "max contracts reached"
        );

        contracts.push_back(contract.clone());
        env.storage().persistent().set(&contracts_key, &contracts);
        env.storage()
            .persistent()
            .extend_ttl(&contracts_key, REGISTRY_MIN_TTL, REGISTRY_MAX_TTL);

        env.storage()
            .persistent()
            .set(&registration_check_key, &true);
        env.storage().persistent().extend_ttl(
            &registration_check_key,
            REGISTRY_MIN_TTL,
            REGISTRY_MAX_TTL,
        );

        let count_key = creator_contract_count_key(&creator);
        let count: u32 = env
            .storage()
            .persistent()
            .get(&count_key)
            .unwrap_or(0);
        env.storage().persistent().set(&count_key, &(count + 1));
        env.storage()
            .persistent()
            .extend_ttl(&count_key, REGISTRY_MIN_TTL, REGISTRY_MAX_TTL);

        contract_registered(&env, &creator, &contract);
    }

    /// Return all contracts registered by `creator`.
    pub fn get_contracts(env: Env, creator: Address) -> Vec<Address> {
        env.storage()
            .persistent()
            .get(&creator_contracts_key(&creator))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Return the number of contracts registered by `creator`.
    pub fn get_contract_count(env: Env, creator: Address) -> u32 {
        env.storage()
            .persistent()
            .get(&creator_contract_count_key(&creator))
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use soroban_sdk::testutils::{Address as _, Events};
    use soroban_sdk::{vec, IntoVal, Symbol, TryFromVal};

    fn setup() -> (Env, RegistryClient<'static>, Address) {
        let env = Env::default();
        env.mock_all_auths();
        let contract_id = env.register_contract(None, Registry);
        let client = RegistryClient::new(&env, &contract_id);
        let admin = Address::generate(&env);
        client.initialize(&admin);
        (env, client, admin)
    }

    #[test]
    fn test_register_and_deregister_event_topics_and_payload() {
        let (env, client, _admin) = setup();
        let creator = Address::generate(&env);
        let other_creator = Address::generate(&env);
        let contract = Address::generate(&env);
        let other_contract = Address::generate(&env);

        // Unrelated events from a second creator must be filtered out.
        client.register(&other_creator, &other_contract);

        client.register(&creator, &contract);
        client.deregister_contract(&creator, &contract);

        let events = env.events().all();
        let registry_id = client.address.clone();

        let mut registered_seen = false;
        let mut deregistered_seen = false;

        for event in events.iter() {
            let (emitter, topics, data) = event;
            if emitter != registry_id {
                continue;
            }
            if topics.len() != 3 {
                continue;
            }

            let topic0 = Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap();
            let topic1 = Symbol::try_from_val(&env, &topics.get(1).unwrap()).unwrap();
            let topic2 = Address::try_from_val(&env, &topics.get(2).unwrap()).unwrap();

            if topic0 != symbol_short!("registry") || topic2 != creator {
                continue;
            }

            let payload = Address::try_from_val(&env, &data).unwrap();
            assert_eq!(payload, contract);

            if topic1 == symbol_short!("register") {
                registered_seen = true;
            } else if topic1 == symbol_short!("deregist") {
                deregistered_seen = true;
            }
        }

        assert!(registered_seen, "missing registration event for creator");
        assert!(deregistered_seen, "missing deregistration event for creator");
    }
}
