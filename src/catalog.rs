//! Models approved for explicit, pinned catalog downloads.
#[derive(Debug, PartialEq, Eq)]
pub struct ModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub file_name: &'static str,
    pub quantization: &'static str,
    pub estimated_bytes: u64,
    pub max_bytes: u64,
    pub blocks: u32,
    pub license: &'static str,
    pub source: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
}

pub const DEFAULT: &ModelSpec = &ModelSpec {
    id: "qwen3.5-4b",
    name: "Qwen3.5 4B",
    file_name: "Qwen3.5-4B-Q4_K_M.gguf",
    quantization: "Q4_K_M",
    estimated_bytes: 3_032_091_584,
    max_bytes: 3_500_000_000,
    blocks: 32,
    license: "Apache-2.0",
    source: "ggml-org/Qwen3.5-4B-GGUF",
    url: "https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
    sha256: "217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14",
};

pub const LIGHT: &ModelSpec = &ModelSpec {
    id: "qwen3.5-2b",
    name: "Qwen3.5 2B",
    file_name: "Qwen3.5-2B-Q4_K_M.gguf",
    quantization: "Q4_K_M",
    estimated_bytes: 1_280_835_840,
    max_bytes: 1_280_835_840,
    blocks: 24,
    license: "Apache-2.0",
    source: "unsloth/Qwen3.5-2B-GGUF (Qwen weights)",
    url: "https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/main/Qwen3.5-2B-Q4_K_M.gguf",
    sha256: "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
};

pub const CODER: &ModelSpec = &ModelSpec {
    id: "qwen2.5-coder-7b",
    name: "Qwen2.5 Coder 7B Instruct",
    file_name: "qwen2.5-coder-7b-instruct-q4_k_m.gguf",
    quantization: "Q4_K_M",
    estimated_bytes: 4_683_073_536,
    max_bytes: 4_683_073_536,
    blocks: 28,
    license: "Apache-2.0",
    source: "Qwen/Qwen2.5-Coder-7B-Instruct-GGUF",
    url: "https://huggingface.co/Qwen/Qwen2.5-Coder-7B-Instruct-GGUF/resolve/main/qwen2.5-coder-7b-instruct-q4_k_m.gguf",
    sha256: "509287f78cb4d4cf6b3843734733b914b2c158e43e22a7f4bf5e963800894d3c",
};

const MODELS: &[&ModelSpec] = &[LIGHT, DEFAULT, CODER];

pub fn find(id: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().copied().find(|model| model.id == id)
}

pub fn recommend(available_ram: Option<u64>, gpu: Option<crate::runtime::GpuMemory>) -> &'static ModelSpec {
    use crate::runtime::GpuMemory;
    const GIB: u64 = 1 << 30;
    let Some(ram) = available_ram else { return LIGHT; };
    // VRAM is only credited for a validated discrete device. UMA never
    // increases system memory and needs more headroom to justify a larger model.
    if ram >= 16 * GIB || (ram >= 8 * GIB
        && matches!(gpu, Some(GpuMemory::Dedicated(free)) if free >= CODER.estimated_bytes + 2 * GIB))
    {
        CODER
    } else if ram >= 6 * GIB && (!matches!(gpu, Some(GpuMemory::Uma(_))) || ram >= DEFAULT.estimated_bytes + 4 * GIB) {
        DEFAULT
    } else {
        LIGHT
    }
}

pub fn installed(root: &std::path::Path) -> String {
    MODELS.iter().map(|model| {
        let status = if root.join(model.file_name).is_file() { "file present; verify before use" } else { "not installed" };
        format!("{} · {status}", model.id)
    }).collect::<Vec<_>>().join("\n")
}

pub fn summary() -> String {
    MODELS.iter().map(|model| format!(
        "{} · {} ({}) · approx. {:.2} GB · {} · {}",
        model.id, model.name, model.quantization, model.estimated_bytes as f64 / 1_000_000_000.0, model.license, model.source,
    )).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn entries_have_unique_ids_safe_names_and_pinned_downloads() {
        assert_eq!(find(LIGHT.id), Some(LIGHT));
        assert_eq!(find(CODER.id), Some(CODER));
        assert!(find("../custom").is_none());
        assert_eq!(recommend(Some(3 << 30), None), LIGHT);
        assert_eq!(recommend(Some(18 << 30), None), CODER);
        use crate::runtime::GpuMemory;
        assert_eq!(recommend(Some(8 << 30), Some(GpuMemory::Dedicated(8 << 30))), CODER);
        assert_eq!(recommend(Some(8 << 30), Some(GpuMemory::Uma(8 << 30))), DEFAULT);
        assert_eq!(recommend(Some(6 << 30), Some(GpuMemory::Uma(8 << 30))), LIGHT);
        assert_eq!(recommend(Some(8 << 30), None), DEFAULT);
        assert_eq!(recommend(None, Some(GpuMemory::Dedicated(8 << 30))), LIGHT);
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for model in MODELS {
            assert!(ids.insert(model.id));
            assert!(names.insert(model.file_name));
            assert!(model.file_name.ends_with(".gguf") && !model.file_name.bytes().any(|byte| matches!(byte, b'/' | b'\\' | b':')));
            assert!(model.url.starts_with("https://"));
            assert!(model.url.ends_with(model.file_name));
            assert_eq!(model.sha256.len(), 64);
            assert!(model.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(model.blocks > 0);
            assert!(model.estimated_bytes > 0 && model.max_bytes >= model.estimated_bytes);
            assert!(!model.license.is_empty() && !model.source.is_empty());
        }
    }
}
