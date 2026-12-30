//! Safe wrappers around the broker functions we call.

use std::ffi::CString;

use super::bindings::*;
use super::cstr::opt_str;
use crate::acl::TopicMatcher;
use crate::plugin::Kick;

/// `mosquitto_topic_matches_sub`. An error from the broker (an invalid filter) is "no match".
pub(crate) struct BrokerMatcher;

impl TopicMatcher for BrokerMatcher {
    fn matches(&self, filter: &str, topic: &str) -> bool {
        let (Ok(filter), Ok(topic)) = (CString::new(filter), CString::new(topic)) else {
            return false;
        };
        let mut result = false;
        // SAFETY: two valid C strings that outlive the call, and a valid bool to write the answer to.
        let rc = unsafe { mosquitto_topic_matches_sub(filter.as_ptr(), topic.as_ptr(), &mut result) };
        rc == MOSQ_ERR_SUCCESS && result
    }
}

/// The client's id, copied. `None` if the broker has none or it isn't UTF-8.
///
/// # Safety
///
/// `client` is a live client pointer the broker gave us in this callback.
pub(super) unsafe fn client_id(client: *const mosquitto) -> Option<String> {
    // SAFETY: the caller's promise. The broker's string lives at least as long as the client.
    unsafe { opt_str(mosquitto_client_id(client)) }.map(str::to_owned)
}

/// Disconnect a client.
///
/// **Never call this while holding the plugin lock.** For a plain MQTT client the broker runs our
/// DISCONNECT callback before this returns, and that callback locks.
pub(super) fn kick(k: &Kick) {
    let (rc, what) = match k {
        Kick::ClientId(id) => {
            let Ok(id) = CString::new(id.as_str()) else {
                return;
            };
            // SAFETY: a valid C string. with_will = false: a revoked client's will isn't published.
            let rc = unsafe { mosquitto_kick_client_by_clientid(id.as_ptr(), false) };
            (rc, "client id")
        }
        Kick::Username(name) => {
            let Ok(name) = CString::new(name.as_str()) else {
                return;
            };
            // SAFETY: a valid C string, never null: null would kick every client without a username.
            let rc = unsafe { mosquitto_kick_client_by_username(name.as_ptr(), false) };
            (rc, "username")
        }
    };
    if rc != MOSQ_ERR_SUCCESS && rc != MOSQ_ERR_NOT_FOUND {
        super::log::warning(&format!("kick by {what} failed: {rc}"));
    }
}

/// Stand-ins for the broker functions the unit tests reach. The real ones exist only inside a running broker,
/// so in the test binary the linker resolves our calls to these.
#[cfg(test)]
pub(super) mod fake {
    use std::cell::{Cell, RefCell};
    use std::ffi::{c_char, c_int};
    use std::ptr;

    use super::super::bindings::mosquitto;
    use super::super::cstr::opt_str;
    use crate::plugin::Kick;

    type OnKick = Box<dyn Fn(&Kick)>;

    // Per thread, because the C functions have nowhere to carry state and tests run in parallel.
    thread_local! {
        static CALLS: RefCell<Vec<(Kick, bool)>> = const { RefCell::new(Vec::new()) };
        static RETURN_CODE: Cell<c_int> = const { Cell::new(0) };
        static ON_KICK: RefCell<Option<OnKick>> = const { RefCell::new(None) };
    }

    /// Start a test from a clean broker whose kicks return `return_code`.
    pub(crate) fn reset(return_code: c_int) {
        CALLS.take();
        ON_KICK.take();
        RETURN_CODE.set(return_code);
    }

    /// Run `f` inside every kick, before it returns, as the broker runs DISCONNECT callbacks.
    ///
    /// `f` must not panic: it runs inside an `extern "C"` function, so a panic aborts the test binary.
    pub(crate) fn on_kick(f: impl Fn(&Kick) + 'static) {
        ON_KICK.set(Some(Box::new(f)));
    }

    /// Every kick the broker was asked for since `reset`, with its `with_will`.
    pub(crate) fn calls() -> Vec<(Kick, bool)> {
        CALLS.with_borrow(Clone::clone)
    }

    fn record(kick: Kick, with_will: bool) -> c_int {
        CALLS.with_borrow_mut(|calls| calls.push((kick.clone(), with_will)));
        ON_KICK.with_borrow(|on_kick| {
            if let Some(f) = on_kick {
                f(&kick);
            }
        });
        RETURN_CODE.get()
    }

    /// # Safety
    ///
    /// `s` is null or a valid C string.
    unsafe fn copy(s: *const c_char) -> String {
        // SAFETY: the caller's promise.
        unsafe { opt_str(s) }.unwrap_or("<null>").to_owned()
    }

    /// No id. Tests use made-up client pointers, so this never reads through `_client`.
    #[unsafe(no_mangle)]
    extern "C" fn mosquitto_client_id(_client: *const mosquitto) -> *const c_char {
        ptr::null()
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn mosquitto_kick_client_by_clientid(id: *const c_char, with_will: bool) -> c_int {
        // SAFETY: `kick` passes a valid C string.
        record(Kick::ClientId(unsafe { copy(id) }), with_will)
    }

    #[unsafe(no_mangle)]
    unsafe extern "C" fn mosquitto_kick_client_by_username(name: *const c_char, with_will: bool) -> c_int {
        // SAFETY: `kick` passes a valid C string.
        record(Kick::Username(unsafe { copy(name) }), with_will)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_kick_reaches_its_broker_function_without_the_will() {
        fake::reset(MOSQ_ERR_SUCCESS);
        let by_id = Kick::ClientId("bridge-1".into());
        let by_name = Kick::Username("web-42".into());

        kick(&by_id);
        kick(&by_name);

        assert_eq!(fake::calls(), vec![(by_id, false), (by_name, false)]);
    }

    #[test]
    fn a_name_with_a_nul_byte_never_reaches_the_broker() {
        fake::reset(MOSQ_ERR_SUCCESS);

        kick(&Kick::ClientId("bridge\0-1".into()));
        kick(&Kick::Username("web\0-42".into()));

        assert_eq!(fake::calls(), vec![]);
    }
}
