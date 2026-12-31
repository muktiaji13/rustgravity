use subtle::ConstantTimeEq;

/// Verify bearer token using constant-time byte comparison.
pub fn verify_bearer_token(expected: &[u8], provided: &str) -> bool {
    if expected.is_empty() {
        return false;
    }
    let got = provided.as_bytes();
    if expected.len() != got.len() {
        return false;
    }
    bool::from(expected.ct_eq(got))
}

/// Extract token from `Authorization: Bearer <token>` header case-insensitively.
pub fn extract_bearer_token(auth_header: Option<&str>) -> Option<&str> {
    let raw = auth_header?.trim();
    let (scheme, token) = raw.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let trimmed = token.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_verify_bearer_token_constant_time() {
        let secret = b"0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert!(verify_bearer_token(
            secret,
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        ));
        assert!(!verify_bearer_token(
            secret,
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdee"
        ));
        assert!(!verify_bearer_token(secret, "012345"));
        assert!(!verify_bearer_token(secret, ""));
        assert!(!verify_bearer_token(b"", ""));
        assert_eq!(extract_bearer_token(Some("Bearer abc123")), Some("abc123"));
        assert_eq!(extract_bearer_token(Some("bearer abc123")), Some("abc123"));
        assert_eq!(extract_bearer_token(Some("Basic abc123")), None);
        assert_eq!(extract_bearer_token(None), None);
    }
}
