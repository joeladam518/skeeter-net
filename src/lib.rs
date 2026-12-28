//! A Mosquitto 2.0 plugin that checks logins and ACLs against a web app's credentials.

// Most of the crate isn't wired into the broker callbacks yet. Until it is, "never used" is expected.
// TODO: remove this line once everything is wired in.
#![allow(dead_code)]

mod acl;
mod clock;
mod config;
mod decision;
mod ffi;
mod password;
mod plugin;
mod secret;
mod store;
mod token;
