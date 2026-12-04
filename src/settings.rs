//! Explicit portable preferences. This file stores paths and preferences only.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};

use crate::{engine, inference::ReasoningMode, runtime::Runtime};

pub const FILE_NAME: &str = "riku-settings.json";
const VERSION: u64 = 1;
const MAX_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedModel {
    path: PathBuf,
    portable: bool,
    pub catalog_id: Option<String>,
}

impl SavedModel {
    pub fn from_selection(root: &Path, path: &Path, catalog_id: Option<&str>) -> io::Result<Self> {
        let catalog_id = catalog_id.map(str::to_owned);
        let absolute = if path.is_absolute() { path.to_path_buf() } else { std::path::absolute(path)? };
        // Keep explicitly selected external paths as entered, including Unicode.
        if let (Ok(root), Ok(resolved)) = (root.canonicalize(), absolute.canonicalize())
            && let Ok(relative) = resolved.strip_prefix(root)
            && portable_model_path(relative)
        {
            return Ok(Self { path: relative.into(), portable: true, catalog_id });
        }
        Ok(Self { path: absolute, portable: false, catalog_id })
    }

    pub fn resolve(&self, root: &Path) -> io::Result<PathBuf> {
        let path = if self.portable { root.join(&self.path) } else { self.path.clone() };
        let resolved = path.canonicalize()?;
        if self.portable && !resolved.starts_with(root.canonicalize()?.join("models")) {
            return Err(invalid("portable model resolves outside the package models folder"));
        }
        if !resolved.is_file() {
            return Err(invalid("saved model is not a regular file"));
        }
        Ok(path)
    }
}

fn portable_model_path(path: &Path) -> bool {
    let mut parts = path.components();
    matches!(parts.next(), Some(Component::Normal(part)) if part == "models")
        && parts.next().is_some_and(|part| matches!(part, Component::Normal(_)))
        && parts.all(|part| matches!(part, Component::Normal(_)))
}

#[derive(Debug, PartialEq, Eq)]
pub struct RuntimePreference {
    pub runtime: Runtime,
    pub executable: Option<PathBuf>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub context: Option<u32>,
    pub gpu_layers: Option<u32>,
    pub automatic_layers: Option<bool>,
    pub runtime: Option<RuntimePreference>,
    pub reasoning: Option<ReasoningMode>,
    pub show_reasoning: Option<bool>,
    pub model: Option<SavedModel>,
}

impl Preferences {
    fn parse(value: Value) -> io::Result<Self> {
        let object = value.as_object().ok_or_else(|| invalid("expected a JSON object"))?;
        if object.get("version").and_then(Value::as_u64) != Some(VERSION) {
            return Err(invalid("unsupported settings version"));
        }
        let number = |name: &str, valid: fn(u32) -> bool| {
            object.get(name).map(|value| {
                value.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|&n| valid(n))
                    .ok_or_else(|| invalid(format!("invalid {name}")))
            }).transpose()
        };
        let reasoning = object.get("reasoning").map(|value| match value.as_str() {
            Some("auto") => Ok(ReasoningMode::Auto),
            Some("fast") => Ok(ReasoningMode::Fast),
            Some("deep") => Ok(ReasoningMode::Deep),
            _ => Err(invalid("invalid reasoning mode")),
        }).transpose()?;
        let show_reasoning = object.get("show_reasoning").map(|value| {
            value.as_bool().ok_or_else(|| invalid("invalid show_reasoning"))
        }).transpose()?;
        let automatic_layers = object.get("gpu_mode").map(|mode| match mode.as_str() {
            Some("auto") => Ok(true),
            Some("manual") => Ok(false),
            _ => Err(invalid("invalid GPU layer mode")),
        }).transpose()?;
        let runtime = object.get("runtime").map(|value| {
            let bad_runtime = || invalid("invalid runtime selection");
            let key = value["kind"].as_str().ok_or_else(bad_runtime)?;
            let runtime = if key == "custom" { Runtime::Custom } else {
                Runtime::from_command(key).filter(|runtime| runtime.key() == key).ok_or_else(bad_runtime)?
            };
            let executable = match value.get("executable") {
                None | Some(Value::Null) => None,
                Some(Value::String(path)) if !path.chars().any(char::is_control) && Path::new(path).is_absolute() => Some(PathBuf::from(path)),
                _ => return Err(bad_runtime()),
            };
            if (runtime == Runtime::Custom && executable.is_none())
                || (matches!(runtime, Runtime::Auto | Runtime::Cpu) && executable.is_some())
            {
                return Err(bad_runtime());
            }
            Ok(RuntimePreference { runtime, executable })
        }).transpose()?;
        let model = object.get("model").map(|value| {
            let invalid_model = || invalid("invalid saved model path or kind");
            let path = value["path"].as_str()
                .filter(|p| !p.is_empty() && !p.chars().any(char::is_control))
                .map(PathBuf::from).ok_or_else(invalid_model)?;
            let portable = match value["kind"].as_str() {
                Some("portable") if portable_model_path(&path) => true,
                Some("external") if path.is_absolute() => false,
                _ => return Err(invalid_model()),
            };
            let catalog = value["catalog"].as_bool().ok_or_else(invalid_model)?;
            let catalog_id = match (catalog, value.get("catalog_id")) {
                (false, None | Some(Value::Null)) => None,
                (true, None) => Some(crate::catalog::DEFAULT.id.into()),
                (true, Some(Value::String(id))) if crate::catalog::find(id).is_some() => Some(id.clone()),
                _ => return Err(invalid_model()),
            };
            Ok(SavedModel { path, portable, catalog_id })
        }).transpose()?;
        Ok(Self {
            context: number("context", engine::valid_context)?,
            gpu_layers: number("gpu_layers", engine::valid_layers)?,
            automatic_layers,
            runtime,
            reasoning,
            show_reasoning,
            model,
        })
    }

    fn encode(&self) -> io::Result<Vec<u8>> {
        let mut data = json!({"version": VERSION});
        if let Some(context) = self.context { data["context"] = json!(context); }
        if let Some(gpu_layers) = self.gpu_layers { data["gpu_layers"] = json!(gpu_layers); }
        if let Some(automatic) = self.automatic_layers {
            data["gpu_mode"] = json!(if automatic { "auto" } else { "manual" });
        }
        if let Some(runtime) = &self.runtime {
            let executable = runtime.executable.as_ref().map(|path| {
                path.to_str().ok_or_else(|| invalid("runtime executable path is not Unicode"))
            }).transpose()?;
            data["runtime"] = json!({"kind": runtime.runtime.key(), "executable": executable});
        }
        if let Some(mode) = self.reasoning { data["reasoning"] = json!(mode.label().to_ascii_lowercase()); }
        if let Some(visible) = self.show_reasoning { data["show_reasoning"] = json!(visible); }
        if let Some(model) = &self.model {
            let path = model.path.to_str().ok_or_else(|| invalid("model path is not Unicode"))?;
            data["model"] = json!({
                "kind": if model.portable { "portable" } else { "external" },
                "path": path,
                "catalog": model.catalog_id.is_some(),
                "catalog_id": model.catalog_id,
            });
        }
        Self::parse(data.clone())?;
        let mut encoded = serde_json::to_vec_pretty(&data).map_err(invalid)?;
        encoded.push(b'\n');
        if encoded.len() > MAX_BYTES { return Err(invalid("settings exceed 16 KiB")); }
        Ok(encoded)
    }
}

