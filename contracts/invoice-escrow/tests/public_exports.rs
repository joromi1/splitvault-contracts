//! Issue #291: External Rust integration test verifying that library consumers
//! can import the escrow contract client, error enum, and data types from the
//! documented public crate paths.

use invoice_escrow::errors::Error as ModuleError;
use invoice_escrow::types::{EscrowInvoice as ModuleEscrowInvoice, EscrowStatus as ModuleEscrowStatus};
use invoice_escrow::{
    BlacklistEntry, BlacklistRetirement, Error, EscrowInvoice, EscrowReleased, EscrowStatus,
    InvoiceEscrowContract, InvoiceEscrowContractClient,
};
use soroban_sdk::testutils::Address as _;
use soroban_sdk::{Address, Env};

#[test]
fn external_consumer_can_import_client_error_and_escrow_types() {
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(InvoiceEscrowContract, ());
    let client = InvoiceEscrowContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    client.initialize(&admin);

    // Double initialization returns typed Error imported from crate root and errors module.
    let dup = client.try_initialize(&admin);
    assert!(matches!(dup, Err(Ok(Error::AlreadyInitialized))));
    assert_eq!(Error::AlreadyInitialized, ModuleError::AlreadyInitialized);

    // Missing invoice returns typed Error::InvoiceNotFound.
    let missing: Result<Result<EscrowInvoice, _>, Result<Error, _>> = client.try_get_invoice(&999);
    assert!(matches!(missing, Err(Ok(Error::InvoiceNotFound))));

    // Verify re-exported data types match module types and remain importable.
    assert_eq!(EscrowStatus::Pending, ModuleEscrowStatus::Pending);
    let _: Option<ModuleEscrowInvoice> = None;
    let _: Option<BlacklistEntry> = None;
    let _: Option<BlacklistRetirement> = None;
    let _: Option<EscrowReleased> = None;
}
