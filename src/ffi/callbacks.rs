//! The broker's events → core decisions → return codes.

use std::ffi::c_int;

use super::bindings::*;
use crate::decision::Decision;

fn auth_code(d: Decision) -> c_int {
    match d {
        Decision::Allow => MOSQ_ERR_SUCCESS,
        Decision::Deny => MOSQ_ERR_AUTH,
        Decision::Defer => MOSQ_ERR_PLUGIN_DEFER,
    }
}

fn acl_code(d: Decision) -> c_int {
    match d {
        Decision::Allow => MOSQ_ERR_SUCCESS,
        Decision::Deny => MOSQ_ERR_ACL_DENIED,
        Decision::Defer => MOSQ_ERR_PLUGIN_DEFER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_auth_code() {
        assert_eq!(auth_code(Decision::Allow), 0); // MOSQ_ERR_SUCCESS
        assert_eq!(auth_code(Decision::Deny), 11); // MOSQ_ERR_AUTH
        assert_eq!(auth_code(Decision::Defer), 17); // MOSQ_ERR_PLUGIN_DEFER
    }

    #[test]
    fn test_acl_code() {
        assert_eq!(acl_code(Decision::Allow), 0); // MOSQ_ERR_SUCCESS
        assert_eq!(acl_code(Decision::Deny), 12); // MOSQ_ERR_ACL_DENIED
        assert_eq!(acl_code(Decision::Defer), 17); // MOSQ_ERR_PLUGIN_DEFER
    }
}
