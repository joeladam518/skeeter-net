//! Generates Rust bindings for the Mosquitto headers installed on the build machine.

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=wrapper.h");

    let bindings = bindgen::Builder::default()
        .header("wrapper.h")
        .allowlist_function(
            "mosquitto_(callback_register|callback_unregister|log_printf|client_id|client_username\
             |kick_client_by_clientid|kick_client_by_username|topic_matches_sub)",
        )
        .allowlist_type("mosquitto_(opt|plugin_id_t|evt_(basic_auth|acl_check|disconnect|tick|reload))")
        .allowlist_type("mosq_err_t|mosquitto_plugin_event")
        .allowlist_var("MOSQ_(ERR|EVT|ACL|LOG)_.*")
        .prepend_enum_name(false)
        .generate()
        .expect("bindgen couldn't read the Mosquitto headers. Are mosquitto-dev and libmosquitto-dev installed?");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("bindings.rs");

    bindings
        .write_to_file(out)
        .expect("couldn't write the generated bindings");
}