fn invalid(message: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn regular_file_exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_file() => Ok(true),
        Ok(_) => Err(invalid("settings path is not a regular file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn load(root: &Path) -> io::Result<Preferences> {
    let path = root.join(FILE_NAME);
    if !regular_file_exists(&path)? { return Ok(Preferences::default()); }
    let mut bytes = Vec::new();
    File::open(path)?.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES { return Err(invalid("settings exceed 16 KiB")); }
    Preferences::parse(serde_json::from_slice(&bytes).map_err(invalid)?)
}

pub fn save(root: &Path, preferences: &Preferences, reset: bool) -> io::Result<()> {
    if reset {
        // An explicit reset can replace invalid JSON but must never replace a directory or link.
        regular_file_exists(&root.join(FILE_NAME))?;
    } else {
        load(root)?; // Refuse to overwrite corrupt or unsupported settings.
    }
    let contents = preferences.encode()?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(io::Error::other)?;
    let tmp = root.join(format!(".riku-settings-{}-{}.tmp", std::process::id(), stamp.as_nanos()));
    let file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let cleanup = TempFile(tmp);
    publish(file, &cleanup.0, &root.join(FILE_NAME), &contents)
}

struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

fn publish(mut file: File, tmp: &Path, destination: &Path, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    replace_file(tmp, destination)
}

#[cfg(windows)]
fn replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };

    let wide = |path: &Path| path.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
    let source = wide(source);
    let destination = wide(destination);
    // SAFETY: both buffers are live NUL-terminated paths. The same-directory
    // move uses replacement without a copy fallback or deletion of the destination.
    let ok = unsafe {
        MoveFileExW(source.as_ptr(), destination.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)
    };
    if ok == 0 { return Err(io::Error::last_os_error()); }
    Ok(())
}

#[cfg(not(windows))]
fn replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(source, destination)
}

#[cfg(test)]
pub(crate) struct TestRoot(pub PathBuf);

