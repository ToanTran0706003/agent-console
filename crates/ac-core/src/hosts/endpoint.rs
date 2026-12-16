use super::{host_from_row, read_host_row, Host, HostKind, HostService, SshEndpoint, HOST_SELECT};
use crate::{error::ErrorCode, CoreError, Result};
use rusqlite::{params, OptionalExtension};
use std::{net::IpAddr, path::Path};

pub(super) fn same_name(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

pub(super) fn invalid() -> CoreError {
    CoreError::coded(ErrorCode::SshEndpointInvalid, "Check the SSH machine again")
}

pub(crate) fn normalize_endpoint(
    address: &str,
    port: u16,
    user: &str,
) -> Result<(String, u16, String)> {
    if port == 0 || address.chars().chain(user.chars()).any(char::is_control) {
        return Err(invalid());
    }
    let address = address.trim();
    let user = user.trim();
    if !(1..=64).contains(&user.len())
        || user.starts_with(['-', '.'])
        || !user
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-'))
    {
        return Err(invalid());
    }
    let name = if let Some(ip) = address.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        ip.parse::<std::net::Ipv6Addr>()
            .map_err(|_| invalid())?
            .to_string()
    } else if let Ok(ip) = address.parse::<IpAddr>() {
        ip.to_string()
    } else {
        let dns = address.strip_suffix('.').unwrap_or(address);
        if dns.len() > 253
            || dns.bytes().all(|c| c.is_ascii_digit() || c == b'.')
            || dns.split('.').any(|s| {
                !(1..=63).contains(&s.len())
                    || s.starts_with('-')
                    || s.ends_with('-')
                    || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        {
            return Err(invalid());
        }
        dns.to_ascii_lowercase()
    };
    Ok((name, port, user.into()))
}

pub(super) fn ssh_path(path: &Path) -> Result<String> {
    let text = path.to_str().ok_or_else(invalid)?;
    if !path.is_absolute()
        || text.chars().any(char::is_control)
        || text.contains('"')
        || text.contains("${")
        || text.starts_with("\\\\")
        || text.starts_with("//")
        || path
            .components()
            .any(|p| matches!(p, std::path::Component::ParentDir))
    {
        return Err(invalid());
    }
    #[cfg(windows)]
    if text.get(2..).is_none_or(|rest| rest.contains(':')) {
        return Err(invalid());
    }
    Ok(text.replace('\\', "/").replace('%', "%%"))
}

pub(crate) fn validate(host: &Host) -> Result<()> {
    if host.kind != HostKind::Ssh || host.ssh_checked == Some(true) && host.ssh_endpoint.is_none() {
        return Err(invalid());
    }
    if host.ssh_endpoint.is_none() && !host.id.starts_with("ssh:direct:") && !host.ssh_config_route
    {
        return super::exec::plain_name(host.target.as_deref()).map(|_| ());
    }
    if let Some(alias) = host.target.as_deref() {
        super::exec::plain_name(Some(alias)).map_err(|_| invalid())?;
        if host.id.starts_with("ssh:direct:")
            || ((host.ssh_config_route || host.ssh_endpoint.is_some())
                && host.id != format!("ssh:{alias}"))
        {
            return Err(invalid());
        }
    } else if !host
        .id
        .strip_prefix("ssh:direct:")
        .and_then(|id| uuid::Uuid::parse_str(id).ok())
        .is_some_and(|id| id.get_version_num() == 4 && format!("ssh:direct:{id}") == host.id)
    {
        return Err(invalid());
    }
    let Some(ep) = &host.ssh_endpoint else {
        return if host.ssh_config_route && host.target.is_some() {
            Ok(())
        } else {
            Err(invalid())
        };
    };
    if host.ssh_config_route
        || host.ssh_checked != Some(true)
        || ep.key_path.is_some() != host.target.is_none()
        || host.distro.is_some()
        || normalize_endpoint(&ep.address, ep.port, &ep.user)?
            != (ep.address.clone(), ep.port, ep.user.clone())
    {
        return Err(invalid());
    }
    ssh_path(&ep.known_hosts)?;
    if let Some(path) = &ep.key_path {
        ssh_path(path)?;
    }
    Ok(())
}

fn lookup(conn: &rusqlite::Connection, ep: &SshEndpoint) -> Result<Option<Host>> {
    let (address, port, user) = normalize_endpoint(&ep.address, ep.port, &ep.user)?;
    conn.query_row(
        &format!("{HOST_SELECT} WHERE e.address=?1 AND e.port=?2 AND e.user=?3"),
        params![address, port, user],
        read_host_row,
    )
    .optional()?
    .map(|row| host_from_row(conn, row))
    .transpose()
}

impl HostService {
    pub fn find_endpoint(&self, endpoint: &SshEndpoint) -> Result<Option<Host>> {
        lookup(&self.db.conn(), endpoint)
    }

    pub(crate) fn insert_checked(&self, host: &Host) -> Result<Host> {
        validate(host)?;
        let ep = host.ssh_endpoint.as_ref().ok_or_else(invalid)?;
        let mut conn = self.db.conn();
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if let Some(existing) = lookup(&tx, ep)? {
            return Ok(existing);
        }
        let name = host.name.trim();
        if !(1..=80).contains(&name.chars().count()) || host.name.chars().any(char::is_control) {
            return Err(invalid());
        }
        // SQLite NOCASE only folds ASCII. Check under the same write transaction as the insert.
        let taken = || CoreError::coded(ErrorCode::HostAlreadyExists, "Host already exists");
        {
            let mut names = tx.prepare("SELECT name FROM hosts")?;
            for existing in names.query_map([], |row| row.get::<_, String>(0))? {
                if same_name(&existing?, name) {
                    return Err(taken());
                }
            }
        }
        if tx.execute(
            "INSERT INTO hosts(id,kind,name,enabled,target,ssh_requires_endpoint)
             VALUES (?1,'ssh',?2,1,?3,1) ON CONFLICT(id) DO NOTHING",
            params![host.id, name, host.target],
        )? == 0
        {
            return Err(taken());
        }
        tx.execute(
            "INSERT INTO ssh_endpoints(host_id,address,port,user,key_path) VALUES (?1,?2,?3,?4,?5)",
            params![
                host.id,
                ep.address,
                ep.port,
                ep.user,
                ep.key_path.as_deref().and_then(Path::to_str)
            ],
        )?;
        let saved = lookup(&tx, ep)?.ok_or_else(invalid)?;
        tx.commit()?;
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hosts::exec::{host_argv, ssh_forward_argv};
    use crate::testing::temp_dir;
    use std::sync::Arc;

    #[test]
    fn normalized_endpoints_reject_ambiguous_names_and_options() {
        for (input, want) in [
            (" EXAMPLE.test. ", "example.test"),
            ("[2001:0db8::1]", "2001:db8::1"),
            ("127.0.0.1", "127.0.0.1"),
        ] {
            assert_eq!(
                normalize_endpoint(input, 22, " Ab_1 ").unwrap(),
                (want.into(), 22, "Ab_1".into())
            );
        }
        for bad in [
            "",
            "-host",
            "x-",
            "x..",
            "x..y",
            "x:22",
            "::1%2",
            "[127.0.0.1]",
            "999.1.1.1",
            "010.0.0.1",
            "x\n",
            "a b",
            "bad_1",
            &"a".repeat(64),
            &"abc.".repeat(65),
        ] {
            assert!(normalize_endpoint(bad, 22, "u").is_err(), "{bad:?}");
        }
        for bad in ["", "-o", "user@host", "u\t", "a b", ".a", &"u".repeat(65)] {
            assert!(normalize_endpoint("host", 22, bad).is_err());
        }
        assert!(normalize_endpoint("host", 0, "u").is_err());
    }

    fn fixture(dir: &Path) -> Host {
        let mut host = crate::hosts::exec::rows::ssh("fixture");
        host.id = format!("ssh:direct:{}", uuid::Uuid::new_v4());
        host.target = None;
        host.ssh_checked = Some(true);
        host.ssh_endpoint = Some(SshEndpoint {
            address: "host.test".into(),
            port: 22,
            user: "Dev".into(),
            key_path: Some(dir.join("key 100% 字")),
            known_hosts: dir.join("ssh").join("known_hosts"),
        });
        host
    }

    #[test]
    fn bughunt_checked_host_names_preserve_case_insensitive_uniqueness() {
        let dir = temp_dir();
        let svc = HostService::new(Arc::new(
            crate::db::Db::open(&dir.path().join("fixture.db")).unwrap(),
        ));
        let mut first = fixture(dir.path());
        first.name = "Máy".into();
        svc.insert_checked(&first).unwrap();
        let mut other = fixture(dir.path());
        other.name = "MÁY".into();
        other.ssh_endpoint.as_mut().unwrap().port = 2222;
        assert!(svc.insert_checked(&other).is_err());
    }

    #[test]
    fn checked_insert_is_atomic_and_deduplicates_across_modes() {
        let dir = temp_dir();
        let svc = HostService::new(Arc::new(
            crate::db::Db::open(&dir.path().join("fixture.db")).unwrap(),
        ));
        let direct = fixture(dir.path());
        let mut alias = direct.clone();
        alias.id = "ssh:simple".into();
        alias.name = "simple".into();
        alias.target = Some("simple".into());
        alias.ssh_endpoint.as_mut().unwrap().key_path = None;
        let winners = std::thread::scope(|scope| {
            let a = scope.spawn(|| svc.insert_checked(&direct).unwrap());
            let b = scope.spawn(|| svc.insert_checked(&alias).unwrap());
            [a.join().unwrap(), b.join().unwrap()]
        });
        assert_eq!(winners[0], winners[1]);
        assert_eq!(svc.list().unwrap().len(), 1);
        assert_eq!(
            svc.find_endpoint(alias.ssh_endpoint.as_ref().unwrap())
                .unwrap(),
            Some(winners[0].clone())
        );
        let mut other = fixture(dir.path());
        other.name = winners[0].name.clone();
        other.ssh_endpoint.as_mut().unwrap().user = "dev".into();
        assert!(svc.insert_checked(&other).is_err());
        other.name = "second".into();
        assert_eq!(svc.insert_checked(&other).unwrap(), other);
        svc.remove(&winners[0].id).unwrap();
        assert_eq!(svc.insert_checked(&direct).unwrap(), direct);
        for mut bad in [direct, alias] {
            bad.ssh_config_route = true;
            assert!(svc.insert_checked(&bad).is_err());
            assert!(host_argv(&bad, None, "true", &[]).is_err());
        }
    }

    #[test]
    fn pinned_transport_only_uses_the_matching_key_type() {
        let dir = temp_dir();
        let host = fixture(dir.path());
        let file = &host.ssh_endpoint.as_ref().unwrap().known_hosts;
        std::fs::create_dir(file.parent().unwrap()).unwrap();
        for invalid in [
            "",
            "other ssh-ed25519 AAAA\n",
            "host.test ssh-dss AAAA\n",
            "host.test ssh-rsa !!!\n",
        ] {
            std::fs::write(file, invalid).unwrap();
            assert!(host_argv(&host, None, "true", &[]).is_err());
            assert!(ssh_forward_argv(&host, 8000, 80).is_err());
        }
        std::fs::write(file,"host.test ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n").unwrap();
        let (_, args) = host_argv(&host, None, "true", &[]).unwrap();
        for expected in [
            "IdentitiesOnly=yes",
            "PreferredAuthentications=publickey",
            "GlobalKnownHostsFile=none",
            "VerifyHostKeyDNS=no",
            "UpdateHostKeys=no",
            "HostKeyAlgorithms=ssh-ed25519",
            "BatchMode=yes",
            "ConnectTimeout=8",
            "ServerAliveInterval=10",
            "ControlPath=none",
        ] {
            assert!(args.iter().any(|a| a == expected), "{expected}");
        }
        assert!(args
            .iter()
            .any(|a| a.to_string_lossy().contains("key 100%% 字")));
    }
}
