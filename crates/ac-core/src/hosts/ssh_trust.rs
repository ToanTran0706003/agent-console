use super::{endpoint::normalize_endpoint, sshkey::open_checked};
use crate::model::{SshEndpoint, SshProblem};
use std::{
    io::{Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use SshProblem::{Changed, TrustFailed};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Candidate {
    pub algorithm: String,
    pub blob: String,
    pub fingerprint: String,
}
static LOCK: Mutex<()> = Mutex::new(());

pub(super) fn token(ep: &SshEndpoint) -> String {
    if ep.port == 22 {
        ep.address.clone()
    } else {
        format!("[{}]:{}", ep.address, ep.port)
    }
}
pub(super) fn rank(kind: &str) -> Option<usize> {
    [
        "ssh-ed25519",
        "ecdsa-sha2-nistp256",
        "ecdsa-sha2-nistp384",
        "ecdsa-sha2-nistp521",
        "ssh-rsa",
    ]
    .iter()
    .position(|a| *a == kind)
}
fn valid_token(name: &str) -> bool {
    let (address, port) = if let Some(rest) = name.strip_prefix('[') {
        let Some((address, port)) = rest.split_once("]:") else {
            return false;
        };
        let Ok(port) = port.parse::<u16>() else {
            return false;
        };
        if port == 22 {
            return false;
        }
        (address, port)
    } else {
        (name, 22)
    };
    normalize_endpoint(address, port, "u").is_ok_and(|(a, _, _)| a == address)
}
pub(super) fn valid_blob(kind: &str, blob: &str) -> bool {
    if rank(kind).is_none() || blob.len() > 16384 || !blob.len().is_multiple_of(4) {
        return false;
    }
    let mut data = Vec::new();
    let mut bits = 0u32;
    let mut count = 0;
    for c in blob.trim_end_matches('=').bytes() {
        let n = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return false,
        };
        bits = (bits << 6) | u32::from(n);
        count += 6;
        if count >= 8 {
            count -= 8;
            data.push((bits >> count) as u8)
        }
    }
    if count >= 6 || (bits & ((1 << count) - 1)) != 0 || blob.len() != data.len().div_ceil(3) * 4 {
        return false;
    }
    fn field<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
        let size = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        let (value, remaining) = bytes.get(4..)?.split_at_checked(size)?;
        *bytes = remaining;
        Some(value)
    }
    let mut bytes = data.as_slice();
    if field(&mut bytes) != Some(kind.as_bytes()) {
        return false;
    }
    let valid = match kind {
        "ssh-ed25519" => field(&mut bytes).is_some_and(|v| v.len() == 32),
        "ssh-rsa" => {
            field(&mut bytes).is_some_and(|v| !v.is_empty() && v.len() <= 8)
                && field(&mut bytes).is_some_and(|v| v.len() >= 128)
        }
        _ => {
            let Some(curve) = kind.strip_prefix("ecdsa-sha2-") else {
                return false;
            };
            let len = match curve {
                "nistp256" => 65,
                "nistp384" => 97,
                "nistp521" => 133,
                _ => return false,
            };
            field(&mut bytes) == Some(curve.as_bytes())
                && field(&mut bytes).is_some_and(|v| v.len() == len && v[0] == 4)
        }
    };
    valid && bytes.is_empty()
}
fn read(path: &Path) -> Result<String, SshProblem> {
    if !path.try_exists().map_err(|_| TrustFailed)? {
        if std::fs::symlink_metadata(path).is_ok() {
            return Err(TrustFailed);
        }
        return Ok(String::new());
    }
    let file = open_checked(path, false).map_err(|_| TrustFailed)?;
    let mut text = String::new();
    file.take(65537)
        .read_to_string(&mut text)
        .map_err(|_| TrustFailed)?;
    if text.len() > 65536 {
        return Err(TrustFailed);
    }
    Ok(text)
}
fn compare<'a>(
    text: &str,
    ep: &SshEndpoint,
    keys: &'a [Candidate],
) -> Result<Option<&'a Candidate>, SshProblem> {
    let target = token(ep);
    let mut found = None;
    let mut names = std::collections::HashSet::new();
    for line in text.lines() {
        let mut fields = line.split_ascii_whitespace();
        let (Some(name), Some(kind), Some(blob), None) =
            (fields.next(), fields.next(), fields.next(), fields.next())
        else {
            return Err(TrustFailed);
        };
        if !valid_token(name) || !valid_blob(kind, blob) || !names.insert(name) {
            return Err(TrustFailed);
        }
        if name == target {
            found = Some(
                keys.iter()
                    .find(|k| k.algorithm == kind && k.blob == blob)
                    .ok_or(Changed)?,
            );
        }
    }
    Ok(found)
}

