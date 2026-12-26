//! ACL rules: parsing the contract's JSON, and deciding one access.

use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Access {
    Read,
    Write,
    Readwrite,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub pattern: String,
    pub access: Access,
}

/// What the client is trying to do. Mirrors `MOSQ_ACL_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Read,
    Write,
    Subscribe,
    Unsubscribe,
}

impl Op {
    /// From the broker's `access` value. Anything unexpected is `None`, which denies.
    pub(crate) fn from_access(access: i32) -> Option<Op> {
        match access {
            0x01 => Some(Op::Read),
            0x02 => Some(Op::Write),
            0x04 => Some(Op::Subscribe),
            0x08 => Some(Op::Unsubscribe),
            _ => None,
        }
    }
}

/// Topic filter matching. The broker's `mosquitto_topic_matches_sub` in production, `RustMatcher`
/// in tests.
pub(crate) trait TopicMatcher {
    fn matches(&self, filter: &str, topic: &str) -> bool;
}

/// A client's rules. Empty means "deny everything".
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Acl {
    rules: Vec<Rule>,
}

impl Acl {
    pub(crate) fn from_rules(rules: Vec<Rule>) -> Acl {
        Acl { rules }
    }

    /// Parse the `acl` column. Invalid JSON is an error: the caller logs it and uses an empty ACL.
    pub(crate) fn parse(json: &str) -> Result<Acl, serde_json::Error> {
        serde_json::from_str::<Vec<Rule>>(json).map(Acl::from_rules)
    }

    pub(crate) fn allows(&self, matcher: &dyn TopicMatcher, op: Op, topic: &str) -> bool {
        let wanted: &[Access] = match op {
            Op::Subscribe | Op::Unsubscribe => return true, // returns from function
            Op::Read => &[Access::Read, Access::Readwrite],
            Op::Write => &[Access::Write, Access::Readwrite],
        };
        self.rules
            .iter()
            .any(|r| wanted.contains(&r.access) && matcher.matches(&r.pattern, topic))
    }
}

/// MQTT topic matching in plain Rust, for unit tests. Integration tests check it agrees with the broker's.
#[cfg(test)]
pub(crate) struct RustMatcher;

#[cfg(test)]
impl TopicMatcher for RustMatcher {
    fn matches(&self, filter: &str, topic: &str) -> bool {
        if !valid_filter(filter) || topic.contains(['+', '#']) {
            return false;
        }
        // Wildcards at the start of a filter don't match $SYS-style topics.
        if topic.starts_with('$') && (filter.starts_with('+') || filter.starts_with('#')) {
            return false;
        }
        let mut f = filter.split('/');
        let mut t = topic.split('/');
        loop {
            match (f.next(), t.next()) {
                (Some("#"), _) => return true,
                (Some("+"), Some(_)) => {}
                (Some(a), Some(b)) if a == b => {}
                (None, None) => return true,
                _ => return false,
            }
        }
    }
}

