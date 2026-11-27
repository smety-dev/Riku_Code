//! Explicit download of a fixed, checksum-pinned GGUF model.
//! No model data or prompts are sent to the download host.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}, mpsc::{self, Receiver}},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use sha2::{Digest, Sha256};

const FILE_NAME: &str = "Qwen3.5-4B-Q4_K_M.gguf";
const URL: &str = "https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/resolve/main/Qwen3.5-4B-Q4_K_M.gguf";
const SHA256: &str = "217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14";
const MAX_BYTES: u64 = 3_500_000_000;
const DISK_RESERVE: u64 = 512 * 1024 * 1024;

pub fn description() -> &'static str {
    "Qwen3.5 4B Q4_K_M (approx. 3.03 GB, Apache-2.0, ggml-org). /setup download explicitly downloads and verifies this model; /engine gguf PATH uses your own model. No automatic download."
}

pub struct Download {
    cancel: Arc<AtomicBool>,
    bytes: Arc<AtomicU64>,
    verifying: Arc<AtomicBool>,
    pub rx: Receiver<Result<PathBuf, String>>,
    worker: Option<JoinHandle<()>>,
}
impl Download {
    pub fn start(root: PathBuf) -> Result<Self, String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let bytes = Arc::new(AtomicU64::new(0));
        let verifying = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let progress = bytes.clone();
        let checking = verifying.clone();
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new().name("riku-model-download".into()).spawn(move || {
            let result = install(&root, &flag, &progress, &checking);
            let _ = tx.send(result);
        }).map_err(|e| e.to_string())?;
        Ok(Self { cancel, bytes, verifying, rx, worker: Some(worker) })
    }
    pub fn cancel(&self) { self.cancel.store(true, Ordering::Relaxed); }
    pub fn status(&self) -> String {
        let mb = self.bytes.load(Ordering::Relaxed) as f64 / 1_000_000.0;
        if self.cancel.load(Ordering::Relaxed) { "Cancelling model download".into() }
        else if self.verifying.load(Ordering::Relaxed) { format!("Verifying SHA-256 · {mb:.0} MB") }
        else { format!("Downloading model · {mb:.0} MB / approx. 3030 MB") }
    }
}
impl Drop for Download {
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); }
}
struct Transfer(Child);
impl Drop for Transfer {
    fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); }
}

fn install(root: &Path, cancel: &AtomicBool, bytes: &AtomicU64, verifying: &AtomicBool) -> Result<PathBuf, String> {
    fs::create_dir_all(root).map_err(|e| format!("Cannot create model folder: {e}"))?;
    let root = fs::canonicalize(root).map_err(|e| e.to_string())?;
    let final_path = root.join(FILE_NAME);
    if final_path.exists() {
        verifying.store(true, Ordering::Relaxed);
        verify(&final_path, SHA256, cancel, bytes)?;
        return Ok(final_path);
    }
    if free_bytes(&root).is_some_and(|n| n < MAX_BYTES + DISK_RESERVE) {
        return Err("Insufficient free disk space; allow at least 4.1 GB.".into());
    }
    if cancel.load(Ordering::Relaxed) { return Err("Model download cancelled.".into()); }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_nanos();
    let temp = root.join(format!(".riku-download-{}-{stamp}", std::process::id()));
    fs::create_dir(&temp).map_err(|e| format!("Cannot create temporary download folder: {e}"))?;
    let temp = TempDir(temp);
    let path = temp.0.join("model.part");
    let file = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| e.to_string())?;
    let mut command = Command::new(crate::inference::curl_path());
    command.args(["--disable", "--noproxy", "*", "--proto", "=https", "--proto-redir", "=https",
        "--location", "--max-redirs", "10", "--fail", "--silent", "--connect-timeout", "15",
        "--max-time", "7200", "--max-filesize", &MAX_BYTES.to_string(), URL])
        .stdin(Stdio::null()).stdout(Stdio::from(file)).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut transfer = Transfer(command.spawn().map_err(|e| format!("Cannot start download: {e}"))?);
    loop {
        if cancel.load(Ordering::Relaxed) { return Err("Model download cancelled.".into()); }
        let len = fs::metadata(&path).map_err(|e| e.to_string())?.len();
        bytes.store(len, Ordering::Relaxed);
        if len > MAX_BYTES { return Err("Download exceeded size limit.".into()); }
        if let Some(status) = transfer.0.try_wait().map_err(|e| e.to_string())? {
            if !status.success() {
                if status.code() == Some(28) {
                    return Err("Model download timed out. Check your connection and retry /setup download. The retry starts a fresh verified download.".into());
                }
                return Err(format!("Download failed ({status}). Check network and disk space, then retry /setup download."));
            }
            break;
        }
        thread::sleep(Duration::from_millis(200));
    }
    drop(transfer);
    verifying.store(true, Ordering::Relaxed);
    verify(&path, SHA256, cancel, bytes)?;
    if cancel.load(Ordering::Relaxed) { return Err("Model download cancelled.".into()); }
    // A hard link is atomic and cannot replace a preexisting destination.
    // Both files are on the same volume. Fail safely on unsupported filesystems.
    fs::hard_link(&path, &final_path).map_err(|e| format!("Cannot install verified model without overwriting an existing file: {e}"))?;
    Ok(final_path)
}

fn verify(path: &Path, expected: &str, cancel: &AtomicBool, bytes: &AtomicU64) -> Result<(), String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    if len > MAX_BYTES { return Err("Model exceeds size limit.".into()); }
    bytes.store(len, Ordering::Relaxed);
    let mut magic = [0; 4];
    file.read_exact(&mut magic).map_err(|e| e.to_string())?;
    if &magic != b"GGUF" { return Err("Downloaded file is not GGUF.".into()); }
    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    let mut total = 0;
    loop {
        if cancel.load(Ordering::Relaxed) { return Err("Model verification cancelled.".into()); }
        let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 { break; }
        total += n as u64;
        if total > MAX_BYTES { return Err("Model exceeds size limit.".into()); }
        hash.update(&buffer[..n]);
    }
    if format!("{:x}", hash.finalize()) != expected {
        return Err("Model SHA-256 mismatch. File was not installed; existing files are left untouched.".into());
    }
    Ok(())
}

#[cfg(windows)]
fn free_bytes(root: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut path: Vec<u16> = root.as_os_str().encode_wide().collect();
    path.push(0);
    let mut available = 0u64;
    // SAFETY: path is a live null-terminated UTF-16 string and available
    // is a writable u64. The unused output pointers may be null.
    let ok = unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut available, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(available)
}
#[cfg(not(windows))]
fn free_bytes(_: &Path) -> Option<u64> { None }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verifies_fixture_and_rejects_mismatch() {
        let root = std::env::temp_dir().join(format!("riku-verify-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let root = TempDir(root);
        let file = root.0.join("test.gguf");
        fs::write(&file, b"GGUFfixture").unwrap();
        let digest = format!("{:x}", Sha256::digest(b"GGUFfixture"));
        let cancel = AtomicBool::new(false);
        let bytes = AtomicU64::new(0);
        assert!(verify(&file, &digest, &cancel, &bytes).is_ok());
        assert!(verify(&file, SHA256, &cancel, &bytes).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert!(verify(&file, &digest, &cancel, &bytes).is_err());
    }
    #[test]
    fn catalog_is_fixed_https_with_sha256() {
        assert!(URL.starts_with("https://huggingface.co/ggml-org/"));
        assert_eq!(SHA256.len(), 64);
        assert!(SHA256.bytes().all(|c| c.is_ascii_hexdigit()));
    }
}
