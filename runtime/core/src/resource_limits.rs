//! Host facts for resolving execution resource limits.

use reml_contracts::resource_limits::{
    Baseline, EnvironmentMemory, MemoryBaselines, ResourceBaselines,
};
use std::num::NonZeroU64;

pub fn host_baselines() -> ResourceBaselines {
    let scheduler = std::thread::available_parallelism()
        .ok()
        .and_then(|width| u16::try_from(width.get()).ok())
        .map(|value| Baseline {
            value,
            source: "available_parallelism",
        });
    ResourceBaselines {
        memory: MemoryBaselines {
            physical: physical_memory(),
            environment: environment_memory(),
        },
        scheduler,
        logical_cores: None,
    }
}

#[cfg(target_os = "macos")]
fn physical_memory() -> Option<Baseline<NonZeroU64>> {
    let output = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let value = std::str::from_utf8(&output.stdout)
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(Baseline {
        value,
        source: "sysctl.hw.memsize",
    })
}

#[cfg(target_os = "linux")]
fn physical_memory() -> Option<Baseline<NonZeroU64>> {
    let meminfo = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kib = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?
        .split_whitespace()
        .next()?
        .parse::<u64>()
        .ok()?;
    let value = NonZeroU64::new(kib.checked_mul(1024)?)?;
    Some(Baseline {
        value,
        source: "proc.meminfo.MemTotal",
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn physical_memory() -> Option<Baseline<NonZeroU64>> {
    None
}

#[cfg(target_os = "macos")]
fn environment_memory() -> EnvironmentMemory {
    EnvironmentMemory::Unbounded
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn environment_memory() -> EnvironmentMemory {
    EnvironmentMemory::Unknown
}

#[cfg(target_os = "linux")]
fn environment_memory() -> EnvironmentMemory {
    let detect = || {
        let membership = std::fs::read_to_string("/proc/self/cgroup").ok()?;
        let mounts = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        linux_memory_limit(&membership, &mounts, |path| std::fs::read_to_string(path))
    };
    detect().unwrap_or(EnvironmentMemory::Unknown)
}

#[cfg(any(target_os = "linux", test))]
fn linux_memory_limit(
    membership: &str,
    mountinfo: &str,
    read: impl Fn(&std::path::Path) -> std::io::Result<String>,
) -> Option<EnvironmentMemory> {
    use std::{io::ErrorKind, path::Path};

    let groups: Vec<_> = membership
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, ':');
            fields.next()?;
            Some((fields.next()?, fields.next()?))
        })
        .collect();
    let legacy = groups
        .iter()
        .find(|(controllers, _)| controllers.split(',').any(|c| c == "memory"));
    let unified = groups
        .iter()
        .find(|(controllers, _)| controllers.is_empty());
    let (group, source, filename) = match (legacy, unified) {
        (Some((_, group)), _) => (
            group,
            "cgroup.v1.memory.limit_in_bytes",
            "memory.limit_in_bytes",
        ),
        (None, Some((_, group))) => (group, "cgroup.v2.memory.max", "memory.max"),
        (None, None) => return Some(EnvironmentMemory::Unbounded),
    };
    let mut result: Option<NonZeroU64> = None;
    let mut matched = false;
    for line in mountinfo.lines() {
        let (before, after) = line.split_once(" - ")?;
        let left: Vec<_> = before.split_whitespace().collect();
        let right: Vec<_> = after.split_whitespace().collect();
        let controller_matches = if legacy.is_some() {
            right.first() == Some(&"cgroup") && right.get(2)?.split(',').any(|c| c == "memory")
        } else {
            right.first() == Some(&"cgroup2")
        };
        if !controller_matches {
            continue;
        }
        let mount = unescape_mountinfo(left.get(4)?);
        let root = unescape_mountinfo(left.get(3)?);
        let mount = Path::new(&mount);
        let Ok(relative) = Path::new(group).strip_prefix(&root) else {
            continue;
        };
        if relative
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            continue;
        }
        matched = true;
        let current = mount.join(relative);
        for directory in current.ancestors().take_while(|dir| dir.starts_with(mount)) {
            let raw = match read(&directory.join(filename)) {
                Ok(raw) => raw,
                Err(error) if error.kind() == ErrorKind::NotFound && legacy.is_none() => continue,
                Err(_) => return None,
            };
            let raw = raw.trim();
            if raw == "max" && legacy.is_none() {
                continue;
            }
            let bytes = raw.parse::<u64>().ok()?;
            // Linux's v1 unlimited sentinel is LONG_MAX rounded down to a page.
            if legacy.is_some() && bytes >= i64::MAX as u64 - 65535 {
                continue;
            }
            let value = NonZeroU64::new(bytes)?;
            result = Some(result.map_or(value, |previous| previous.min(value)));
        }
    }
    matched.then(|| match result {
        Some(value) => EnvironmentMemory::Limited(Baseline { value, source }),
        None => EnvironmentMemory::Unbounded,
    })
}

#[cfg(any(target_os = "linux", test))]
fn unescape_mountinfo(field: &str) -> String {
    field
        .replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    #[test]
    fn cgroup_v2_uses_the_tightest_visible_ancestor_ceiling() {
        let result = linux_memory_limit(
            "0::/team/job",
            "17 1 0:11 / /sys/fs/cgroup rw - cgroup2 cgroup rw",
            |path| match path.to_str().unwrap() {
                "/sys/fs/cgroup/team/job/memory.max" => Ok("8589934592".into()),
                "/sys/fs/cgroup/team/memory.max" => Ok("4294967296".into()),
                "/sys/fs/cgroup/memory.max" => Ok("max".into()),
                _ => Err(ErrorKind::NotFound.into()),
            },
        );
        assert_eq!(
            result,
            Some(EnvironmentMemory::Limited(Baseline {
                value: NonZeroU64::new(4294967296).unwrap(),
                source: "cgroup.v2.memory.max",
            }))
        );
    }

    #[test]
    fn inaccessible_cgroup_is_distinct_from_no_imposed_limit() {
        let membership = "0::/job";
        let mounts = "17 1 0:11 / /sys/fs/cgroup rw - cgroup2 cgroup rw";
        assert_eq!(
            linux_memory_limit(membership, mounts, |_| Err(
                ErrorKind::PermissionDenied.into()
            )),
            None
        );
        assert_eq!(
            linux_memory_limit(membership, mounts, |_| Ok("max".into())),
            Some(EnvironmentMemory::Unbounded)
        );
    }
}
