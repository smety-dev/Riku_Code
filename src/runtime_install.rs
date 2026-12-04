//! Explicit installation of pinned Windows runtime archives.
use std::{
    path::PathBuf,
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}},
    thread::{self, JoinHandle},
};

pub const ARCHIVE_FILE: &str = "riku-runtime.zip";
pub const MANIFEST_FILE: &str = "riku-runtime-manifest.tsv";

pub fn has_install_record(root: &std::path::Path) -> bool {
    [ARCHIVE_FILE, MANIFEST_FILE].into_iter().any(|file| {
        match std::fs::symlink_metadata(root.join(file)) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            _ => true, // Fail closed when a marker exists or its status is unavailable.
        }
    })
}

pub struct Package {
    pub id: &'static str,
    pub version: &'static str,
    pub platform: &'static str,
    pub format: &'static str,
    pub archive: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub license: &'static str,
}

impl Package {
    fn url(&self) -> String {
        format!("https://github.com/ggml-org/llama.cpp/releases/download/{}/{}", self.version, self.archive)
    }
}

const PACKAGES: &[Package] = &[Package {
    id: "vulkan",
    version: "b10897",
    platform: "Windows x64",
    format: "ZIP",
    archive: "llama-b10897-bin-win-vulkan-x64.zip",
    size: 31_661_404,
    sha256: "3d84ca2e70ec806ae028126ed8322f0fbfcc9538eeb09e927a0d83f3e685427d",
    license: "MIT (llama.cpp); upstream bundled notices apply",
}];

pub fn summary() -> String {
    PACKAGES.iter().map(|package| format!(
        "{} · {} · {} {} · {:.2} MB · {}\n{}",
        package.id, package.version, package.platform, package.format,
        package.size as f64 / 1_000_000.0, package.license, package.url(),
    )).collect::<Vec<_>>().join("\n")
}

