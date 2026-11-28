//! Hardware inventory and conservative local inference recommendations.
use std::thread;

use crate::catalog;

const GIB: u64 = 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub context: u32,
    pub gpu_layers: u32,
}

#[derive(Debug, Default)]
pub struct Adapter {
    pub vendor_id: u32,
    pub model: String,
    pub dedicated: Option<u64>,
    pub shared: Option<u64>,
    pub unified_memory: Option<bool>,
    pub direct3d12: bool,
}

impl Adapter {
    fn summary(&self) -> String {
        let vendor = match self.vendor_id {
            0x10de => "NVIDIA".into(),
            0x1002 | 0x1022 => "AMD".into(),
            0x8086 => "Intel".into(),
            0 => "unknown vendor".into(),
            id => format!("vendor 0x{id:04x}"),
        };
        let kind = match self.unified_memory {
            Some(true) => "UMA (typically integrated)",
            Some(false) => "non-UMA (typically discrete)",
            None => "memory architecture unknown",
        };
        let api = if self.direct3d12 { "Direct3D 12 device verified" } else { "Direct3D 12 unverified" };
        format!("{vendor} · {} · {kind} · dedicated {} · shared limit {} · {api}",
            self.model, gib(self.dedicated), gib(self.shared))
    }
}

#[derive(Debug)]
pub struct Hardware {
    pub logical_cpus: Option<usize>,
    pub physical_cores: Option<usize>,
    pub total_ram: Option<u64>,
    pub available_ram: Option<u64>,
}

impl Hardware {
    /// Lightweight snapshot used at startup. Graphics driver queries run separately.
    pub fn detect() -> Self {
        #[cfg(windows)]
        let (physical_cores, logical_cpus, total_ram, available_ram) = crate::windows_hardware::system();
        #[cfg(not(windows))]
        let (physical_cores, logical_cpus, total_ram, available_ram) = (None, None, None, None);
        Self {
            logical_cpus: logical_cpus.or_else(|| thread::available_parallelism().ok().map(|n| n.get())),
            physical_cores,
            total_ram,
            available_ram,
        }
    }

    pub fn recommend(&self, model_bytes: u64) -> Profile {
        // Reserve model bytes, then leave working memory for llama.cpp, KV/cache
        // and concurrent system activity. Architecture-specific KV usage varies.
        let headroom = self.available_ram.unwrap_or(0).saturating_sub(model_bytes);
        let context = if headroom >= 16 * GIB { 8192 }
            else if headroom >= 6 * GIB { 4096 }
            else if headroom >= 3 * GIB { 2048 }
            else { 1024 };
        Profile { context, gpu_layers: 0 }
    }

    pub fn recommended_threads(&self) -> usize {
        let logical = self.logical_cpus.unwrap_or(1);
        self.physical_cores.unwrap_or_else(|| (logical / 2).max(1))
            .min(logical).clamp(1, 8)
    }

    pub fn summary(&self, model_bytes: u64) -> String {
        let profile = self.recommend(model_bytes);
        let available = gib(self.available_ram);
        let total = gib(self.total_ram);
        let physical = self.physical_cores.map_or_else(|| "unknown".into(), |n| n.to_string());
        let threads = self.recommended_threads();
        let context = profile.context;
        let memory_note = if self.available_ram.is_some_and(|ram| ram < model_bytes.saturating_add(GIB)) {
            " Low memory headroom; use a smaller model or free RAM before loading."
        } else { "" };
        format!(
            "CPU: {physical} physical cores · {} logical processors | RAM: {available} available / {total} total. Estimated CPU profile: context {context}, {threads} generation threads, GPU layers 0.{memory_note}",
            self.logical_cpus.map_or_else(|| "unknown".into(), |n| n.to_string()),
        )
    }
}

pub fn detected_adapters() -> Vec<Adapter> {
    #[cfg(windows)]
    { crate::windows_hardware::adapters().unwrap_or_default() }
    #[cfg(not(windows))]
    { Vec::new() }
}

pub fn inventory(model_bytes: u64) -> String {
    let cpu = Hardware::detect();
    #[cfg(windows)]
    let (vendor, model, adapters) = crate::windows_hardware::inventory();
    #[cfg(not(windows))]
    let (vendor, model, adapters): (Option<String>, Option<String>, Option<Vec<Adapter>>) = (None, None, None);

    let mut report = format!("CPU: {} · {}\n{}", vendor.as_deref().unwrap_or("unknown vendor"),
        model.as_deref().unwrap_or("unknown model"), cpu.summary(model_bytes));
    match adapters {
        Some(adapters) if adapters.is_empty() => report.push_str("\nDXGI: no hardware adapters enumerated."),
        Some(adapters) => {
            for (i, adapter) in adapters.iter().enumerate() {
                report.push_str(&format!("\nGPU {}: {}", i + 1, adapter.summary()));
            }
            let capacity_match = adapters.iter().any(|a| a.unified_memory == Some(false)
                && a.dedicated.is_some_and(|bytes| bytes >= model_bytes.saturating_add(2 * GIB)));
            if capacity_match {
                report.push_str("\nA non-UMA adapter has enough nominal dedicated capacity for the model plus a 2 GiB reserve. Free VRAM and offload still require a compatible runtime and a measured run.");
            }
        }
        None => report.push_str("\nGPU inventory unavailable."),
    }
    report.push_str("\nCPU is the safe default. Use /runtime for installed runtime candidates. Shared RAM is not counted as dedicated VRAM.");
    report
}

pub fn model_size(path: Option<&std::path::Path>) -> u64 {
    path.and_then(|p| p.metadata().ok()).map_or(catalog::DEFAULT.estimated_bytes, |m| m.len())
}

fn gib(value: Option<u64>) -> String {
    value.map_or_else(|| "unknown".into(), |n| format!("{:.2} GiB", n as f64 / GIB as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_memory_profile_accounts_for_model_and_leaves_offload_disabled() {
        let mut hw = Hardware { logical_cpus: Some(8), physical_cores: Some(4), total_ram: Some(7 * GIB), available_ram: Some(3 * GIB) };
        assert_eq!(hw.recommend(3 * GIB), Profile { context: 1024, gpu_layers: 0 });
        assert_eq!(hw.recommended_threads(), 4);
        hw.available_ram = Some(9 * GIB);
        assert_eq!(hw.recommend(3 * GIB).context, 4096);
        hw.available_ram = None;
        assert_eq!(hw.recommend(3 * GIB).context, 1024);
        assert!(hw.summary(3 * GIB).contains("unknown"));
    }

    #[test]
    fn adapters_keep_shared_budget_separate_and_unknowns_visible() {
        let adapters = [
            Adapter { vendor_id: 0x1002, model: "Radeon Vega".into(), dedicated: Some(0), shared: Some(3 * GIB),
                unified_memory: Some(true), direct3d12: true },
            Adapter { vendor_id: 0x10de, model: "GeForce".into(), dedicated: Some(8 * GIB), ..Adapter::default() },
        ];
        assert!(adapters[0].summary().contains("UMA (typically integrated)"));
        assert!(adapters[0].summary().contains("dedicated 0.00 GiB · shared limit 3.00 GiB"));
        assert!(adapters[1].summary().contains("memory architecture unknown"));
        assert!(adapters[1].summary().contains("shared limit unknown"));
    }
}
