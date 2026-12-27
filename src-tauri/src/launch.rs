use std::cmp::Reverse;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::SystemTime;

use serde::Serialize;
use sobia_lmb::{LaunchPlan, SobiaError, inspect_install, launch_plan};

const LOG_TAIL_BYTES: u64 = 24_000;
const LOG_OUTPUT_CHARS: usize = 12_000;
const ALLOWED_LOGS: &[&str] = &[
    "logs/play.log.err",
    "logs/play.log",
    "logs/launcher.log",
    "larp-startup.log",
];

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchStatus {
    pub phase: &'static str,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
    pub root: Option<String>,
}

impl Default for LaunchStatus {
    fn default() -> Self {
        Self {
            phase: "idle",
            exit_code: None,
            error: None,
            root: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct LaunchManager {
    state: Arc<Mutex<LaunchStatus>>,
}

impl LaunchManager {
    pub fn status(&self) -> LaunchStatus {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    #[must_use]
    pub fn is_running(&self) -> bool {
        self.status().phase == "running"
    }

    pub(crate) fn begin(&self, root: &str) -> Result<(), ()> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.phase == "running" {
            return Err(());
        }
        *state = LaunchStatus {
            phase: "running",
            exit_code: None,
            error: None,
            root: Some(root.to_owned()),
        };
        Ok(())
    }

    fn record_exit(&self, exit_code: Option<i32>, error: Option<String>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let success = error.is_none() && exit_code == Some(0);
        state.phase = if success { "exited" } else { "failed" };
        state.exit_code = exit_code;
        state.error = error;
    }

    fn fail_before_start(&self, message: String) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.phase = "failed";
        state.exit_code = None;
        state.error = Some(message);
    }
}

#[derive(Debug)]
pub enum LaunchStartError {
    Plan(SobiaError),
    AlreadyRunning,
    Spawn(String),
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchLogExcerpt {
    pub file: String,
    pub content: String,
}

/// Start the official LMB headless launcher and watch it without showing a
/// console or native launcher window.
pub fn start(manager: &LaunchManager, root: &str) -> Result<LaunchStatus, LaunchStartError> {
    let install = inspect_install(Path::new(root));
    if !install.supported {
        return Err(LaunchStartError::Plan(SobiaError::LaunchUnavailable {
            reason: install.read_only_reason.unwrap_or_else(|| {
                "Sobia only launches installs that match its verified LMB compatibility contract."
                    .into()
            }),
        }));
    }
    let plan = launch_plan(Path::new(root)).map_err(LaunchStartError::Plan)?;
    manager
        .begin(&plan.cwd)
        .map_err(|()| LaunchStartError::AlreadyRunning)?;

    // Create the waiter before the child. If thread creation fails there is no
    // orphaned launcher process; if spawning the launcher fails, dropping the
    // sender lets the waiter exit cleanly.
    let (child_tx, child_rx) = mpsc::channel::<std::process::Child>();
    let waiting = manager.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("sobia-lmb-wait".into())
        .spawn(move || {
            let Ok(mut child) = child_rx.recv() else {
                return;
            };
            record_exit(&waiting, child.wait());
        })
    {
        let message = format!("Sobia could not start its process watcher: {error}");
        manager.fail_before_start(message.clone());
        return Err(LaunchStartError::Spawn(message));
    }

    let child = match spawn(&plan) {
        Ok(child) => child,
        Err(error) => {
            let message = format!("Sobia could not start LMB's headless launcher: {error}");
            manager.fail_before_start(message.clone());
            return Err(LaunchStartError::Spawn(message));
        }
    };
    if let Err(returned) = child_tx.send(child) {
        // The waiter disappeared before accepting the child. Never leave a
        // live launcher untracked; reclaim and stop it before reporting.
        let mut child = returned.0;
        let _ = child.kill();
        let _ = child.wait();
        let message =
            "Sobia's launch watcher stopped unexpectedly; LMB was not left running.".to_owned();
        manager.fail_before_start(message.clone());
        return Err(LaunchStartError::Spawn(message));
    }
    Ok(manager.status())
}

fn record_exit(manager: &LaunchManager, outcome: std::io::Result<std::process::ExitStatus>) {
    match outcome {
        Ok(status) if status.success() => manager.record_exit(status.code(), None),
        Ok(status) => {
            let code = status.code();
            let message = code.map_or_else(
                || "LMB closed without a normal exit code. Check the launch log.".to_owned(),
                |code| format!("LMB exited with code {code}. Check the launch log for the cause."),
            );
            manager.record_exit(code, Some(message));
        }
        Err(error) => manager.record_exit(
            None,
            Some(format!("Sobia lost track of the LMB process: {error}")),
        ),
    }
}

fn spawn(plan: &LaunchPlan) -> std::io::Result<std::process::Child> {
    let mut command = Command::new(&plan.program);
    command
        .args(&plan.args)
        .current_dir(&plan.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: --play skips the native UI anyway, and this also
        // ensures no console window can flash.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.spawn()
}

/// Return a bounded, read-only excerpt from the newest known LMB log.
pub fn read_log(root: &Path) -> Option<LaunchLogExcerpt> {
    let mut candidates: Vec<(SystemTime, String, File)> = Vec::new();
    for relative in ALLOWED_LOGS {
        let Some(path) = safe_log_path(root, relative) else {
            continue;
        };
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let Ok(metadata) = file.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        candidates.push((modified, (*relative).to_owned(), file));
    }
    candidates.sort_by_key(|left| Reverse(left.0));
    for (_, file, handle) in candidates {
        if let Ok(content) = read_tail(handle)
            && !content.trim().is_empty()
        {
            return Some(LaunchLogExcerpt { file, content });
        }
    }
    None
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn safe_log_path(root: &Path, relative: &str) -> Option<PathBuf> {
    let canonical_root = fs::canonicalize(root).ok()?;
    let mut path = root.to_path_buf();
    for component in relative.split('/') {
        if component.is_empty() || component == "." || component == ".." {
            return None;
        }
        path.push(component);
        let metadata = fs::symlink_metadata(&path).ok()?;
        if is_link(&metadata) {
            return None;
        }
    }
    let canonical_file = fs::canonicalize(&path).ok()?;
    canonical_file.starts_with(&canonical_root).then_some(path)
}

fn read_tail(mut file: File) -> io::Result<String> {
    let tail_bytes = usize::try_from(LOG_TAIL_BYTES).expect("log tail window fits in memory");
    let length = file.metadata()?.len();
    let mut start = length.saturating_sub(LOG_TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::with_capacity(tail_bytes);
    file.take(LOG_TAIL_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() > tail_bytes {
        // The file grew after its metadata was read. Retain only the bounded
        // window and treat the first surviving line as partial.
        let excess = bytes.len() - tail_bytes;
        bytes.drain(..excess);
        start = 1;
    }
    if start > 0 {
        // Drop a possibly partial first line rather than starting mid-word.
        if let Some(newline) = bytes.iter().position(|byte| *byte == b'\n') {
            bytes.drain(..=newline);
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    let excerpt: String = text
        .chars()
        .rev()
        .take(LOG_OUTPUT_CHARS)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    Ok(excerpt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manager_allows_only_one_running_launch_and_records_outcomes() {
        let manager = LaunchManager::default();
        assert_eq!(manager.status().phase, "idle");
        manager.begin("C:\\fixture").unwrap();
        assert_eq!(manager.status().phase, "running");
        assert!(manager.begin("C:\\fixture").is_err());

        manager.record_exit(Some(0), None);
        assert_eq!(manager.status().phase, "exited");
        assert_eq!(manager.status().exit_code, Some(0));

        manager.begin("C:\\fixture").unwrap();
        manager.record_exit(Some(7), Some("failed".into()));
        assert_eq!(manager.status().phase, "failed");
        assert_eq!(manager.status().exit_code, Some(7));
    }

    #[test]
    fn start_refuses_an_unverified_folder_without_touching_process_state() {
        let directory = tempfile::tempdir().unwrap();
        let manager = LaunchManager::default();
        let error = start(&manager, &directory.path().to_string_lossy()).unwrap_err();
        assert!(matches!(
            error,
            LaunchStartError::Plan(SobiaError::LaunchUnavailable { .. })
        ));
        assert_eq!(manager.status().phase, "idle");
    }

    #[test]
    fn a_real_stub_launcher_receives_only_play_from_its_own_folder_and_reports_both_outcomes() {
        use std::time::{Duration, Instant};

        fn wait_for_outcome(manager: &LaunchManager) -> LaunchStatus {
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                let status = manager.status();
                if status.phase != "running" {
                    return status;
                }
                assert!(Instant::now() < deadline, "stub launcher did not finish");
                std::thread::sleep(Duration::from_millis(25));
            }
        }

        let directory = tempfile::tempdir().unwrap();
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/demo-lmb.toml"),
            directory.path().join("lmb.toml"),
        )
        .unwrap();
        fs::write(
            directory.path().join("release-manifest.json"),
            r#"{"version":"0.9.1"}"#,
        )
        .unwrap();
        fs::write(directory.path().join("stub-mode.txt"), "ok 450 0").unwrap();
        let source = directory.path().join("stub.rs");
        fs::write(
            &source,
            r#"use std::{env, fs, thread, time::Duration};
fn main() {
    let cwd = env::current_dir().unwrap();
    let args = env::args().skip(1).collect::<Vec<_>>().join(" ");
    let mode = fs::read_to_string(cwd.join("stub-mode.txt")).unwrap();
    let parts = mode.split_whitespace().collect::<Vec<_>>();
    let delay: u64 = parts[1].parse().unwrap();
    let code: i32 = parts[2].parse().unwrap();
    fs::write(cwd.join("launch-proof.txt"), format!("args={args}\ncwd={}\n", cwd.display())).unwrap();
    thread::sleep(Duration::from_millis(delay));
    if code != 0 {
        fs::create_dir_all(cwd.join("logs")).unwrap();
        fs::write(cwd.join("logs").join("play.log.err"), "synthetic stub failure diagnostic\n").unwrap();
    }
    std::process::exit(code);
}
"#,
        )
        .unwrap();
        let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let compilation = Command::new(compiler)
            .arg("--edition=2021")
            .arg("-O")
            .arg(&source)
            .arg("-o")
            .arg(directory.path().join("larp-launcher.exe"))
            .output()
            .unwrap();
        assert!(
            compilation.status.success(),
            "stub compilation failed: {}",
            String::from_utf8_lossy(&compilation.stderr)
        );

        let manager = LaunchManager::default();
        let root = directory.path().to_string_lossy();
        let first = start(&manager, &root).unwrap();
        assert_eq!(first.root.as_deref(), Some(root.as_ref()));
        let success = wait_for_outcome(&manager);
        assert_eq!(success.phase, "exited");
        assert_eq!(success.exit_code, Some(0));

        let proof = fs::read_to_string(directory.path().join("launch-proof.txt")).unwrap();
        assert!(proof.contains("args=--play"));
        let observed_cwd = proof
            .lines()
            .find_map(|line| line.strip_prefix("cwd="))
            .unwrap();
        assert_eq!(
            fs::canonicalize(observed_cwd).unwrap(),
            fs::canonicalize(directory.path()).unwrap()
        );

        fs::write(directory.path().join("stub-mode.txt"), "fail 60 17").unwrap();
        start(&manager, &root).unwrap();
        let failure = wait_for_outcome(&manager);
        assert_eq!(failure.phase, "failed");
        assert_eq!(failure.exit_code, Some(17));
        assert!(failure.error.unwrap().contains("code 17"));
        let excerpt = read_log(directory.path()).unwrap();
        assert_eq!(excerpt.file, "logs/play.log.err");
        assert!(
            excerpt
                .content
                .contains("synthetic stub failure diagnostic")
        );
    }

    #[test]
    fn log_reader_ignores_unknown_files_and_reads_bounded_known_tails() {
        let directory = tempfile::tempdir().unwrap();
        fs::create_dir_all(directory.path().join("logs")).unwrap();
        fs::write(directory.path().join("secret.log"), b"do not read").unwrap();
        assert!(read_log(directory.path()).is_none());
        fs::write(
            directory.path().join("logs").join("play.log"),
            "line one\nline two\n".as_bytes(),
        )
        .unwrap();
        let excerpt = read_log(directory.path()).unwrap();
        assert_eq!(excerpt.file, "logs/play.log");
        assert!(excerpt.content.contains("line two"));
        assert!(!excerpt.content.contains("do not read"));
    }

    #[test]
    fn a_log_larger_than_the_tail_window_still_returns_a_small_excerpt() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(
            directory.path().join("larp-startup.log"),
            format!("header\n{}\nfinal line\n", "x".repeat(30_000)),
        )
        .unwrap();
        let excerpt = read_log(directory.path()).unwrap();
        assert!(excerpt.content.contains("final line"));
        assert!(excerpt.content.len() <= LOG_OUTPUT_CHARS);
        assert!(excerpt.content.chars().count() <= LOG_OUTPUT_CHARS);
        assert!(!excerpt.content.contains("header"));
    }

    #[test]
    fn log_reader_rejects_traversal_and_symlinked_candidates() {
        let directory = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir_all(directory.path().join("logs")).unwrap();
        let private = outside.path().join("private.log");
        fs::write(&private, "private content must not be read").unwrap();
        assert!(safe_log_path(directory.path(), "../private.log").is_none());
        assert!(safe_log_path(directory.path(), "logs/../../private.log").is_none());

        let link = directory.path().join("logs").join("play.log");
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&private, &link).is_ok();
        #[cfg(not(windows))]
        let linked = std::os::unix::fs::symlink(&private, &link).is_ok();
        if linked {
            assert!(safe_log_path(directory.path(), "logs/play.log").is_none());
            assert!(read_log(directory.path()).is_none());
        }
    }
}
