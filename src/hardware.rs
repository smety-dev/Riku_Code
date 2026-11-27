//! Conservative startup recommendations, not GPU capability detection.
use std::thread;

const GIB: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub context: u32,
    pub gpu_layers: u32,
}

#[derive(Debug)]
pub struct Hardware {
    pub logical_cpus: usize,
    pub total_ram: Option<u64>,
    pub available_ram: Option<u64>,
}

impl Hardware {
    pub fn detect() -> Self {
        let (total_ram, available_ram) = memory();
        Self {
            logical_cpus: thread::available_parallelism().map_or(1, |n| n.get()),
            total_ram,
            available_ram,
        }
    }

    pub fn recommend(&self) -> Profile {
        profile_for(self.available_ram)
    }

    pub fn summary(&self) -> String {
        fn gib(value: Option<u64>) -> String {
            value.map_or_else(|| "unknown".into(), |n| format!("{:.1} GiB", n as f64 / GIB as f64))
        }
        let profile = self.recommend();
        format!(
            "Logical CPUs available: {} | RAM total: {} | available: {}. Conservative CPU recommendation: context {}, GPU layers 0. GPU/VRAM not detected yet; model fit is not guaranteed.",
            self.logical_cpus, gib(self.total_ram), gib(self.available_ram), profile.context
        )
    }
}

fn profile_for(available: Option<u64>) -> Profile {
    let context = match available {
        Some(n) if n >= 24 * GIB => 8192,
        Some(n) if n >= 8 * GIB => 4096,
        _ => 2048,
    };
    Profile { context, gpu_layers: 0 }
}

#[cfg(windows)]
fn memory() -> (Option<u64>, Option<u64>) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: MEMORYSTATUSEX is a C POD structure. Its documented length
    // field must be initialized before passing a valid mutable pointer.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
        (None, None)
    } else {
        (Some(status.ullTotalPhys), Some(status.ullAvailPhys))
    }
}

#[cfg(not(windows))]
fn memory() -> (Option<u64>, Option<u64>) {
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_uses_available_memory_and_never_assumes_gpu() {
        assert_eq!(profile_for(None), Profile { context: 2048, gpu_layers: 0 });
        assert_eq!(profile_for(Some(7 * GIB)).context, 2048);
        assert_eq!(profile_for(Some(8 * GIB)).context, 4096);
        assert_eq!(profile_for(Some(24 * GIB)), Profile { context: 8192, gpu_layers: 0 });
    }

    #[test]
    fn detects_at_least_one_logical_cpu() {
        assert!(Hardware::detect().logical_cpus >= 1);
    }
}
