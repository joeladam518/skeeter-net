//! Integration tests: the built plugin in a real broker, against each database.
//!
//! They need the compose stack in this folder, so plain `cargo test` skips them. Run them with
//! `tests/integration/run.sh`.

mod harness;

use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use harness::{
    Driver, FIRST_SECRET, PASSWORD, Restore, Sub, delete_secret, edit_bridge, hide_secret_table, hide_table, log_count,
    logs_in, publish, publish_retained, token, unhide_secret_table, unhide_table, wait_tick, write_secret,
};
use serde_json::json;

// ---- Logins ----

#[test]
#[ignore = "needs the compose stack"]
fn a_good_password_logs_in() {
    for d in Driver::ALL {
        assert!(logs_in(&d.broker(), "bridge", PASSWORD), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_bad_password_is_refused() {
    for d in Driver::ALL {
        assert!(!logs_in(&d.broker(), "bridge", "wrong"), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn an_unknown_user_is_refused_without_defer() {
    for d in Driver::ALL {
        assert!(!logs_in(&d.broker(), "legacy", "legacy-pw"), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn an_unknown_user_defers_to_password_file() {
    // On 2.0.18, a deferred login falls through to password_file.
    for d in Driver::ALL {
        assert!(logs_in(&d.defer_broker(), "legacy", "legacy-pw"), "{d:?}");
        assert!(!logs_in(&d.defer_broker(), "legacy", "wrong"), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_known_user_is_never_deferred() {
    // `passwd` has both users with these passwords, so deferring would let them in.
    for d in Driver::ALL {
        let host = d.defer_broker();
        assert!(!logs_in(&host, "off", PASSWORD), "{d:?}: disabled");
        assert!(!logs_in(&host, "bridge", "passwd-pw"), "{d:?}: wrong password");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_valid_token_logs_in() {
    let t = token("web-42", 3600, json!([]));
    for d in Driver::ALL {
        assert!(logs_in(&d.broker(), "web-42", &t), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn an_expired_token_is_refused() {
    let t = token("web-42", -300, json!([]));
    for d in Driver::ALL {
        assert!(!logs_in(&d.broker(), "web-42", &t), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_token_for_another_user_is_refused() {
    let t = token("web-7", 3600, json!([]));
    for d in Driver::ALL {
        assert!(!logs_in(&d.broker(), "web-42", &t), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_database_error_denies_logins() {
    for d in Driver::ALL {
        let _restore = Restore(|| unhide_table(d));
        hide_table(d);
        assert!(!logs_in(&d.broker(), "bridge", PASSWORD), "{d:?}");
        assert!(!logs_in(&d.defer_broker(), "legacy", "legacy-pw"), "{d:?}: deferred");
    }
}

// ---- ACLs ----

#[test]
#[ignore = "needs the compose stack"]
fn publishing_respects_write_rules() {
    let t = token("web-42", 3600, json!([{"pattern": "#", "access": "read"}]));
    for d in Driver::ALL {
        let host = d.broker();
        let web = Sub::start(&host, "web-42", &t, "#", 3);
        // bridge may write home/#, but not to/home/#.
        publish(&host, "bridge", PASSWORD, "home/pub-test", "allowed");
        publish(&host, "bridge", PASSWORD, "to/home/pub-test", "denied");
        let got = web.finish();
        assert_eq!(got.lines, ["home/pub-test allowed"], "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn deliveries_respect_read_rules() {
    let acl = json!([
        {"pattern": "home/#", "access": "read"},
        {"pattern": "to/home/#", "access": "write"},
    ]);
    let t = token("web-42", 3600, acl);
    for d in Driver::ALL {
        let host = d.broker();
        // Both subscribe to everything. Their read rules decide what reaches them.
        let web = Sub::start(&host, "web-42", &t, "#", 3);
        let bridge = Sub::start(&host, "bridge", PASSWORD, "#", 3);
        publish(&host, "bridge", PASSWORD, "home/read-test", "for-web");
        publish(&host, "web-42", &t, "to/home/read-test", "for-bridge");
        let web = web.finish();
        let bridge = bridge.finish();
        assert_eq!(web.lines, ["home/read-test for-web"], "{d:?}");
        assert_eq!(bridge.lines, ["to/home/read-test for-bridge"], "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn retained_messages_respect_read_rules() {
    let acl = json!([{"pattern": "home/#", "access": "read"}]);
    let t = token("web-42", 3600, acl);
    for d in Driver::ALL {
        let host = d.broker();
        let topic = "home/retained-test";
        publish_retained(&host, "bridge", PASSWORD, topic, "kept");
        let _clear = Restore(|| publish_retained(&host, "bridge", PASSWORD, topic, ""));
        // Subscribers that arrive later get the retained message, if they may read it.
        let web = Sub::start(&host, "web-42", &t, topic, 2);
        let bridge = Sub::start(&host, "bridge", PASSWORD, topic, 2);
        assert_eq!(web.finish().lines, ["home/retained-test kept"], "{d:?}");
        assert!(bridge.finish().lines.is_empty(), "{d:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_null_or_invalid_acl_allows_nothing() {
    let t = token("web-42", 3600, json!([{"pattern": "#", "access": "read"}]));
    for d in Driver::ALL {
        let host = d.broker();
        for user in ["noacl", "badacl"] {
            assert!(logs_in(&host, user, PASSWORD), "{d:?} {user}");
            let web = Sub::start(&host, "web-42", &t, "#", 3);
            let sub = Sub::start(&host, user, PASSWORD, "#", 2);
            publish(&host, "bridge", PASSWORD, "home/acl-test", "to-everyone");
            publish(&host, user, PASSWORD, "home/acl-test", "from-user");
            let got = sub.finish();
            let web = web.finish();
            assert!(got.lines.is_empty(), "{d:?} {user} read {:?}", got.lines);
            assert_eq!(web.lines, ["home/acl-test to-everyone"], "{d:?} {user}");
        }
    }
}

// ---- Revocation and the secret ----

#[test]
#[ignore = "needs the compose stack"]
fn disabling_a_row_kicks_within_one_tick() {
    for d in Driver::ALL {
        let sub = Sub::start(&d.broker(), "bridge", PASSWORD, "to/home/#", 10);
        let _restore = Restore(|| edit_bridge(d, "enabled = TRUE"));
        edit_bridge(d, "enabled = FALSE");
        wait_tick();
        let got = sub.finish();
        assert!(got.refused && !got.timed_out, "{d:?}: {got:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn changing_the_password_kicks_within_one_tick() {
    for d in Driver::ALL {
        let sub = Sub::start(&d.broker(), "bridge", PASSWORD, "to/home/#", 10);
        let _restore = Restore(|| edit_bridge(d, "password = SUBSTRING(password, 2)"));
        // Any change to the stored hash counts. A leading 'x' also makes the hash unusable.
        edit_bridge(d, "password = CONCAT('x', password)");
        wait_tick();
        let got = sub.finish();
        assert!(got.refused && !got.timed_out, "{d:?}: {got:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_database_error_on_a_tick_keeps_clients() {
    // An error while rechecking keeps the client. Only a real answer kicks.
    for d in Driver::ALL {
        let sub = Sub::start(&d.broker(), "bridge", PASSWORD, "to/home/#", 4);
        let _restore = Restore(|| unhide_table(d));
        hide_table(d);
        wait_tick();
        let got = sub.finish();
        assert!(!got.refused && got.timed_out, "{d:?}: {got:?}");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn replacing_the_secret_kicks_token_clients_and_refuses_old_tokens() {
    let old = token("web-42", 3600, json!([]));
    let mut web = Vec::new();
    let mut bridge = Vec::new();
    for d in Driver::ALL {
        web.push(Sub::start(&d.broker(), "web-42", &old, "home/#", 10));
        bridge.push(Sub::start(&d.broker(), "bridge", PASSWORD, "to/home/#", 6));
    }

    let _restore = Restore(|| {
        write_secret(FIRST_SECRET);
        wait_tick();
    });
    write_secret("fake-integration-secret-2");
    wait_tick();

    let new = token("web-42", 3600, json!([]));
    for (d, (web, bridge)) in Driver::ALL.into_iter().zip(web.into_iter().zip(bridge)) {
        let web = web.finish();
        let bridge = bridge.finish();
        assert!(web.refused && !web.timed_out, "{d:?} token client: {web:?}");
        assert!(!bridge.refused && bridge.timed_out, "{d:?} password client: {bridge:?}");
        assert!(!logs_in(&d.broker(), "web-42", &old), "{d:?}: old token");
        assert!(logs_in(&d.broker(), "web-42", &new), "{d:?}: new token");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn deleting_the_secret_denies_everything_kicks_everyone_and_logs_once() {
    let missing = "token secret missing";
    let t = token("web-42", 3600, json!([]));
    let mut before = Vec::new();
    let mut subs = Vec::new();
    for d in Driver::ALL {
        before.push(log_count(&d.broker(), missing));
        let bridge = Sub::start(&d.broker(), "bridge", PASSWORD, "to/home/#", 20);
        let web = Sub::start(&d.broker(), "web-42", &t, "home/#", 20);
        subs.push([bridge, web]);
    }

    let _restore = Restore(|| {
        write_secret(FIRST_SECRET);
        wait_tick();
    });
    delete_secret();
    // Several ticks, to prove it logs once and not every tick.
    wait_tick();
    wait_tick();

    for ((d, subs), before) in Driver::ALL.into_iter().zip(subs).zip(before) {
        for got in subs.map(Sub::finish) {
            assert!(got.refused && !got.timed_out, "{d:?}: {got:?}");
        }
        assert!(!logs_in(&d.broker(), "bridge", PASSWORD), "{d:?}: password login");
        assert!(!logs_in(&d.broker(), "web-42", &t), "{d:?}: token login");
        assert_eq!(log_count(&d.broker(), missing), before + 1, "{d:?}: log");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_database_error_reading_the_secret_keeps_it() {
    // A failed read isn't a missing secret: connected clients stay, and token logins still work.
    let missing = "token secret missing";
    let t = token("web-42", 3600, json!([]));
    let mut before = Vec::new();
    let mut subs = Vec::new();
    for d in Driver::ALL {
        before.push(log_count(&d.broker(), missing));
        subs.push(Sub::start(&d.broker(), "bridge", PASSWORD, "to/home/#", 5));
    }
    let _restore = Restore(|| {
        for d in Driver::ALL {
            unhide_secret_table(d);
        }
    });
    for d in Driver::ALL {
        hide_secret_table(d);
    }
    wait_tick();

    for ((d, sub), before) in Driver::ALL.into_iter().zip(subs).zip(before) {
        let got = sub.finish();
        assert!(!got.refused && got.timed_out, "{d:?}: {got:?}");
        assert!(logs_in(&d.broker(), "web-42", &t), "{d:?}: token login");
        assert_eq!(log_count(&d.broker(), missing), before, "{d:?}: logged missing");
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn a_connected_token_client_is_denied_once_exp_passes() {
    // Expired 50s ago: inside the 60s leeway for about 10 more seconds. The three subscribers
    // take about 3s to start, which leaves room on both sides.
    let acl = json!([{"pattern": "home/#", "access": "read"}]);
    let t = token("web-42", -50, acl);
    let mut subs = Vec::new();
    for d in Driver::ALL {
        subs.push(Sub::start(&d.broker(), "web-42", &t, "home/exp-test", 25));
    }
    for d in Driver::ALL {
        publish(&d.broker(), "bridge", PASSWORD, "home/exp-test", "before");
    }
    // Now well past exp + 60s.
    sleep(Duration::from_secs(15));
    for d in Driver::ALL {
        publish(&d.broker(), "bridge", PASSWORD, "home/exp-test", "after");
    }
    for (d, sub) in Driver::ALL.into_iter().zip(subs) {
        assert_eq!(sub.finish().lines, ["home/exp-test before"], "{d:?}");
    }
}

// ---- Broker behavior on 2.0.x ----

#[test]
#[ignore = "needs the compose stack"]
fn when_every_handler_defers_the_acl_check_is_denied() {
    // 2.0.18: the plugin defers a client it has no state for, password_file has no ACL check, and
    // the broker denies when every handler defers. So password_file users can log in, but can't
    // subscribe, receive or publish unless something else, such as an acl_file, allows it.
    let t = token("web-42", 3600, json!([{"pattern": "#", "access": "read"}]));
    for d in Driver::ALL {
        let host = d.defer_broker();
        let web = Sub::start(&host, "web-42", &t, "#", 3);
        let legacy = Sub::start(&host, "legacy", "legacy-pw", "#", 2);
        publish(&host, "bridge", PASSWORD, "home/defer-test", "to-everyone");
        assert!(publish(&host, "legacy", "legacy-pw", "home/defer-test", "x"), "{d:?}");
        let got = legacy.finish();
        assert!(got.subscribe_denied && got.lines.is_empty(), "{d:?}: {got:?}");
        assert_eq!(web.finish().lines, ["home/defer-test to-everyone"], "{d:?}");
    }
}

/// How many times the plugin has logged a DISCONNECT for client `id` on `host`.
fn disconnects(host: &str, id: &str) -> usize {
    log_count(host, &format!("client {id} disconnected"))
}

#[test]
#[ignore = "needs the compose stack"]
fn disconnect_fires_for_a_kick() {
    for d in Driver::ALL {
        let host = d.broker();
        let before = disconnects(&host, "kick-test");
        let args = ["-i", "kick-test"];
        let sub = Sub::start_with(&host, "bridge", PASSWORD, "to/home/#", 60, &args);
        // Frozen, it can't leave or reconnect by itself, so the kick causes the only DISCONNECT.
        signal("STOP", sub.pid());
        let _restore = Restore(|| edit_bridge(d, "enabled = TRUE"));
        edit_bridge(d, "enabled = FALSE");
        wait_tick();
        assert_eq!(disconnects(&host, "kick-test"), before + 1, "{d:?}");
        signal("KILL", sub.pid());
        sub.finish();
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn disconnect_fires_for_a_takeover() {
    for d in Driver::ALL {
        let host = d.broker();
        let before = disconnects(&host, "takeover-test");
        let args = ["-i", "takeover-test"];
        let sub = Sub::start_with(&host, "bridge", PASSWORD, "to/home/#", 60, &args);
        // Frozen, it can't leave or reconnect by itself.
        signal("STOP", sub.pid());
        // A second connection with the same client id closes the first one.
        let took_over = Command::new("mosquitto_pub")
            .args(["-h", &host, "-u", "bridge", "-P", PASSWORD, "-i", "takeover-test"])
            .args(["-t", "home/takeover-test", "-m", "1"])
            .status()
            .expect("run mosquitto_pub");
        assert!(took_over.success(), "{d:?}");
        sleep(Duration::from_secs(1));
        // One for the client that was taken over, and one for mosquitto_pub leaving.
        assert_eq!(disconnects(&host, "takeover-test"), before + 2, "{d:?}");
        signal("KILL", sub.pid());
        sub.finish();
    }
}

#[test]
#[ignore = "needs the compose stack"]
fn disconnect_fires_for_a_keepalive_timeout() {
    let timeout = "Client keepalive-test has exceeded timeout";
    let mut frozen = Vec::new();
    for d in Driver::ALL {
        let host = d.broker();
        let before = (log_count(&host, timeout), disconnects(&host, "keepalive-test"));
        // Freeze a client that promised to ping every 5s. The broker gives up after 7.5s, but it
        // only checks every few seconds, so wait longer.
        let args = ["-i", "keepalive-test", "-k", "5"];
        let sub = Sub::start_with(&host, "bridge", PASSWORD, "to/home/#", 60, &args);
        signal("STOP", sub.pid());
        frozen.push((d, sub, before));
    }
    sleep(Duration::from_secs(15));
    for (d, sub, (timeouts, seen)) in frozen {
        let host = d.broker();
        assert_eq!(log_count(&host, timeout), timeouts + 1, "{d:?}: broker");
        assert_eq!(disconnects(&host, "keepalive-test"), seen + 1, "{d:?}: plugin");
        signal("KILL", sub.pid());
        sub.finish();
    }
}

/// Send a signal to a process, like `kill -STOP 1234`.
fn signal(name: &str, pid: u32) {
    let status = Command::new("kill")
        .args([format!("-{name}"), pid.to_string()])
        .status()
        .expect("run kill");
    assert!(status.success(), "kill -{name} {pid}");
}

#[test]
#[ignore = "needs the compose stack"]
fn init_runs_after_the_broker_drops_root() {
    // 2.0.18: the broker switches to the `mosquitto` user before it loads plugins. So a file
    // only root can read stops the broker, and the option files must be readable by mosquitto.
    let conf = "/work/tests/integration/conf/drops-root.conf";
    let password_file = "/tmp/drops-root/db_password";
    std::fs::create_dir_all("/tmp/drops-root").expect("mkdir");
    std::fs::write(password_file, "fake-db-password\n").expect("write");

    chmod("600", password_file);
    let out = Command::new("mosquitto")
        .args(["-c", conf])
        .output()
        .expect("run mosquitto");
    let log = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{log}");
    assert!(log.contains("can't read"), "{log}");

    // The control: readable by everyone, and it starts.
    chmod("644", password_file);
    let mut broker = Command::new("mosquitto")
        .args(["-c", conf])
        .stderr(Stdio::null())
        .spawn()
        .expect("run mosquitto");
    sleep(Duration::from_secs(1));
    let exited = broker.try_wait().expect("check the broker");
    assert!(exited.is_none(), "the broker stopped: {exited:?}");
    broker.kill().expect("stop the broker");
    broker.wait().expect("wait for the broker");
}

fn chmod(mode: &str, path: &str) {
    let status = Command::new("chmod").args([mode, path]).status().expect("run chmod");
    assert!(status.success(), "chmod {mode} {path}");
}
