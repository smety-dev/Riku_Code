//! Managed runtime candidates and verified llama.cpp device-list parsing.
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Runtime {
    #[default]
    Cpu,
    Auto,
    Cuda,
    Vulkan,
    Hip,
    Custom,
}

impl Runtime {
    const PACKAGED: [Self; 4] = [Self::Cpu, Self::Cuda, Self::Vulkan, Self::Hip];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Auto => "Auto",
            Self::Cuda => "CUDA",
            Self::Vulkan => "Vulkan",
            Self::Hip => "HIP/ROCm",
            Self::Custom => "Custom",
        }
    }

    pub fn from_command(value: &str) -> Option<Self> {
        match value {
            "cpu" => Some(Self::Cpu),
            "auto" => Some(Self::Auto),
            "cuda" => Some(Self::Cuda),
            "vulkan" => Some(Self::Vulkan),
            "hip" | "rocm" => Some(Self::Hip),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto", Self::Cpu => "cpu", Self::Cuda => "cuda",
            Self::Vulkan => "vulkan", Self::Hip => "hip", Self::Custom => "custom",
        }
    }

    pub fn bundled_path(self, root: &Path) -> PathBuf {
        let folder = match self {
            Self::Cpu | Self::Auto | Self::Custom => "engine",
            Self::Cuda => "engine-cuda",
            Self::Vulkan => "engine-vulkan",
            Self::Hip => "engine-hip",
        };
        root.join(folder).join(if cfg!(windows) { "llama-server.exe" } else { "llama-server" })
    }

    pub fn should_probe(self, layers: u32) -> bool {
        !matches!(self, Self::Cpu | Self::Auto) && layers > 0
    }
}

pub fn inventory(root: &Path) -> String {
    Runtime::PACKAGED.into_iter().map(|runtime| {
        let candidate = runtime.bundled_path(root);
        format!("{}: {} ({})", runtime.label(), if candidate.is_file() { "candidate found; unverified" } else { "not installed" }, candidate.display())
    }).collect::<Vec<_>>().join("\n")
}

#[derive(Debug, PartialEq, Eq)]
pub struct Device {
    pub family: Runtime,
    pub id: String,
    pub description: String,
    pub free_mib: Option<u64>,
}

pub fn select_device(runtime: Runtime, output: &str) -> Option<Device> {
    let mut entries = output.lines();
    entries.find(|line| line.trim() == "Available devices:")?;
    entries
        .take(64)
        .filter_map(|line| {
            let (name, description) = line.trim().split_once(':')?;
            let family = [("CUDA", Runtime::Cuda), ("Vulkan", Runtime::Vulkan),
                ("ROCm", Runtime::Hip), ("HIP", Runtime::Hip)]
                .into_iter().find_map(|(prefix, family)| {
                    let index = name.strip_prefix(prefix)?;
                    (!index.is_empty() && index.len() <= 3 && index.bytes().all(|b| b.is_ascii_digit())).then_some(family)
                })?;
            if runtime != Runtime::Custom && runtime != family { return None; }
            let free_mib = description.rsplit_once(", ")
                .and_then(|(_, free)| free.strip_suffix(" MiB free)"))
                .and_then(|free| free.parse().ok());
            let description = description.trim().rsplit_once(" (")
                .map_or(description.trim(), |(model, _)| model);
            Some(Device { family, id: name.into(), description: description.into(), free_mib })
        })
        .max_by_key(|device| device.free_mib)
}

const GIB: u64 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuMemory {
    Dedicated(u64),
    Uma(u64),
}

pub fn usable_gpu_memory(device: &Device, adapters: &[crate::hardware::Adapter]) -> Option<GpuMemory> {
    let normalized = |text: &str| text.chars().filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase()).collect::<String>();
    let device_name = normalized(&device.description);
    if device_name.len() < 8 { return None; }
    let mut matches = adapters.iter().filter(|adapter| {
        let model = normalized(&adapter.model);
        model.len() >= 8 && (model == device_name || device_name.starts_with(&model))
    });
    let adapter = matches.next()?;
    if matches.next().is_some() { return None; }
    let free = device.free_mib.filter(|&mib| mib > 0)?.saturating_mul(1 << 20);
    match adapter.unified_memory? {
        true => Some(GpuMemory::Uma(free)),
        false => Some(GpuMemory::Dedicated(free.min(adapter.dedicated?))),
    }
}

