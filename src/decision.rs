//! What a check decided, before it becomes a C return code.

/// The answer to "may this client do this?". Only `Allow` lets anything through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum Decision {
    Allow,
    Deny,
    /// No opinion: let the next handler decide. Only for the two cases in docs/how-it-works.md.
    Defer,
}
