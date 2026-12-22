#![no_main]

use libfuzzer_sys::fuzz_target;
use split_fuzz::{run_release_case, ReleaseFuzzInput};

fuzz_target!(|input: ReleaseFuzzInput| {
    let _ = run_release_case(&input);
});
