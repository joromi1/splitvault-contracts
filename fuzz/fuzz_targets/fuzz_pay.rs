#![no_main]

use libfuzzer_sys::fuzz_target;
use split_fuzz::{run_pay_case, PayFuzzInput};

fuzz_target!(|input: PayFuzzInput| {
    let _ = run_pay_case(&input);
});
