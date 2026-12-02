//! System memory pressure.

/// How hard the governor should work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pressure {
    /// Below 75% of physical memory used.
    None,
    /// 75–85%: freeze every hidden tab that is allowed to freeze.
    Moderate,
    /// 85–92%: also sleep the least recently used half.
    High,
    /// 92%+: sleep every tab that is allowed to sleep.
    Critical,
}

impl Pressure {
    /// Classify a used-memory fraction (0.0–1.0).
    pub fn from_used_fraction(used: f64) -> Self {
        match used {
            u if u >= 0.92 => Pressure::Critical,
            u if u >= 0.85 => Pressure::High,
            u if u >= 0.75 => Pressure::Moderate,
            _ => Pressure::None,
        }
    }
}

/// Physical memory: (total bytes, available bytes).
pub fn physical_memory() -> Option<(u64, u64)> {
    imp::physical_memory()
}

/// Current pressure from the OS, or `None` if it cannot be read.
pub fn current_pressure() -> Option<Pressure> {
    // Testing aid: DSURF_FORCE_PRESSURE=0.80 pretends 80 % of RAM is used.
    if let Some(f) = std::env::var("DSURF_FORCE_PRESSURE")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
    {
        return Some(Pressure::from_used_fraction(f));
    }
    let (total, available) = physical_memory()?;
    if total == 0 {
        return None;
    }
    let used = 1.0 - available as f64 / total as f64;
    Some(Pressure::from_used_fraction(used))
}

#[cfg(target_os = "linux")]
mod imp {
    pub fn physical_memory() -> Option<(u64, u64)> {
        parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }

    pub fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
        let field = |name: &str| -> Option<u64> {
            text.lines()
                .find(|l| l.starts_with(name))?
                .split_whitespace()
                .nth(1)?
                .parse::<u64>()
                .ok()
                .map(|kb| kb * 1024)
        };
        Some((field("MemTotal:")?, field("MemAvailable:")?))
    }

    #[cfg(test)]
    #[test]
    fn parses_meminfo() {
        let t = "MemTotal:       16000000 kB\nMemFree: 1 kB\nMemAvailable:    4000000 kB\n";
        assert_eq!(
            parse_meminfo(t),
            Some((16_000_000 * 1024, 4_000_000 * 1024))
        );
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    pub fn physical_memory() -> Option<(u64, u64)> {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: `status` is a valid MEMORYSTATUSEX with dwLength set.
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return None;
        }
        Some((status.ullTotalPhys, status.ullAvailPhys))
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod imp {
    pub fn physical_memory() -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds() {
        assert_eq!(Pressure::from_used_fraction(0.50), Pressure::None);
        assert_eq!(Pressure::from_used_fraction(0.75), Pressure::Moderate);
        assert_eq!(Pressure::from_used_fraction(0.86), Pressure::High);
        assert_eq!(Pressure::from_used_fraction(0.99), Pressure::Critical);
    }

    #[test]
    fn reads_this_machine() {
        if cfg!(any(target_os = "linux", windows)) {
            let (total, avail) = physical_memory().expect("readable");
            assert!(total > 0 && avail <= total);
            assert!(current_pressure().is_some());
        }
    }
}
