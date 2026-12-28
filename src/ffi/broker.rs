//! Safe wrappers around the broker functions we call.

use std::ffi::CString;

use super::bindings::*;
use super::cstr::opt_str;
use crate::acl::TopicMatcher;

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
