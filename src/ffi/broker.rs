//! Safe wrappers around the broker functions we call.

use std::ffi::CString;

use super::bindings::*;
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
