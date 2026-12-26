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
}