#[cfg(test)]
impl TestRoot {
    pub fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static INDEX: AtomicUsize = AtomicUsize::new(0);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("riku-settings-test-{}-{stamp}-{}",
            std::process::id(), INDEX.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

#[cfg(test)]
impl Drop for TestRoot {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_and_layer_mode_round_trip_without_trust() {
        let root = TestRoot::new();
        let executable = root.0.join("manual").join("llama-server.exe");
        let preferences = Preferences {
            runtime: Some(RuntimePreference { runtime: Runtime::Custom, executable: Some(executable) }),
            gpu_layers: Some(13), automatic_layers: Some(true),
            ..Preferences::default()
        };
        save(&root.0, &preferences, false).unwrap();
        assert_eq!(load(&root.0).unwrap(), preferences);
        let raw = fs::read_to_string(root.0.join(FILE_NAME)).unwrap();
        assert!(!raw.contains("trust"));
        let legacy = Preferences::parse(json!({"version":1,"gpu_layers":7})).unwrap();
        assert_eq!(legacy.gpu_layers, Some(7));
        assert_eq!(legacy.automatic_layers, None);
        assert!(legacy.runtime.is_none());
        assert!(Preferences::parse(json!({"version":1,"runtime":{"kind":"cuda","executable":"relative.exe"}})).is_err());
        assert!(Preferences::parse(json!({"version":1,"gpu_mode":"guess"})).is_err());
    }

    #[test]
    fn legacy_catalog_settings_migrate_and_unknown_ids_fail_closed() {
        let legacy = json!({"version":1,"model":{"kind":"portable","path":"models/old.gguf","catalog":true}});
        let prefs = Preferences::parse(legacy.clone()).unwrap();
        assert_eq!(prefs.model.unwrap().catalog_id.as_deref(), Some(crate::catalog::DEFAULT.id));
        let mut changed = legacy;
        changed["model"]["catalog_id"] = json!(crate::catalog::LIGHT.id);
        let prefs = Preferences::parse(changed.clone()).unwrap();
        assert_eq!(prefs.model.unwrap().catalog_id.as_deref(), Some(crate::catalog::LIGHT.id));
        changed["model"]["catalog_id"] = json!("unknown");
        assert!(Preferences::parse(changed).is_err());
    }

    #[test]
    fn defaults_and_valid_round_trip() {
        let root = TestRoot::new();
        assert_eq!(load(&root.0).unwrap(), Preferences::default());
        let preferences = Preferences {
            context: Some(4096), gpu_layers: Some(12), reasoning: Some(ReasoningMode::Fast),
            show_reasoning: Some(true), model: None, ..Preferences::default()
        };
        save(&root.0, &preferences, false).unwrap();
        assert_eq!(load(&root.0).unwrap(), preferences);
        save(&root.0, &Preferences::default(), true).unwrap();
        assert_eq!(load(&root.0).unwrap(), Preferences::default());
    }

    #[test]
    fn rejects_invalid_settings_and_preserves_them_until_reset() {
        let root = TestRoot::new();
        let file = root.0.join(FILE_NAME);
        for input in [
            "{", r#"{"version":2}"#, r#"{"version":1,"context":1023}"#,
            r#"{"version":1,"gpu_layers":1000}"#, r#"{"version":1,"reasoning":"unknown"}"#,
            r#"{"version":1,"show_reasoning":2}"#,
            r#"{"version":1,"model":{"kind":"portable","path":"models/../other.gguf","catalog":false}}"#,
        ] {
            fs::write(&file, input).unwrap();
            assert!(load(&root.0).is_err());
            assert!(save(&root.0, &Preferences::default(), false).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), input);
        }
        fs::write(&file, vec![b' '; MAX_BYTES + 1]).unwrap();
        assert!(load(&root.0).is_err());
        save(&root.0, &Preferences::default(), true).unwrap();
        assert_eq!(load(&root.0).unwrap(), Preferences::default());
    }

    #[test]
    fn portable_models_relocate_and_external_paths_stay_absolute() {
        let old = TestRoot::new();
        let new = TestRoot::new();
        let relative = Path::new("models").join("liš ka.gguf");
        fs::create_dir(old.0.join("models")).unwrap();
        fs::write(old.0.join(&relative), b"GGUF").unwrap();
        let model = SavedModel::from_selection(&old.0, &old.0.join(&relative), Some(crate::catalog::DEFAULT.id)).unwrap();
        assert!(model.portable);
        assert!(model.resolve(&new.0).is_err());
        fs::create_dir(new.0.join("models")).unwrap();
        fs::write(new.0.join(&relative), b"GGUF").unwrap();
        assert_eq!(model.resolve(&new.0).unwrap(), new.0.join(relative));

        let external = old.0.join("externí model.gguf");
        fs::write(&external, b"GGUF").unwrap();
        let model = SavedModel::from_selection(&new.0, &external, None).unwrap();
        assert!(!model.portable);
        assert_eq!(model.resolve(&new.0).unwrap(), external);
    }

    #[test]
    fn failed_write_leaves_the_last_valid_settings() {
        let root = TestRoot::new();
        let path = root.0.join(FILE_NAME);
        save(&root.0, &Preferences::default(), false).unwrap();
        let previous = fs::read(&path).unwrap();
        let tmp = root.0.join("read-only-source.tmp");
        fs::write(&tmp, b"").unwrap();
        assert!(publish(File::open(&tmp).unwrap(), &tmp, &path, b"fixture").is_err());
        assert_eq!(fs::read(&path).unwrap(), previous);
        assert!(replace_file(&root.0.join("missing.tmp"), &path).is_err());
        assert_eq!(fs::read(&path).unwrap(), previous);
    }
}
