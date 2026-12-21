//! Stops a Rust panic from unwinding into the broker's C code.

use super::log;
use std::ffi::c_int;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Run `f`. If it panics, return `on_panic` instead of letting the panic reach the broker.
pub(super) fn guard(on_panic: c_int, f: impl FnOnce() -> c_int) -> c_int {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(_) => {
            log::error("internal error (panic); failing closed");
            on_panic
        }
    }
}

#[cfg(test)]
mod tests {
    use super::guard;

    #[test]
    fn a_panic_becomes_the_fallback_code() {
        assert_eq!(guard(11, || panic!("boom")), 11);
    }

    #[test]
    fn a_normal_return_passes_through() {
        assert_eq!(guard(11, || 0), 0);
    }
}
