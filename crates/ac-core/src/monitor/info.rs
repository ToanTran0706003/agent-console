//! Local host facts and pure parsers (S-VM-5).
use super::{DockerContainer, DockerInfo, HostInfo, Virt, WslConfig};

/// BIOS takes precedence: VBS advertises Microsoft Hv even on a physical PC.
pub fn classify_virt(
    hypervisor: Option<&str>,
    manufacturer: Option<&str>,
    product: Option<&str>,
) -> Virt {
    let maker = manufacturer.unwrap_or_default().trim().to_ascii_lowercase();
    let product = product.unwrap_or_default().trim().to_ascii_lowercase();
    let bios = format!("{maker} {product}");
    if maker == "microsoft corporation" && product == "virtual machine" {
        return Virt::HyperV;
    }
    if bios.contains("vmware") {
        return Virt::Vmware;
    }
    if bios.contains("innotek") || bios.contains("virtualbox") {
        return Virt::VirtualBox;
    }
    if ["qemu", "kvm", "red hat"].iter().any(|s| bios.contains(s)) {
        return Virt::KvmQemu;
    }
    if !maker.is_empty() || !product.is_empty() {
        return Virt::BareMetal;
    }
    match hypervisor.map(str::trim) {
        None => Virt::BareMetal,
        Some("Microsoft Hv") => Virt::HyperV,
        Some("VMwareVMware") => Virt::Vmware,
        Some("VBoxVBoxVBox") => Virt::VirtualBox,
        Some(v) if v.starts_with("KVMKVMKVM") => Virt::KvmQemu,
        Some(_) => Virt::Unknown,
    }
}

/// Only the wsl2 section is meaningful; malformed values clear that key.
pub fn parse_wslconfig(text: &str) -> WslConfig {
    let mut config = WslConfig::default();
    let mut wsl2 = false;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.split(['#', ';']).next().unwrap_or_default().trim();
        if line.starts_with('[') {
            wsl2 = line
                .strip_prefix('[')
                .and_then(|s| s.strip_suffix(']'))
                .is_some_and(|s| s.trim().eq_ignore_ascii_case("wsl2"));
            continue;
        }
        if !wsl2 {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "memory" => config.memory_mb = memory_mb(value),
            "swap" => config.swap_mb = memory_mb(value),
            "processors" => config.processors = value.parse().ok().filter(|n| *n > 0),
            "networkingmode" => {
                config.networking_mode = (!value.is_empty()).then(|| value.to_owned())
            }
            "localhostforwarding" => {
                config.localhost_forwarding = match value.to_ascii_lowercase().as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    config
}

fn memory_mb(value: &str) -> Option<u64> {
    let value = value.to_ascii_uppercase();
    let (digits, multiplier) = [
        ("GB", 1u64 << 30),
        ("MB", 1 << 20),
        ("KB", 1 << 10),
        ("B", 1),
    ]
    .into_iter()
    .find_map(|(unit, scale)| {
        value
            .strip_suffix(unit)
            .map(|digits| (digits.trim(), scale))
    })
    .unwrap_or((&value, 1));
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(digits.parse::<u64>().ok()?.checked_mul(multiplier)? / (1 << 20))
}

/// A value in reg.exe's indented name/type/value output.
fn reg_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let line = line.trim();
        let split = line.find(char::is_whitespace)?;
        if !line[..split].eq_ignore_ascii_case(key) {
            return None;
        }
        let rest = line[split..].trim_start();
        let split = rest.find(char::is_whitespace)?;
        let value = rest[split..].trim();
        (!value.is_empty()).then_some(value)
    })
}

pub fn parse_os_reg(text: &str) -> Option<String> {
    let mut name = reg_value(text, "ProductName")?.to_owned();
    let build = reg_value(text, "CurrentBuild").or_else(|| reg_value(text, "CurrentBuildNumber"));
    if build
        .and_then(|s| s.parse::<u32>().ok())
        .is_some_and(|b| b >= 22000)
        && name.starts_with("Windows 10")
    {
        name = name.replacen("Windows 10", "Windows 11", 1);
    }
    if let Some(version) = reg_value(text, "DisplayVersion") {
        name.push(' ');
        name.push_str(version);
    }
    if let Some(build) = build {
        name.push_str(&format!(" (build {build}"));
        if let Some(ubr) = reg_value(text, "UBR").and_then(|s| {
            s.strip_prefix("0x")
                .or_else(|| s.strip_prefix("0X"))
                .map_or_else(
                    || s.parse::<u32>().ok(),
                    |v| u32::from_str_radix(v, 16).ok(),
                )
        }) {
            name.push_str(&format!(".{ubr}"));
        }
        name.push(')');
    }
    Some(name)
}

