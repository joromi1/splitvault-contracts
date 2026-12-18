#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::token::Client as TokenClient;
use soroban_sdk::{Address, Env, Vec};
use split::types::InvoiceStatus;
use split_fuzz::{client, default_options, fund, offset_timestamp, setup};

#[derive(Debug, Arbitrary)]
struct Input {
    deadline_offset_secs: i32,
    pay_amount: i64,
    advance_past_deadline: bool,
    invoice_id: u64,
    call_twice: bool,
}

fuzz_target!(|input: Input| {
    let env = Env::default();
    let (contract_id, token_id) = setup(&env);
    let c = client(&env, &contract_id);
    let tk = TokenClient::new(&env, &token_id);

    let creator = Address::generate(&env);
    let recipient = Address::generate(&env);
    let mut recipients = Vec::new(&env);
    recipients.push_back(recipient.clone());
    let mut amounts = Vec::new(&env);
    amounts.push_back(1_000_i128);

    let now = env.ledger().timestamp();
    let deadline = offset_timestamp(now, input.deadline_offset_secs as i64);
    let options = default_options(&env);

    let seed_id = c
        .try_create_invoice(&creator, &recipients, &amounts, &token_id, &deadline, &options)
        .ok()
        .and_then(|r| r.ok());

    if let Some(id) = seed_id {
        if input.pay_amount > 0 {
            let payer = Address::generate(&env);
            fund(&env, &token_id, &payer);
            let _ = c.try_pay(&payer, &id, &(input.pay_amount as i128), &0u64, &false, &false, &None);
        }
    }

    if input.advance_past_deadline {
        env.ledger().set_timestamp(deadline.saturating_add(1));
    }

    let invoice_id = match seed_id {
        Some(id) if input.invoice_id % 2 == 0 => id,
        _ => input.invoice_id,
    };

    // Issue #282: assert settlement and rollback outcomes around release attempts.
    let target_seed = seed_id.filter(|&id| id == invoice_id);
    let check_release = |target: Option<u64>| {
        let before = target.map(|id| {
            let inv = c.get_invoice(&id);
            (
                inv.status,
                inv.funded,
                tk.balance(&recipient),
                tk.balance(&contract_id),
            )
        });
        let res = c.try_release(&invoice_id);
        if let (Some(id), Some((status_b, funded_b, rec_b, ctr_b))) = (target, before) {
            let inv_after = c.get_invoice(&id);
            if matches!(res, Ok(Ok(()))) {
                assert_eq!(inv_after.status, InvoiceStatus::Released, "successful release must mark Released");
                assert!(
                    tk.balance(&recipient) > rec_b,
                    "successful release must transfer funds to recipient"
                );
            } else {
                assert_eq!(inv_after.status, status_b, "rejected release mutated status");
                assert_eq!(inv_after.funded, funded_b, "rejected release mutated funded");
                assert_eq!(tk.balance(&recipient), rec_b, "rejected release mutated recipient balance");
                assert_eq!(tk.balance(&contract_id), ctr_b, "rejected release mutated contract balance");
            }
        }
    };

    check_release(target_seed);

    if input.call_twice {
        check_release(target_seed);
    }
});