#[cfg(test)]
fn valid_filter(filter: &str) -> bool {
    let levels: Vec<&str> = filter.split('/').collect();

    levels.iter().enumerate().all(|(i, level)| match *level {
        "#" => i == levels.len() - 1,
        "+" => true,
        other => !other.contains(['+', '#']),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acl(json: &str) -> Acl {
        Acl::parse(json).unwrap()
    }

    #[test]
    fn parses_the_contract_example() {
        let a = acl(r#"[{"pattern": "sensors/#", "access": "read"}, {"pattern": "cmd/+", "access": "write"}]"#);
        assert_eq!(
            a,
            Acl::from_rules(vec![
                Rule {
                    pattern: "sensors/#".to_string(),
                    access: Access::Read,
                },
                Rule {
                    pattern: "cmd/+".to_string(),
                    access: Access::Write,
                },
            ])
        );
    }

    #[test]
    fn an_empty_list_is_valid() {
        assert_eq!(acl("[]"), Acl::default());
    }

    #[test]
    fn invalid_json_and_unknown_access_values_are_errors() {
        // Not json
        assert!(Acl::parse("not json").is_err());
        // unknown access ("admin")
        assert!(Acl::parse(r#"[{"pattern":"a","access":"admin"}]"#).is_err());
        // uppercase access ("READ")
        assert!(Acl::parse(r#"[{"pattern":"a","access":"READ"}]"#).is_err());
        // missing access field
        assert!(Acl::parse(r#"[{"pattern":"a"}]"#).is_err());
        // single JSON object instead of a list
        assert!(Acl::parse(r#"{"pattern": "a", "access": "read"}"#).is_err());
        // unknown extra field ("qos": 2)
        assert!(Acl::parse(r#"[{"pattern":"a","access":"read","qos": 2}]"#).is_err());
        // a list with one valid rule and one invalid rule
        assert!(Acl::parse(r#"[{"pattern":"a","access":"read"},{"pattern":"b","access":"admin"}]"#).is_err());
    }

    #[test]
    fn plus_matches_one_level() {
        let m = RustMatcher;
        assert!(m.matches("home/+/temp", "home/kitchen/temp"));
        assert!(!m.matches("home/+/temp", "home/a/b/temp"));
        assert!(!m.matches("home/+", "home"));
        assert!(m.matches("a/+/b", "a//b"));
    }

    #[test]
    fn hash_matches_the_rest_and_the_parent() {
        let m = RustMatcher;
        assert!(m.matches("home/#", "home/a/b/c"));
        assert!(m.matches("home/#", "home"));
        assert!(!m.matches("home/#", "house/a"));
        assert!(m.matches("#", "anything/at/all"));
    }

    #[test]
    fn dollar_topics_need_an_explicit_filter() {
        let m = RustMatcher;
        assert!(!m.matches("#", "$SYS/broker/uptime"));
        assert!(!m.matches("+/broker/uptime", "$SYS/broker/uptime"));
        assert!(m.matches("$SYS/#", "$SYS/broker/uptime"));
    }

    #[test]
    fn invalid_filters_match_nothing() {
        let m = RustMatcher;
        assert!(!m.matches("home/#/x", "home/a/x"));
        assert!(!m.matches("ho#me", "ho#me"));
        assert!(!m.matches("a+b", "a+b"));
        assert!(!m.matches("home/+", "home/#"));
    }

    #[test]
    fn each_access_value_grants_what_it_says() {
        let m = RustMatcher;
        let a = acl(
            r#"[{"pattern":"r/#","access":"read"},{"pattern":"w/#","access":"write"},{"pattern":"rw/#","access":"readwrite"}]"#,
        );
        assert!(a.allows(&m, Op::Read, "r/1"));
        assert!(!a.allows(&m, Op::Write, "r/1"));
        assert!(a.allows(&m, Op::Write, "w/1"));
        assert!(!a.allows(&m, Op::Read, "w/1"));
        assert!(a.allows(&m, Op::Read, "rw/1"));
        assert!(a.allows(&m, Op::Write, "rw/1"));
        assert!(!a.allows(&m, Op::Read, "other"));
    }

    #[test]
    fn subscribe_and_unsubscribe_are_always_allowed() {
        let empty = Acl::default();
        assert!(empty.allows(&RustMatcher, Op::Subscribe, "anything/#"));
        assert!(empty.allows(&RustMatcher, Op::Unsubscribe, "anything/#"));
    }

    #[test]
    fn an_empty_list_denies_everything() {
        let a = acl("[]");
        assert!(!a.allows(&RustMatcher, Op::Read, "a"));
        assert!(!a.allows(&RustMatcher, Op::Write, "a"));
    }

    #[test]
    fn access_bits_map_to_ops() {
        assert_eq!(Op::from_access(1), Some(Op::Read));
        assert_eq!(Op::from_access(2), Some(Op::Write));
        assert_eq!(Op::from_access(4), Some(Op::Subscribe));
        assert_eq!(Op::from_access(8), Some(Op::Unsubscribe));
        assert_eq!(Op::from_access(3), None);
        assert_eq!(Op::from_access(0), None);
    }
}
