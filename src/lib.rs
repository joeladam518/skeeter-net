//! A Mosquitto 2.0 plugin that checks logins and ACLs against a web app's credentials.

// Every `unsafe` block outside tests needs a `// SAFETY:` comment.
#![cfg_attr(not(test), deny(clippy::undocumented_unsafe_blocks))]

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
