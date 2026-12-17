/// Filters out identifier-like names (e.g. hex strings such as `0102000000`)
/// that some devices advertise instead of a friendly name.
pub fn is_probably_identifier(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let len = trimmed.chars().count();

    // Only hex digits and long enough to be an ID.
    if len >= 8 && trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return true;
    }

    // No alphabetic characters at all: likely a code, not a friendly name.
    len >= 6 && !trimmed.chars().any(|c| c.is_alphabetic())
}

#[cfg(test)]
mod tests {
    use super::is_probably_identifier;

    #[test]
    fn rejects_identifiers() {
        assert!(is_probably_identifier(""));
        assert!(is_probably_identifier("   "));
        assert!(is_probably_identifier("0102000000"));
        assert!(is_probably_identifier("DEADBEEF"));
        assert!(is_probably_identifier("12-34-56"));
    }

    #[test]
    fn accepts_friendly_names() {
        assert!(!is_probably_identifier("Mihai's iPhone"));
        assert!(!is_probably_identifier("Pixel 8"));
        assert!(!is_probably_identifier("abc"));
        assert!(!is_probably_identifier("12345"));
    }
}