pub fn parse_wsl_version(bytes: &[u8]) -> Option<String> {
    let text = crate::hosts::decode_wsl_output(bytes);
    let version = text.lines().next()?.split_whitespace().last()?;
    let parts: Vec<_> = version.split('.').collect();
    (parts.len() >= 2
        && parts
            .iter()
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())))
    .then(|| version.to_owned())
}

pub fn parse_docker_info(json: &str) -> Option<DockerInfo> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let object = value.as_object()?;
    if object
        .get("ServerErrors")
        .and_then(|v| v.as_array())
        .is_some_and(|errors| !errors.is_empty())
        || (!object.contains_key("NCPU") && !object.contains_key("MemTotal"))
    {
        return None;
    }
    Some(DockerInfo {
        engine_cpus: object
            .get("NCPU")
            .and_then(|v| v.as_u64())
            .and_then(|n| u32::try_from(n).ok()),
        engine_mem_mb: object
            .get("MemTotal")
            .and_then(|v| v.as_u64())
            .map(|n| n / (1 << 20)),
        containers: vec![],
    })
}

pub fn parse_docker_inspect(json: &str) -> Option<Vec<DockerContainer>> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    value
        .as_array()?
        .iter()
        .map(|v| {
            let host = v.get("HostConfig")?.as_object()?;
            Some(DockerContainer {
                name: v.get("Name")?.as_str()?.trim_start_matches('/').to_owned(),
                cpu_limit: host
                    .get("NanoCpus")
                    .and_then(|v| v.as_u64())
                    .filter(|n| *n > 0)
                    .map(|n| (n as f64 / 1e9) as f32),
                mem_limit_mb: host
                    .get("Memory")
                    .and_then(|v| v.as_u64())
                    .filter(|n| *n > 0)
                    .map(|n| n / (1 << 20)),
            })
        })
        .collect()
}

/// Off Windows no host probes are attempted.
#[cfg(not(windows))]
pub fn local_host_info() -> HostInfo {
    HostInfo {
        os: std::env::consts::OS.into(),
        kernel: None,
        cpu_model: None,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        ram_total_mb: 0,
        ip: None,
        virt: Virt::Unknown,
        wsl_version: None,
        wslconfig: None,
        docker: None,
    }
}

#[cfg(windows)]
fn capture(program: impl AsRef<std::ffi::OsStr>, args: &[&str], seconds: u64) -> Option<String> {
    let mut command = crate::proc::cmd(program);
    command.args(args);
    // run_capture returns UTF-8 text, so request UTF-8 rather than losing UTF-16 bytes.
    command.env("WSL_UTF8", "1");
    crate::proc::run_capture(command, std::time::Duration::from_secs(seconds))
        .filter(|o| o.success)
        .map(|o| o.stdout)
}

/// UDP connect selects a route and local address; it sends no packet.
#[cfg(windows)]
fn primary_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket
        .connect((std::net::Ipv4Addr::new(8, 8, 8, 8), 80))
        .ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then(|| ip.to_string())
}

#[cfg(all(windows, not(test)))]
fn docker_info() -> Option<DockerInfo> {
    let docker = crate::proc::resolve_program("docker")?;
    let mut info = parse_docker_info(&capture(&docker, &["info", "--format", "{{json .}}"], 5)?)?;
    if let Some(ids) = capture(&docker, &["ps", "-q"], 5) {
        let ids: Vec<_> = ids.split_whitespace().collect();
        if !ids.is_empty() {
            let args: Vec<_> = std::iter::once("inspect").chain(ids).collect();
            info.containers = capture(&docker, &args, 5)
                .and_then(|json| parse_docker_inspect(&json))
                .unwrap_or_default();
        }
    }
    Some(info)
}

/// Blocking: runs several one-shot processes (worst case about 25 seconds).
/// Call off the UI/async thread.
#[cfg(windows)]
pub fn local_host_info() -> HostInfo {
    let os = capture(
        "reg.exe",
        &[
            "query",
            r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion",
        ],
        3,
    )
    .and_then(|s| parse_os_reg(&s))
    .unwrap_or_else(|| "Windows".into());
    let bios = capture(
        "reg.exe",
        &["query", r"HKLM\HARDWARE\DESCRIPTION\System\BIOS"],
        3,
    )
    .unwrap_or_default();
    let (cpu_model, hypervisor) = cpu_identity();
    let wsl_version =
        capture("wsl.exe", &["--version"], 3).and_then(|s| parse_wsl_version(s.as_bytes()));
    let wslconfig = std::env::var_os("USERPROFILE")
        .map(std::path::PathBuf::from)
        .and_then(|p| std::fs::read(p.join(".wslconfig")).ok())
        .map(|bytes| parse_wslconfig(&crate::hosts::decode_wsl_output(&bytes)));
    // The only OS smoke test is permitted to run registry and WSL version probes, never Docker.
    #[cfg(test)]
    let docker = None;
    #[cfg(not(test))]
    let docker = docker_info();
    HostInfo {
        os,
        kernel: None,
        cpu_model,
        cores: std::thread::available_parallelism().map_or(1, |n| n.get() as u32),
        ram_total_mb: super::local::ram_total_mb().unwrap_or_default(),
        ip: primary_ip(),
        virt: classify_virt(
            hypervisor.as_deref(),
            reg_value(&bios, "SystemManufacturer"),
            reg_value(&bios, "SystemProductName"),
        ),
        wsl_version,
        wslconfig,
        docker,
    }
}