pub fn recommended_layers(memory: Option<GpuMemory>, ram: Option<u64>, model: Option<&crate::catalog::ModelSpec>, context: u32) -> u32 {
    let (Some(memory), Some(ram), Some(model)) = (memory, ram, model) else { return 0; };
    let blocks = u64::from(model.blocks);
    if blocks == 0 || ram < model.estimated_bytes.saturating_add(GIB) { return 0; }
    // Estimates only: reserve runtime/context memory, then pad the model's
    // average bytes per repeating block. Never request an extra output layer.
    let context_reserve = u64::from(context).saturating_mul(128 * 1024);
    let available = match memory {
        GpuMemory::Dedicated(free) => free.saturating_sub(2 * GIB + context_reserve),
        GpuMemory::Uma(free) => {
            let ram_spare = ram.saturating_sub(model.estimated_bytes.saturating_add(3 * GIB + context_reserve));
            free.saturating_sub(GIB).min(ram_spare) / 2
        }
    };
    let per_block = model.estimated_bytes.div_ceil(blocks).saturating_mul(5).div_ceil(4);
    if per_block == 0 { return 0; }
    (available / per_block).min(blocks) as u32
}

pub fn reported_gpu_layers(line: &str) -> Option<u32> {
    let (_, counts) = line.split_once(": offloaded ")?;
    let counts = counts.trim_end().strip_suffix(" layers to GPU")?;
    let (used, total) = counts.split_once('/')?;
    let (used, total): (u32, u32) = (used.parse().ok()?, total.parse().ok()?);
    (used <= total).then_some(used)
}

pub fn active_label(device: Option<&Device>, layer_report: Option<u32>) -> String {
    match (device, layer_report) {
        (None, _) => "CPU · no GPU layers requested".into(),
        (Some(device), Some(0)) => format!("CPU layers · {} reported 0 GPU layers", device.id),
        (Some(device), Some(layers)) => format!("{} · runtime reported {layers} offloaded layers", device.id),
        (Some(device), None) => format!("{} configured · GPU offload unverified", device.id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_local_backend_and_selects_the_highest_reported_free_memory() {
        let output = "unrelated: diagnostic\nAvailable devices:\n  CUDA0: GPU A (8192 MiB, 2048 MiB free)\n  CUDA1: GPU B (8192 MiB, 6144 MiB free)\n  Vulkan0: GPU B (8192 MiB, 1024 MiB free)\n  CPU: ignored\n";
        assert_eq!(select_device(Runtime::Cuda, output).unwrap().id, "CUDA1");
        assert_eq!(select_device(Runtime::Custom, output).unwrap().family, Runtime::Cuda);
        assert_eq!(select_device(Runtime::Vulkan, output).unwrap().free_mib, Some(1024));
        assert!(select_device(Runtime::Hip, output).is_none());
        assert!(select_device(Runtime::Cuda, "Available devices:\n  CUDA0,CPU: malformed\n").is_none());
        assert!(select_device(Runtime::Hip, "Available devices:\n  ROCm0: Radeon (8192 MiB, 1024 MiB free)\n").is_some());
        assert!(!Runtime::Cuda.should_probe(0));
        assert!(!Runtime::Cpu.should_probe(20));
    }

    #[test]
    fn automatic_layers_require_a_unique_adapter_and_separate_uma_from_vram() {
        use crate::hardware::Adapter;
        let device = Device { family: Runtime::Vulkan, id: "Vulkan0".into(), description: "AMD Radeon Vega 8".into(), free_mib: Some(8192) };
        let mut adapters = vec![Adapter { model: device.description.clone(), shared: Some(8 << 30), unified_memory: Some(true), ..Adapter::default() }];
        use crate::catalog::{CODER, LIGHT};
        let uma = usable_gpu_memory(&device, &adapters);
        assert_eq!(uma, Some(GpuMemory::Uma(8 << 30)));
        assert_eq!(recommended_layers(uma, Some(3 << 30), Some(LIGHT), 1024), 0);
        let uma_layers = recommended_layers(uma, Some(6 << 30), Some(LIGHT), 1024);
        assert!(uma_layers > 0 && uma_layers < LIGHT.blocks);
        adapters[0].unified_memory = Some(false);
        assert!(usable_gpu_memory(&device, &adapters).is_none());
        adapters[0].dedicated = Some(8 << 30);
        let vram = usable_gpu_memory(&device, &adapters);
        let layers = recommended_layers(vram, Some(16 << 30), Some(CODER), 1024);
        assert!(layers > 8 && layers <= CODER.blocks);
        assert!(recommended_layers(vram, Some(16 << 30), Some(CODER), 32768) < layers);
        assert_eq!(recommended_layers(vram, Some(16 << 30), None, 1024), 0);
        adapters.push(Adapter { model: device.description.clone(), ..Adapter::default() });
        assert!(usable_gpu_memory(&device, &adapters).is_none());
    }

    #[test]
    fn readiness_does_not_claim_unobserved_offload() {
        assert_eq!(reported_gpu_layers("load_tensors: offloaded 13/33 layers to GPU"), Some(13));
        assert_eq!(reported_gpu_layers("load_tensors: offloaded 40/33 layers to GPU"), None);
        let device = Device { family: Runtime::Vulkan, id: "Vulkan0".into(), description: "GPU".into(), free_mib: None };
        assert!(active_label(Some(&device), None).contains("unverified"));
        assert!(active_label(Some(&device), Some(13)).contains("13 offloaded layers"));
        assert!(active_label(None, None).starts_with("CPU"));
    }
}
