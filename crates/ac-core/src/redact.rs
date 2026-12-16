use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

static RULES: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
    [
        (
            r"(?s)-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----.*?-----END (?:[A-Z0-9]+ )*PRIVATE KEY-----",
            "[redacted]",
        ),
        (
            r"(?i)(\b(?:Proxy-)?Authorization[ \t]*:[ \t]*(?:Basic|Bearer)[ \t]+)[a-z0-9._~+/-]+=*",
            "${1}[redacted]",
        ),
        (
            r#"(?i)(\b[a-z][a-z0-9+.-]*://)[^/?#@\s"'<>]+@"#,
            "${1}[redacted]@",
        ),
        (
            concat!(
                r#"(\b[A-Za-z0-9_-]*(?i:token|password|passwd|secret|api[_-]?key)["']?[ \t]*[=:][ \t]*)"#,
                r#"(?:(")(?:[^"\\\r\n]|\\.)*(")|(')(?:[^'\\\r\n]|\\.)*(')|\[redacted\]|[^\s"',;&<>\])}]+)"#,
            ),
            "${1}${2}${4}[redacted]${3}${5}",
        ),
        (
            r"\b(?:sk-[A-Za-z0-9_-]{20,}|(?:ghp_|gho_|github_pat_|glpat-)[A-Za-z0-9_-]+|AKIA[A-Z0-9]{16}\b)",
            "[redacted]",
        ),
    ]
    .map(|(pattern, replacement)| (Regex::new(pattern).expect("valid redaction rule"), replacement))
});

pub(crate) fn redact(text: &str) -> Cow<'_, str> {
    let mut masked = Cow::Borrowed(text);
    for (rule, replacement) in RULES.iter() {
        if let Cow::Owned(next) = rule.replace_all(&masked, *replacement) {
            masked = Cow::Owned(next);
        }
    }
    masked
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
                "Authorization: Basic dGVzdDpwdw==",
                "Authorization: Basic [redacted]",
            ),
            (
                "proxy-authorization:\tBASIC dGVzdDpwdw==\nProxy-Authorization: Bearer fixture-token",
                "proxy-authorization:\tBASIC [redacted]\nProxy-Authorization: Bearer [redacted]",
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
            (
                "access_token=one refresh_token=two id_token=three client_secret=four GITHUB_TOKEN=five",
                "access_token=[redacted] refresh_token=[redacted] id_token=[redacted] client_secret=[redacted] GITHUB_TOKEN=[redacted]",
            ),
            (
                "ANTHROPIC_API_KEY=six OPENAI_API_KEY=seven apikey=eight x-api-key: nine passwd=ten",
                "ANTHROPIC_API_KEY=[redacted] OPENAI_API_KEY=[redacted] apikey=[redacted] x-api-key: [redacted] passwd=[redacted]",
            ),
        ];
        let mut unmasked = Vec::new();
        for (index, (input, expected)) in cases.into_iter().enumerate() {
            if redact(input) != expected {
                unmasked.push(index);
            }
            assert!(redact(expected) == expected, "fixture {index} remasked");
        }
        assert!(
            unmasked.is_empty(),
            "fixtures {unmasked:?} must mask the secret and keep their surroundings",
        );

        let ordinary = "fatal: not a git repository\r\n\
                        commit 0123456789abcdef0123456789abcdef01234567\r\n\
                        C:\\work\\session\\src\\main.rs:17\r\n\
                        https://host/repo.git, sk-short, AKIA0000, -----BEGIN CERTIFICATE-----\r\n\
                        token_count=3 access_token_count=4 secretary=ordinary";
        assert!(matches!(redact(ordinary), Cow::Borrowed(text) if text == ordinary));
    }
}