pub struct Install {
    pub rx: Receiver<Result<(), String>>,
    cancel: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Install {
    pub fn start(root: PathBuf, id: &str) -> Result<Self, String> {
        if !cfg!(all(windows, target_arch = "x86_64")) {
            return Err("Catalog runtime installation requires Windows x64.".into());
        }
        let package = PACKAGES.iter().find(|package| package.id == id)
            .ok_or("Unknown runtime package. Use /runtime packages.")?;
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new().name("riku-install-runtime".into()).spawn(move || {
            let _ = tx.send(install(root, package, &flag));
        }).map_err(|error| format!("Cannot start installer: {error}"))?;
        Ok(Self { rx, cancel, worker: Some(worker) })
    }

    pub fn cancel(&self) { self.cancel.store(true, Ordering::Relaxed); }
}

impl Drop for Install {
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn install(_: PathBuf, _: &Package, _: &AtomicBool) -> Result<(), String> {
    Err("Catalog runtime installation requires Windows x64.".into())
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod windows {
    use super::*;
    use std::{
        fs::{self, File, OpenOptions},
        io::Read,
        os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, process::CommandExt},
        path::Path,
        process::{Child, Command, Stdio},
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    use sha2::{Digest, Sha256};
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, MoveFileExW};

    use crate::engine_job::EngineJob;

    struct Stage(PathBuf);
    impl Drop for Stage {
        fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
    }

    struct OwnedChild(Child);
    impl Drop for OwnedChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn check_cancel(cancel: &AtomicBool) -> Result<(), String> {
        if cancel.load(Ordering::Relaxed) { Err("Runtime installation cancelled.".into()) } else { Ok(()) }
    }

    fn run(command: &mut Command, label: &str, timeout: Duration, cancel: &AtomicBool, size_check: impl Fn() -> Result<(), String>) -> Result<(), String> {
        check_cancel(cancel)?;
        let job = EngineJob::new().map_err(|error| format!("Cannot create installer process job: {error}"))?;
        let mut child = OwnedChild(command.creation_flags(0x08000000).spawn()
            .map_err(|error| format!("Cannot launch {label}: {error}"))?);
        if let Err(error) = job.attach(&child.0)
            && child.0.try_wait().map_err(|error| error.to_string())?.is_none()
        {
            return Err(format!("Cannot attach {label} to a Windows job: {error}"));
        }
        let deadline = Instant::now() + timeout;
        loop {
            check_cancel(cancel)?;
            size_check()?;
            if let Some(status) = child.0.try_wait().map_err(|error| error.to_string())? {
                return if status.success() { Ok(()) } else { Err(format!("{label} failed ({status}). Existing runtime files were kept.")) };
            }
            if Instant::now() >= deadline { return Err(format!("{label} timed out.")); }
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn verify(archive: &Path, package: &Package, cancel: &AtomicBool) -> Result<File, String> {
        use std::os::windows::fs::MetadataExt;
        let metadata = fs::symlink_metadata(archive).map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.file_attributes() & 0x400 != 0 {
            return Err("Archive is not a regular, unlinked file.".into());
        }
        // Share reads only while PowerShell consumes the verified bytes.
        let mut file = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(archive)
            .map_err(|error| error.to_string())?;
        if file.metadata().map_err(|error| error.to_string())?.len() != package.size {
            return Err("Runtime archive size does not match the catalog.".into());
        }
        let mut hash = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        let mut total = 0u64;
        loop {
            check_cancel(cancel)?;
            let count = file.read(&mut buffer).map_err(|error| error.to_string())?;
            if count == 0 { break; }
            total += count as u64;
            if total > package.size { return Err("Runtime archive exceeds its pinned size.".into()); }
            hash.update(&buffer[..count]);
        }
        if total != package.size || format!("{:x}", hash.finalize()) != package.sha256 {
            return Err("Runtime archive SHA-256 mismatch.".into());
        }
        Ok(file)
    }

    fn publish(from: &Path, to: &Path) -> Result<(), String> {
        let wide = |path: &Path| path.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
        let (from, to) = (wide(from), wide(to));
        // SAFETY: both paths are live NUL-terminated strings. No replace or copy flag.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
            return Err(format!("Cannot publish runtime without overwriting: {}", std::io::Error::last_os_error()));
        }
        Ok(())
    }

    fn powershell() -> Command {
        let system = std::env::var_os("SystemRoot").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
    }

    fn manifest(root: &Path, package: &Package, create: bool, cancel: &AtomicBool) -> Result<(), String> {
        let _archive = verify(&root.join(ARCHIVE_FILE), package, cancel)?;
        let mut command = powershell();
        command.args(["-NoProfile", "-NonInteractive", "-Command", include_str!("runtime_manifest.ps1")])
            .env("RIKU_RUNTIME_STAGE", root).env("RIKU_RUNTIME_SHA256", package.sha256)
            .env("RIKU_RUNTIME_MANIFEST_MODE", if create { "create" } else { "verify" })
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        run(&mut command, "Pinned runtime manifest validation", Duration::from_secs(60), cancel, || Ok(()))
    }

    pub(super) fn verify_installed(root: &Path, cancel: &AtomicBool) -> Result<(), String> {
        manifest(root, &PACKAGES[0], false, cancel).map_err(|error| format!(
            "{error} The catalog runtime was not executed. Move the suspect runtime folder aside and reinstall from /runtime install vulkan."
        ))
    }

    fn extract(archive: &Path, unpacked: &Path, diagnostics: &Path, cancel: &AtomicBool) -> Result<(), String> {
        // Redirect to staging so PowerShell cannot block on a full pipe while we wait.
        let stderr = OpenOptions::new().write(true).create_new(true).open(diagnostics)
            .map_err(|error| format!("Cannot create extraction diagnostics: {error}"))?;
        let system = std::env::var_os("SystemRoot").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let mut powershell = Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"));
        powershell.args(["-NoProfile", "-NonInteractive", "-Command", include_str!("extract_runtime.ps1")])
            .env("RIKU_RUNTIME_ARCHIVE", archive).env("RIKU_RUNTIME_STAGE", unpacked)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::from(stderr));
        let result = run(&mut powershell, "Verified ZIP extraction", Duration::from_secs(60), cancel, || Ok(()));
        drop(powershell);
        result.map_err(|message| {
            let mut bytes = Vec::new();
            if let Ok(file) = File::open(diagnostics) {
                let _ = file.take(4096).read_to_end(&mut bytes);
            }
            let detail: String = String::from_utf8_lossy(&bytes).chars()
                .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
                .collect();
            let detail = detail.trim();
            if detail.is_empty() { message } else { format!("{message}\n{detail}") }
        })
    }

    pub(super) fn install(root: PathBuf, package: &Package, cancel: &AtomicBool) -> Result<(), String> {
        let root = root.canonicalize().map_err(|error| format!("Cannot locate the package folder: {error}"))?;
        let destination = root.join(format!("engine-{}", package.id));
        match fs::symlink_metadata(&destination) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Ok(_) => return Err("Runtime directory already exists. Select the existing runtime or move it aside yourself.".into()),
            Err(error) => return Err(error.to_string()),
        }
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_nanos();
        let stage = root.join(format!(".riku-runtime-{}-{stamp}", std::process::id()));
        fs::create_dir(&stage).map_err(|error| format!("Cannot create runtime staging: {error}"))?;
        let stage = Stage(stage);
        let archive = stage.0.join("runtime.zip");
        let file = OpenOptions::new().write(true).create_new(true).open(&archive).map_err(|error| error.to_string())?;
        let mut curl = Command::new(crate::inference::curl_path());
        curl.args(["--disable", "--noproxy", "*", "--proto", "=https", "--proto-redir", "=https",
            "--location", "--max-redirs", "5", "--fail", "--silent", "--connect-timeout", "15", "--max-time", "180",
            "--max-filesize", &package.size.to_string(), &package.url()])
            .stdin(Stdio::null()).stdout(Stdio::from(file)).stderr(Stdio::null());
        run(&mut curl, "Runtime download", Duration::from_secs(185), cancel, || {
            if fs::metadata(&archive).map_err(|error| error.to_string())?.len() > package.size {
                Err("Runtime archive exceeded its pinned size.".into())
            } else { Ok(()) }
        })?;
        drop(curl);
        let verified_archive = verify(&archive, package, cancel)?;

        let unpacked = stage.0.join("unpacked");
        fs::create_dir(&unpacked).map_err(|error| error.to_string())?;
        extract(&archive, &unpacked, &stage.0.join("extract.stderr"), cancel)?;
        drop(verified_archive);
        check_cancel(cancel)?;

        let mut directories = vec![unpacked.clone()];
        let mut servers = Vec::new();
        while let Some(dir) = directories.pop() {
            for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
                let entry = entry.map_err(|error| error.to_string())?;
                let kind = entry.file_type().map_err(|error| error.to_string())?;
                if kind.is_dir() { directories.push(entry.path()); }
                else if kind.is_file() && entry.file_name().to_str().is_some_and(|name| name.eq_ignore_ascii_case("llama-server.exe")) {
                    servers.push(entry.path());
                }
            }
        }
        let [server] = servers.as_slice() else { return Err("Expected one llama-server.exe in the verified archive.".into()); };
        let binary_root = server.parent().ok_or("Runtime layout is missing a binary folder.")?;
        // Preserve files outside a nested binary folder before publishing it.
        if binary_root != unpacked.as_path() {
            let notices = binary_root.join("riku-upstream-archive-files");
            fs::create_dir(&notices).map_err(|error| error.to_string())?;
            let mut pending = vec![unpacked.clone()];
            while let Some(dir) = pending.pop() {
                if dir.as_path() == binary_root { continue; }
                for entry in fs::read_dir(dir).map_err(|error| error.to_string())? {
                    let entry = entry.map_err(|error| error.to_string())?;
                    let path = entry.path();
                    if entry.file_type().map_err(|error| error.to_string())?.is_dir() {
                        pending.push(path);
                    } else {
                        let relative = path.strip_prefix(&unpacked).map_err(|error| error.to_string())?;
                        let dest = notices.join(relative);
                        if let Some(parent) = dest.parent() { fs::create_dir_all(parent).map_err(|error| error.to_string())?; }
                        fs::rename(path, dest).map_err(|error| error.to_string())?;
                    }
                }
            }
        }
        check_cancel(cancel)?;
        publish(&archive, &binary_root.join(ARCHIVE_FILE))?;
        manifest(binary_root, package, true, cancel)?;
        check_cancel(cancel)?;
        publish(binary_root, &destination)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn failed_extraction_includes_powershell_error() {
            let root = crate::settings::TestRoot::new();
            let archive = root.0.join("invalid.zip");
            fs::write(&archive, b"not a ZIP").unwrap();
            let error = extract(&archive, &root.0, &root.0.join("stderr"), &AtomicBool::new(false))
                .unwrap_err();
            assert!(error.contains("Verified ZIP extraction failed"), "{error}");
            assert!(error.contains("OpenRead"), "{error}");
        }

