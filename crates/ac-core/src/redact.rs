use std::borrow::Cow;

fn redact(text: &str) -> Cow<'_, str> {
    Cow::Borrowed(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_masks_known_secret_shapes() {
        let cases = [
            (
                "Authorization: Bearer 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\nexit 128",
                "Authorization: Bearer [redacted]\nexit 128",
            ),
            (
                "keys: sk-ant-abcdefghijklmnopqrst, sk-proj-abcdefghijklmnopqrst, sk-abcdefghijklmnopqrst",
                "keys: [redacted], [redacted], [redacted]",
            ),
            (
                "keys: ghp_fixture0123456789, gho_fixture0123456789, github_pat_fixture0123456789, glpat-fixture0123456789",
                "keys: [redacted], [redacted], [redacted], [redacted]",
            ),
            ("AWS key AKIA0000000000000000.", "AWS key [redacted]."),
            (
                "before\r\n-----BEGIN RSA PRIVATE KEY-----\r\nfixture material\r\n-----END RSA PRIVATE KEY-----\r\nafter",
                "before\r\n[redacted]\r\nafter",
            ),
            (
                "fatal: could not read https://user:pass@host/repo.git (exit 128)",
                "fatal: could not read https://[redacted]@host/repo.git (exit 128)",
            ),
            (
                r#"Token=fixture PASSWORD: "two words" api_key='a,b' "secret":"escaped\"quote" exit=1"#,
                r#"Token=[redacted] PASSWORD: "[redacted]" api_key='[redacted]' "secret":"[redacted]" exit=1"#,
            ),
        ];
        for (index, (input, expected)) in cases.into_iter().enumerate() {
            assert!(
                redact(input) == expected,
                "fixture {index} must mask the secret and keep its surroundings",
            );
            assert!(redact(expected) == expected, "fixture {index} remasked");
        }

        let ordinary = "fatal: not a git repository\r\n\
                        commit 0123456789abcdef0123456789abcdef01234567\r\n\
                        C:\\work\\session\\src\\main.rs:17\r\n\
                        https://host/repo.git, sk-short, AKIA0000, -----BEGIN CERTIFICATE-----";
        assert!(matches!(redact(ordinary), Cow::Borrowed(text) if text == ordinary));
    }
}
