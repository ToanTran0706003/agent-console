use super::{
    endpoint::normalize_endpoint,
    gate::{HostGate, Priority},
    home_dir, parse_ssh_config, ssh_config_path, ssh_identity, SSH_CONFIG_LIMIT,
};
use crate::{
    model::{Host, SshConfigHost, SshConfigRoute},
    Core, Result,
};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Default)]
struct Config {
    aliases: Vec<String>,
    root: HashSet<String>,
    seen: HashSet<PathBuf>,
    blocked: Option<SshConfigRoute>,
}

fn expand(home: &Path, value: &str) -> PathBuf {
    value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
        .map_or_else(|| PathBuf::from(value), |s| home.join(s))
}

fn include_paths(home: &Path, base: &Path, value: &str) -> Option<Vec<PathBuf>> {
    if value.contains(['%', '$', '[', ']']) || value.starts_with('~') && !value.starts_with("~/") {
        return None;
    }
    let path = base.join(expand(home, value));
    let parent = path.parent()?;
    if parent.to_str()?.contains(['*', '?']) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    if !name.contains(['*', '?']) {
        return Some(vec![path]);
    }
    let pattern = regex::escape(name).replace(r"\*", ".*").replace(r"\?", ".");
    let re = regex::Regex::new(&format!("(?i)^{pattern}$")).ok()?;
    let mut files = Vec::new();
    for entry in fs::read_dir(parent).ok()? {
        let entry = entry.ok()?;
        if re.is_match(entry.file_name().to_str()?) {
            files.push(entry.path());
            if files.len() > 256 {
                return None;
            }
        }
    }
    files.sort();
    Some(files)
}

impl Config {
    fn visit(&mut self, home: &Path, base: &Path, path: &Path, depth: usize) -> Option<()> {
        if depth > 16 || self.seen.len() >= 256 {
            return None;
        }
        let canonical = path.canonicalize().ok()?;
        if !self.seen.insert(canonical) {
            return Some(());
        }
        if !path.is_file() {
            return None;
        }
        let mut text = String::new();
        fs::File::open(path)
            .ok()?
            .take(SSH_CONFIG_LIMIT + 1)
            .read_to_string(&mut text)
            .ok()?;
        if text.len() as u64 > SSH_CONFIG_LIMIT || text.contains('\0') {
            return None;
        }
        for alias in parse_ssh_config(&text) {
            if depth == 0 {
                self.root.insert(alias.clone());
            }
            if !self.aliases.contains(&alias) {
                self.aliases.push(alias)
            }
        }
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim_start();
            let (key, args) = line.split_at(line.find([' ', '\t', '=']).unwrap_or(line.len()));
            let args = args.trim_start_matches([' ', '\t', '=']);
            if key.eq_ignore_ascii_case("match")
                && args
                    .split_ascii_whitespace()
                    .take_while(|t| !t.starts_with('#'))
                    .any(|t| {
                        t.trim_matches(['!', '"', '\''])
                            .eq_ignore_ascii_case("exec")
                    })
            {
                self.blocked = Some(SshConfigRoute::Exec);
            }
            if !key.eq_ignore_ascii_case("include") {
                continue;
            }
            let mut quoted = false;
            let mut value = String::new();
            for c in args.chars().chain([' ']) {
                if c == '"' {
                    quoted = !quoted;
                    continue;
                }
                if !quoted && c == '#' && value.is_empty() {
                    break;
                }
                if !quoted && c.is_ascii_whitespace() {
                    if value.is_empty() {
                        continue;
                    }
                    for file in include_paths(home, base, &value)? {
                        self.visit(home, base, &file, depth + 1)?;
                    }
                    value.clear();
                } else {
                    value.push(c);
                }
            }
            if quoted || args.contains(['\'', '\\']) {
                return None;
            }
        }
        Some(())
    }
}

fn resolve(home: &Path, root: bool, row: &mut SshConfigHost, text: &str, hosts: &[Host]) {
    let mut address = "";
    let mut user = "";
    let mut port = 0;
    let mut proxy = false;
    for line in text.lines() {
        let Some((key, value)) = line.split_once(' ') else {
            continue;
        };
        let value = value.trim();
        match key {
            "hostname" => address = value,
            "user" => user = value,
            "port" => port = value.parse().unwrap_or(0),
            "proxyjump" | "proxycommand" if !value.eq_ignore_ascii_case("none") => proxy = true,
            "identityfile" if row.key_path.is_none() && value != "none" => {
                let path = expand(home, value);
                if path.is_absolute() && path.is_file() {
                    row.key_path = Some(path.to_string_lossy().into_owned())
                }
            }
            _ => {}
        }
    }
    if proxy {
        row.route = if root {
            SshConfigRoute::Configured
        } else {
            SshConfigRoute::IncludedProxy
        }
    }
    let Ok((address, port, user)) = normalize_endpoint(address, port, user) else {
        return;
    };
    row.added = hosts
        .iter()
        .filter_map(|h| h.ssh_endpoint.as_ref())
        .any(|e| e.address == address && e.port == port && e.user == user);
    row.address = Some(address);
    row.port = Some(port);
    row.user = Some(user);
    if !proxy {
        row.route = SshConfigRoute::Direct
    }
}