#[cfg(all(windows, any(target_arch = "x86", target_arch = "x86_64")))]
fn cpu_identity() -> (Option<String>, Option<String>) {
    #[cfg(target_arch = "x86")]
    use core::arch::x86::__cpuid;
    #[cfg(target_arch = "x86_64")]
    use core::arch::x86_64::__cpuid;
    // Extended brand leaves are read only when supported.
    let max = __cpuid(0x80000000).eax;
    let model = if max >= 0x80000004 {
        let mut bytes = Vec::with_capacity(48);
        for leaf in 0x80000002..=0x80000004 {
            let r = __cpuid(leaf);
            for word in [r.eax, r.ebx, r.ecx, r.edx] {
                bytes.extend(word.to_le_bytes());
            }
        }
        let model = String::from_utf8_lossy(&bytes)
            .trim_matches(['\0', ' '])
            .to_owned();
        (!model.is_empty()).then_some(model)
    } else {
        None
    };
    let hypervisor = if __cpuid(1).ecx & (1 << 31) != 0 {
        // The hypervisor-present bit signals the hypervisor CPUID interface.
        let r = __cpuid(0x40000000);
        let bytes: Vec<_> = [r.ebx, r.ecx, r.edx]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        Some(
            String::from_utf8_lossy(&bytes)
                .trim_end_matches('\0')
                .to_owned(),
        )
    } else {
        None
    };
    (model, hypervisor)
}

