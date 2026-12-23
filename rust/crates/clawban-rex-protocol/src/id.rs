//! The ids Rex and Clawban give panes. They become file names and arguments, so each has one strict form.

const LONGEST_SUFFIX: usize = 64;

/// An agent's id: `cb_` and 32 lowercase hex digits.
pub fn is_agent(id: &str) -> bool {
    id.strip_prefix("cb_")
        .is_some_and(|hex| hex.len() == 32 && hex.bytes().all(is_hex))
}

/// A Rex block's id: `block:` and up to 64 lowercase hex digits and dashes.
pub fn is_block(id: &str) -> bool {
    has_form(id, "block:")
}

/// A Rex session's id: `session:`, then as a block's.
pub fn is_session(id: &str) -> bool {
    has_form(id, "session:")
}

/// A Rex window's id: `window:`, then as a block's.
pub fn is_window(id: &str) -> bool {
    has_form(id, "window:")
}

/// A Rex client's id: `client:`, then as a block's.
pub fn is_client(id: &str) -> bool {
    has_form(id, "client:")
}

fn has_form(id: &str, prefix: &str) -> bool {
    id.strip_prefix(prefix).is_some_and(|rest| {
        (1..=LONGEST_SUFFIX).contains(&rest.len()) && rest.bytes().all(|b| is_hex(b) || b == b'-')
    })
}

const fn is_hex(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_exact_forms_pass() {
        assert!(is_agent("cb_0123456789abcdef0123456789abcdef"));
        for bad in [
            "",
            "cb_",
            "cb_0123456789ABCDEF0123456789abcdef",
            "cb_0123456789abcdef0123456789abcde",
            "cb_0123456789abcdef0123456789abcdef0",
            "cb_../../../../../../../../../../etc",
        ] {
            assert!(!is_agent(bad), "{bad}");
        }
        assert!(is_block("block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42"));
        assert!(is_block(&format!("block:{}", "a".repeat(64))));
        for bad in [
            "",
            "block:",
            "block:A",
            "block:../x",
            "session:01",
            "block:01\n",
        ] {
            assert!(!is_block(bad), "{bad}");
        }
        assert!(!is_block(&format!("block:{}", "a".repeat(65))));
        assert!(is_session("session:01ab") && is_window("window:01ab") && is_client("client:01ab"));
    }
}