fn discover(
    home: &Path,
    hosts: &[Host],
    query: impl FnMut(&Path, &str) -> Option<String>,
) -> Vec<SshConfigHost> {
    let path = ssh_config_path(home);
    let mut config = Config::default();
    if config.visit(home, &home.join(".ssh"), &path, 0).is_none() {
        config.blocked.get_or_insert(SshConfigRoute::Unresolved);
    }
    resolve_hosts(home, hosts, config, query)
}

fn resolve_hosts(
    home: &Path,
    hosts: &[Host],
    config: Config,
    mut query: impl FnMut(&Path, &str) -> Option<String>,
) -> Vec<SshConfigHost> {
    let path = ssh_config_path(home);
    config
        .aliases
        .into_iter()
        .filter(|alias| super::valid_target(alias))
        .map(|alias| {
            let mut row = SshConfigHost {
                alias,
                address: None,
                user: None,
                port: None,
                key_path: None,
                added: false,
                route: config.blocked.unwrap_or(SshConfigRoute::Unresolved),
            };
            if config.blocked.is_none() {
                if let Some(text) = query(&path, &row.alias) {
                    resolve(
                        home,
                        config.root.contains(&row.alias),
                        &mut row,
                        &text,
                        hosts,
                    );
                }
            }
            row
        })
        .collect()
}

impl Core {
    pub fn ssh_config_hosts(&self) -> Result<Vec<SshConfigHost>> {
        if cfg!(any(test, feature = "testing")) {
            return Ok(Vec::new());
        }
        let Some(home) = home_dir() else {
            return Ok(Vec::new());
        };
        let hosts = self.hosts.list()?;
        Ok(discover(&home, &hosts, |path, alias| {
            let mut cmd = ssh_identity::tool("ssh.exe").ok()?;
            cmd.args([
                "-G",
                "-o",
                "BatchMode=yes",
                "-o",
                "CanonicalizeHostname=no",
                "-F",
            ])
            .arg(path)
            .arg(alias);
            let out = HostGate::global()
                .run("local", Priority::User, None, cmd, Duration::from_secs(5))
                .ok()??;
            out.success.then_some(out.stdout)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_scan_rejects_unsafe_aliases_before_resolution() {
        let config = Config {
            aliases: [
                "-V",
                "-oProxyCommand=bad",
                "a b",
                "a\tb",
                "a\u{7}b",
                "ok-box",
            ]
            .map(String::from)
            .to_vec(),
            ..Default::default()
        };
        let mut queried = Vec::new();
        let rows = resolve_hosts(Path::new("."), &[], config, |_, alias| {
            queried.push(alias.to_owned());
            None
        });
        assert_eq!(queried, ["ok-box"]);
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn account_scan_reads_includes_once_and_skips_patterns() {
        let dir = crate::testing::temp_dir();
        let home = dir.path();
        assert!(discover(home, &[], |_, _| panic!()).is_empty());
        let parts = home.join(".ssh/parts");
        fs::create_dir_all(&parts).unwrap();
        fs::write(
            ssh_config_path(home),
            "Host plain *.invalid !excluded\nInclude parts/*.conf\n",
        )
        .unwrap();
        let file = parts.join("one.conf");
        fs::write(&file, "Host included * !bad\nInclude config\n").unwrap();
        fs::write(home.join("key"), "").unwrap();
        let mut saved = crate::hosts::exec::rows::ssh("saved");
        saved.ssh_endpoint = Some(crate::model::SshEndpoint {
            address: "box.test".into(),
            port: 2222,
            user: "dev".into(),
            key_path: None,
            known_hosts: PathBuf::new(),
        });
        let rows = discover(home, &[saved], |_, name| {
            (name=="included").then(||"hostname box.test\nuser dev\nport 2222\nidentityfile ~/missing\nidentityfile ~/key\n".into())
        });
        assert_eq!(
            rows.iter().map(|r| r.alias.as_str()).collect::<Vec<_>>(),
            ["plain", "included"]
        );
        assert_eq!(rows[0].route, SshConfigRoute::Unresolved);
        assert_eq!(rows[1].port, Some(2222));
        assert!(rows[1].added);
        assert_eq!(rows[1].key_path.as_deref(), home.join("key").to_str());
        let rows = discover(home, &[], |_, _| Some("proxyjump via\n".into()));
        assert_eq!(rows[0].route, SshConfigRoute::Configured);
        assert_eq!(rows[1].route, SshConfigRoute::IncludedProxy);
        fs::write(file, "Host included\nMaTcH !ExEc x\n").unwrap();
        let rows = discover(home, &[], |_, _| panic!("unsafe config was executed"));
        assert_eq!(rows.len(), 2);
        assert!(rows
            .iter()
            .all(|r| r.route == SshConfigRoute::Exec && r.address.is_none()));
    }
}
