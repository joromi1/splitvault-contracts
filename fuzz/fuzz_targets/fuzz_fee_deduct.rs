//! Fuzz target for issue #520 — fee deduction edge cases.
//!
//! Exercises `_release_full` with randomised platform fee basis points,
//! tax basis points, and waiver combinations, verifying that the fee
//! arithmetic never panics or overflows.
//!
//! Run with: `cargo fuzz run fuzz_fee_deduct`

#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::{Address, Env, Vec};
use split::types::{InvoiceOptions, OverflowBehavior};
use split_fuzz::{client, default_options, fund, offset_timestamp, setup_raw};

#[derive(Debug, Arbitrary)]
struct Input {
    platform_fee_bps: u16,
    tax_bps: u16,
    pay_amount: u64,
    n_recipients: u8,
    waive_creator: bool,
}

fuzz_target!(|input: Input| {
    let env = Env::default();
    // Issue #279: use the registration-only fixture so we can initialize with
    // the fuzzed `platform_fee_bps` below — `setup` would initialize with 0.
    let (contract_id, token_id) = setup_raw(&env);
    let c = client(&env, &contract_id);

    let n = ((input.n_recipients as usize % 4) + 1).min(4);
    let platform_fee_bps = (input.platform_fee_bps as u32).min(10_000);
    let tax_bps = (input.tax_bps as u32).min(10_000);

    let admin = Address::generate(&env);
    let treasury = Address::generate(&env);
    c.initialize(
        &admin,
        &0_i128,
        &treasury,
        &token_id,
        &platform_fee_bps,
        &None,
        &0_u32,
        &0_u32,
        &0_u64,
    );

    let creator = Address::generate(&env);
    let mut recipients: Vec<Address> = Vec::new(&env);
    let mut amounts: Vec<i128> = Vec::new(&env);
    for i in 0..n {
        recipients.push_back(Address::generate(&env));
        amounts.push_back(((input.pay_amount as i128) / n as i128).max(1));
    }

    let now = env.ledger().timestamp();
    let deadline = offset_timestamp(now, 86400);
    env.ledger().set_timestamp(now);

    let mut opts = default_options(&env);
    opts.tax_bps = Some(tax_bps);
    if input.waive_creator {
        opts.allow_early_withdrawal = true;
    }

    let invoice_id = match c.try_create_invoice(
        &creator,
        &recipients,
        &amounts,
        &token_id,
        &deadline,
        &opts,
    ) {
        Ok(Ok(id)) => id,
        _ => return,
    };

    // Issue #398: exercise the actual creator fee-waiver branch. When the
    // fuzzed `waive_creator` flag is set, configure the real waiver state on
    // the client so fee treatment differs from the non-waived run on otherwise
    // identical invoices (tax settings remain fixed above).
    if input.waive_creator {
        let _ = c.try_set_fee_waiver(&admin, &creator, &true);
    }

    let payer = Address::generate(&env);
    fund(&env, &token_id, &payer);
    let total: i128 = amounts.iter().sum();

    // Issue #397: the valid-input branch must settle. A nominally valid fee
    // input that stops before payout is a harness failure, not a silent skip.
    let pay_res = c.try_pay(&payer, &invoice_id, &total, &0u64, &false, &false, &None);
    assert!(
        matches!(pay_res, Ok(Ok(_))),
        "valid fee input failed to pay: {:?}",
        pay_res
    );

    let release_res = c.try_release(&invoice_id);
    assert!(
        matches!(release_res, Ok(Ok(_))),
        "valid fee input failed to release: {:?}",
        release_res
    );

    // Issue #397: assert recipient, treasury, tax and escrow totals conserve
    // the paid amount after settlement.
    let token = soroban_sdk::token::Client::new(&env, &token_id);
    let mut recipient_total: i128 = 0;
    for i in 0..n {
        recipient_total += token.balance(&recipients.get(i).unwrap());
    }
    let treasury_total = token.balance(&treasury);
    let tax_total = token.balance(&admin);
    let escrow_total = token.balance(&contract_id);

    assert_eq!(
        recipient_total + treasury_total + tax_total + escrow_total,
        total,
        "fee settlement did not conserve token balances"
    );
    assert_eq!(escrow_total, 0, "escrow should be empty after release");
});