#[cfg(all(windows, not(any(target_arch = "x86", target_arch = "x86_64"))))]
fn cpu_identity() -> (Option<String>, Option<String>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-VM-5
    #[cfg(windows)]
    #[test]
    fn local_host_info_smoke() {
        let info = local_host_info();
        assert!(info.cores >= 1);
        assert!(info.ram_total_mb > 0);
    }

    // S-VM-5
    #[test]
    fn virt_classify_table() {
        for (hv, maker, product, want) in [
            (None, None, None, Virt::BareMetal),
            (
                Some("Microsoft Hv"),
                Some("Dell Inc."),
                Some("Precision"),
                Virt::BareMetal,
            ),
            (
                None,
                Some("Microsoft Corporation"),
                Some("Virtual Machine"),
                Virt::HyperV,
            ),
            (None, Some("VMware, Inc."), None, Virt::Vmware),
            (
                None,
                Some("innotek GmbH"),
                Some("VirtualBox"),
                Virt::VirtualBox,
            ),
            (None, Some("Red Hat"), Some("KVM"), Virt::KvmQemu),
            (None, None, Some("QEMU"), Virt::KvmQemu),
            (Some("Microsoft Hv"), None, None, Virt::HyperV),
            (Some("VMwareVMware"), None, None, Virt::Vmware),
            (Some("KVMKVMKVM"), None, None, Virt::KvmQemu),
            (Some("VBoxVBoxVBox"), None, None, Virt::VirtualBox),
            (Some("other"), None, None, Virt::Unknown),
        ] {
            assert_eq!(classify_virt(hv, maker, product), want);
        }
    }

    // S-VM-5
    #[test]
    fn parse_wslconfig() {
        assert_eq!(
            super::parse_wslconfig("\u{feff}[wsl2]\nmemory=2GB").memory_mb,
            Some(2048)
        );
        let c = super::parse_wslconfig("[other]\nmemory=1GB\n[wSl2] ; limits\n MEMORY = 8gb # RAM\nprocessors=4\nswap=4096MB\nnetworkingMODE=mirrored\nlocalhostFORWARDING=FALSE\n[other]\nprocessors=99");
        assert_eq!(
            c,
            WslConfig {
                memory_mb: Some(8192),
                processors: Some(4),
                swap_mb: Some(4096),
                networking_mode: Some("mirrored".into()),
                localhost_forwarding: Some(false)
            }
        );
        for (value, want) in [
            ("512KB", Some(0)),
            ("1048576", Some(1)),
            ("0", Some(0)),
            ("1TB", None),
            ("-1", None),
            ("18446744073709551615GB", None),
            ("oops", None),
        ] {
            assert_eq!(
                super::parse_wslconfig(&format!("[wsl2]\nmemory={value}\nswap={value}")).memory_mb,
                want
            );
            assert_eq!(
                super::parse_wslconfig(&format!("[wsl2]\nswap={value}")).swap_mb,
                want
            );
        }
        assert_eq!(
            super::parse_wslconfig("[wsl2]\nprocessors=no\nlocalhostForwarding=maybe"),
            WslConfig::default()
        );
        assert_eq!(
            super::parse_wslconfig("[wsl2]\nlocalhostForwarding=true").localhost_forwarding,
            Some(true)
        );
        assert_eq!(
            super::parse_wslconfig("[other]\nmemory=8GB"),
            WslConfig::default()
        );
    }

    // S-VM-5
    #[test]
    fn parse_os_reg() {
        let reg = "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\n    ProductName    REG_SZ    Windows 10 Home\n    DisplayVersion    REG_SZ    25H2\n    CurrentBuild    REG_SZ    26200\n    UBR    REG_DWORD    0x1234\n";
        assert_eq!(
            super::parse_os_reg(reg).as_deref(),
            Some("Windows 11 Home 25H2 (build 26200.4660)")
        );
        assert_eq!(
            super::parse_os_reg(&reg.replace("26200", "19045")).as_deref(),
            Some("Windows 10 Home 25H2 (build 19045.4660)")
        );
        assert_eq!(super::parse_os_reg(""), None);
        assert_eq!(
            super::parse_os_reg(
                "ProductName REG_SZ Windows Server 2025\nCurrentBuild REG_SZ 26100"
            )
            .as_deref(),
            Some("Windows Server 2025 (build 26100)")
        );
    }

    // S-VM-5
    #[test]
    fn docker_info_json() {
        assert!(super::parse_docker_info(
            r#"{"ServerErrors":["Cannot connect to the Docker daemon"],"ClientInfo":{}}"#
        )
        .is_none());
        assert!(super::parse_docker_info(
            r#"{"ServerErrors":["Cannot connect to the Docker daemon"],"NCPU":8,"MemTotal":8589934592}"#
        )
        .is_none());
        assert!(super::parse_docker_info(r#"{"ClientInfo":{}}"#).is_none());
        assert_eq!(
            super::parse_docker_info(r#"{"NCPU":8,"ServerErrors":[]}"#)
                .unwrap()
                .engine_cpus,
            Some(8)
        );
        assert_eq!(
            super::parse_docker_info(r#"{"MemTotal":2147483648}"#)
                .unwrap()
                .engine_mem_mb,
            Some(2048)
        );
        // from the Docker docs, not measured (PROTOCOLS Remote hosts, answer 6)
        let info = super::parse_docker_info(r#"{"NCPU":8,"MemTotal":8589934592}"#).unwrap();
        assert_eq!(info.engine_cpus, Some(8));
        assert_eq!(info.engine_mem_mb, Some(8192));
        let containers = parse_docker_inspect(r#"[{"Name":"/demo","HostConfig":{"NanoCpus":1500000000,"Memory":536870912}},{"Name":"/unlimited","HostConfig":{"NanoCpus":0,"Memory":0}}]"#).unwrap();
        assert_eq!(
            containers,
            vec![
                DockerContainer {
                    name: "demo".into(),
                    cpu_limit: Some(1.5),
                    mem_limit_mb: Some(512)
                },
                DockerContainer {
                    name: "unlimited".into(),
                    cpu_limit: None,
                    mem_limit_mb: None
                }
            ]
        );
        assert!(super::parse_docker_info("bad").is_none());
        assert!(super::parse_docker_info("[]").is_none());
        assert!(parse_docker_inspect("{}").is_none());
        assert!(parse_docker_inspect("[{}]").is_none());
        assert_eq!(parse_docker_inspect("[]"), Some(vec![]));
    }

    // S-VM-5
    #[test]
    fn wsl_version_from_fixture() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/protocol/remote/wsl-version.utf16le.bin");
        assert_eq!(
            parse_wsl_version(&std::fs::read(path).unwrap()).as_deref(),
            Some("2.7.8.0")
        );
        assert_eq!(
            parse_wsl_version("Version localisée : 2.7.8.0\r\nKernel: 6.1".as_bytes()).as_deref(),
            Some("2.7.8.0")
        );
        for text in ["", "not installed", "WSL: 2..7", "WSL: 2.7beta", "WSL: 27"] {
            assert_eq!(parse_wsl_version(text.as_bytes()), None);
        }
    }
}