fn parent(path: &Path, create: bool) -> Result<Option<std::fs::File>, SshProblem> {
    let dir = path.parent().ok_or(TrustFailed)?;
    if !dir.try_exists().map_err(|_| TrustFailed)? {
        if std::fs::symlink_metadata(dir).is_ok() {
            return Err(TrustFailed);
        }
        if !create {
            return Ok(None);
        }
        std::fs::create_dir(dir).map_err(|_| TrustFailed)?;
    }
    open_checked(dir, true).map(Some).map_err(|_| TrustFailed)
}

pub(super) fn compare_host_key(
    ep: &SshEndpoint,
    keys: &[Candidate],
) -> Result<Option<Candidate>, SshProblem> {
    let _lock = LOCK.lock().map_err(|_| TrustFailed)?;
    let Some(_dir) = parent(&ep.known_hosts, false)? else {
        return Ok(None);
    };
    compare(&read(&ep.known_hosts)?, ep, keys).map(|v| v.cloned())
}
pub(super) fn pin_host_key(
    ep: &SshEndpoint,
    key: &Candidate,
    cancel: &AtomicBool,
) -> Result<(), SshProblem> {
    let _lock = LOCK.lock().map_err(|_| TrustFailed)?;
    if cancel.load(Ordering::Acquire) {
        return Err(SshProblem::Stale);
    }
    if !valid_blob(&key.algorithm, &key.blob) {
        return Err(TrustFailed);
    }
    let path = &ep.known_hosts;
    let _dir = parent(path, true)?;
    let mut text = read(path)?;
    if compare(&text, ep, std::slice::from_ref(key))?.is_some() {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n')
    }
    text.push_str(&format!("{} {} {}\n", token(ep), key.algorithm, key.blob));
    if text.len() > 65536 {
        return Err(TrustFailed);
    }
    let tmp = path.with_file_name(format!(".pin-{}", uuid::Uuid::new_v4()));
    let mut file = std::fs::File::create_new(&tmp).map_err(|_| TrustFailed)?;
    let result = (|| {
        file.write_all(text.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|_| TrustFailed)?;
        drop(file);
        if cancel.load(Ordering::Acquire) {
            return Err(SshProblem::Stale);
        }
        std::fs::rename(&tmp, path).map_err(|_| TrustFailed)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pins_are_shared_across_users_and_never_downgrade() {
        let dir = crate::testing::temp_dir();
        let mut ep = SshEndpoint {
            address: "test.invalid".into(),
            port: 2222,
            user: "one".into(),
            key_path: None,
            known_hosts: dir.path().join("ssh/known_hosts"),
        };
        let key = Candidate {
            algorithm: "ssh-ed25519".into(),
            blob: "AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into(),
            fingerprint: "fixture".into(),
        };
        let cancel = AtomicBool::new(true);
        assert_eq!(pin_host_key(&ep, &key, &cancel), Err(SshProblem::Stale));
        assert!(!ep.known_hosts.exists());
        cancel.store(false, Ordering::Release);
        std::thread::scope(|scope| {
            for _ in 0..2 {
                scope.spawn(|| pin_host_key(&ep, &key, &cancel).unwrap());
            }
        });
        ep.user = "two".into();
        let other = Candidate {
            algorithm: "ssh-rsa".into(),
            ..key.clone()
        };
        assert_eq!(
            compare_host_key(&ep, &[other.clone(), key.clone()]),
            Ok(Some(key.clone()))
        );
        assert_eq!(compare_host_key(&ep, &[other]), Err(Changed));
        let mut changed = key.clone();
        changed.blob.pop();
        changed.blob.push('B');
        assert_eq!(pin_host_key(&ep, &changed, &cancel), Err(Changed));
        assert_eq!(read(&ep.known_hosts).unwrap().lines().count(), 1);
        ep.port = 22;
        pin_host_key(&ep, &key, &cancel).unwrap();
        assert_eq!(read(&ep.known_hosts).unwrap().lines().count(), 2);
        std::fs::write(&ep.known_hosts, "broken").unwrap();
        assert_eq!(compare_host_key(&ep, &[key]), Err(TrustFailed));
    }
}