        #[test]
        fn pinned_digest_cancellation_and_non_replacing_publish() {
            let root = crate::settings::TestRoot::new();
            let archive = root.0.join("fixture.zip");
            let package = Package {
                id: "fixture", version: "fixture", platform: "Windows x64", format: "ZIP",
                archive: "fixture.zip", size: 3, license: "fixture",
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            };
            let cancelled = AtomicBool::new(false);
            fs::write(&archive, b"abc").unwrap();
            assert!(verify(&archive, &package, &cancelled).is_ok());
            fs::write(&archive, b"bad").unwrap();
            assert!(verify(&archive, &package, &cancelled).is_err());
            cancelled.store(true, Ordering::Relaxed);
            assert!(verify(&archive, &package, &cancelled).unwrap_err().contains("cancelled"));
            let staged = root.0.join("staged");
            let published = root.0.join("published");
            fs::create_dir(&staged).unwrap();
            fs::create_dir(&published).unwrap();
            fs::write(published.join("existing"), b"safe").unwrap();
            assert!(publish(&staged, &published).is_err());
            assert_eq!(fs::read(published.join("existing")).unwrap().as_slice(), b"safe");
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
use windows::install;

pub fn verify_installed(root: &std::path::Path, cancel: &AtomicBool) -> Result<(), String> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    { windows::verify_installed(root, cancel) }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    { let _ = (root, cancel); Err("Verified runtime packages require Windows x64.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn verifies_real_zip_extraction_and_rejects_unsafe_entries() {
        use std::{os::windows::process::CommandExt, process::Command};

        let system = std::env::var_os("SystemRoot").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let script = format!("$extractor = {{\n{}\n}}\n{}", include_str!("extract_runtime.ps1"), include_str!("extract_runtime_tests.ps1"));
        let output = Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x08000000)
            .output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn installed_manifest_is_derived_from_archive_and_rejects_dll_changes() {
        use std::{os::windows::process::CommandExt, process::Command};

        let system = std::env::var_os("SystemRoot").map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let script = format!("$verifyManifest = {{\n{}\n}}\n{}",
            include_str!("runtime_manifest.ps1"), include_str!("runtime_manifest_tests.ps1"));
        let output = Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x08000000)
            .output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }

    #[test]
    fn_partial_records_do_not_downgrade_to_manual_trust() {
        let root = crate::settings::TestRoot::new();
        assert!(!has_install_record(&root.0));
        std::fs::write(root.0.join(MANIFEST_FILE), b"fixture").unwrap();
        assert!(has_install_record(&root.0));
        std::fs::remove_file(root.0.join(MANIFEST_FILE)).unwrap();
        std::fs::write(root.0.join(ARCHIVE_FILE), b"fixture").unwrap();
        assert!(has_install_record(&root.0));
    }

    #[test]
    fn catalog_is_fixed_to_verified_upstream_vulkan_zip() {
        let [package] = PACKAGES else { panic!("unexpected runtime packages"); };
        assert_eq!(package.platform, "Windows x64");
        assert_eq!(package.format, "ZIP");
        assert_eq!(package.size, 31_661_404);
        assert_eq!(package.sha256.len(), 64);
        assert!(package.sha256.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(package.url().starts_with("https://github.com/ggml-org/llama.cpp/releases/download/b10897/"));
        assert!(package.url().ends_with("-vulkan-x64.zip"));
    }
}
