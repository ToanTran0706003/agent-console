use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct NetworkSettings {
    pub proxy_url: Option<String>,
    pub proxy_bypass: Option<String>,
}

impl NetworkSettings {
    pub fn validate(&self) -> crate::Result<()> {
        for value in [&self.proxy_url, &self.proxy_bypass].into_iter().flatten() {
            if value.chars().count() > 4096 {
                return Err(crate::CoreError::Invalid(
                    "network proxy values must be <= 4096 characters".into(),
                ));
            }
        }
        if self
            .proxy_url
            .as_deref()
            .is_some_and(|url| !valid_proxy(url))
        {
            return Err(crate::CoreError::Invalid(
                "network.proxy_url must use http, https, socks, socks4, socks5 or socks5h://host[:port] (optional trailing /; no credentials, path, query or fragment)".into(),
            ));
        }
        Ok(())
    }
}

/// Proxy endpoints have an authority only; no credentials, path, query or fragment.
fn valid_proxy(url: &str) -> bool {
    let Some((scheme, authority)) = url.split_once("://") else {
        return false;
    };
    if !["http", "https", "socks", "socks4", "socks5", "socks5h"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s))
    {
        return false;
    }
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    let port = |suffix: &str| {
        suffix.is_empty()
            || suffix.strip_prefix(':').is_some_and(|p| {
                !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok()
            })
    };
    if let Some(ipv6) = authority.strip_prefix('[') {
        return ipv6
            .split_once(']')
            .is_some_and(|(ip, suffix)| ip.parse::<std::net::Ipv6Addr>().is_ok() && port(suffix));
    }
    let (host, suffix) = authority
        .find(':')
        .map(|at| authority.split_at(at))
        .unwrap_or((authority, ""));
    if !port(suffix) || host.is_empty() {
        return false;
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return host.parse::<std::net::Ipv4Addr>().is_ok();
    }
    host.trim_end_matches('.').split('.').all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // S-SE-3
    #[test]
    fn network_defaults_and_serde_contract() {
        let defaults: NetworkSettings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(defaults, NetworkSettings::default());
        assert_eq!(
            serde_json::to_value(&defaults).unwrap(),
            json!({"proxy_url":null,"proxy_bypass":null})
        );
        let value =
            json!({"proxy_url":"socks5://localhost:1080","proxy_bypass":"localhost,127.0.0.1"});
        let settings: NetworkSettings = serde_json::from_value(value.clone()).unwrap();
        settings.validate().unwrap();
        assert_eq!(serde_json::to_value(settings).unwrap(), value);
    }

    // S-SE-3
    #[test]
    fn proxy_schemes_and_authority_table() {
        for scheme in [
            "http", "https", "socks", "socks4", "socks5", "socks5h", "SOCKS5H",
        ] {
            for endpoint in [
                "localhost",
                "proxy.example:8080",
                "127.0.0.1:1080",
                "[::1]:1080",
            ] {
                for trailing in ["", "/"] {
                    let url = format!("{scheme}://{endpoint}{trailing}");
                    assert!(valid_proxy(&url), "rejected {url}");
                }
            }
            for endpoint in [
                "user@host",
                "user:secret@host",
                "host/path",
                "host//",
                "host?x",
                "host/?x",
                "host#x",
                "host/#x",
                "[::1]/path",
                "host:65536/",
            ] {
                let url = format!("{scheme}://{endpoint}");
                assert!(!valid_proxy(&url), "accepted {url}");
            }
        }
        for url in ["ftp://host/", "socks6://host", "http:///", "http://host/ "] {
            assert!(!valid_proxy(url), "accepted {url}");
        }
        let error = NetworkSettings {
            proxy_url: Some("ftp://host".into()),
            ..Default::default()
        }
        .validate()
        .unwrap_err()
        .to_string();
        for scheme in ["http", "https", "socks", "socks4", "socks5", "socks5h"] {
            assert!(error.contains(scheme), "missing {scheme} in error");
        }
    }

    // S-SE-3
    #[test]
    fn network_validate_url_and_lengths() {
        for url in [
            "http://localhost",
            "https://proxy.example:443",
            "socks5://127.0.0.1:1080",
            "http://[::1]:8080",
        ] {
            let settings: NetworkSettings =
                serde_json::from_value(json!({"proxy_url":url})).unwrap();
            assert!(settings.validate().is_ok(), "rejected {url}");
        }
        for url in [
            "",
            "localhost:80",
            "ftp://localhost",
            "http://",
            "http://:80",
            "http://host:abc",
            "http://host:65536",
            "http://host:",
            "http://host/path",
            "http://host?x",
            "http://host#x",
            "http://a b",
            "http://-host",
            "http://[bad]",
            "http://host:1:2",
        ] {
            let settings: NetworkSettings =
                serde_json::from_value(json!({"proxy_url":url})).unwrap();
            assert!(settings.validate().is_err(), "accepted {url}");
        }
        for key in ["proxy_url", "proxy_bypass"] {
            let settings: NetworkSettings =
                serde_json::from_value(json!({key:"a".repeat(4097)})).unwrap();
            assert!(settings.validate().is_err(), "accepted oversized {key}");
        }
        let settings: NetworkSettings =
            serde_json::from_value(json!({"proxy_bypass":"ế".repeat(4096)})).unwrap();
        settings.validate().unwrap();
    }
}
