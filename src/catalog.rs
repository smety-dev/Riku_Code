//! Models approved for explicit, pinned catalog downloads.
pub struct ModelSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub file_name: &'static str,
    pub quantization: &'static str,
    pub estimated_bytes: u64,
    pub max_bytes: u64,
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
    estimated_bytes: 3_030_000_000,
    max_bytes: 3_500_000_000,
    license: "Apache-2.0",
    source: "ggml-org/Qwen3.5-4B-GGUF",
    url: "https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf",
    sha256: "217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14",
};

const MODELS: &[&ModelSpec] = &[DEFAULT];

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
            assert!(model.estimated_bytes > 0 && model.max_bytes >= model.estimated_bytes);
            assert!(!model.license.is_empty() && !model.source.is_empty());
        }
    }
}
