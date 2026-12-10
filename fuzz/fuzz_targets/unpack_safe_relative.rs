#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    quark::fuzz_bridge::safe_relative(data);
});
