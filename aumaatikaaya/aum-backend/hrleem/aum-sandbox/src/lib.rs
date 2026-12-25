//! Sandbox capability: OS-level process isolation.
//!
//! Owner: BijMantra contributors.

#![warn(missing_docs)]
/// Re-exports of sandbox domain contracts.
pub mod interface;

use aum_contracts::{ContractError, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

#[derive(Debug, Clone)]
/// Configuration for sandboxed command execution.
pub struct SandboxConfig {
    /// Execution timeout.
    pub timeout: Duration,
    /// Working directory for the command.
    pub working_dir: Option<PathBuf>,
    /// Environment variables.
    pub env: BTreeMap<String, String>,
    /// Whether to clear the environment.
    pub clear_env: bool,
    /// Allowed file paths.
    pub allowed_paths: Vec<PathBuf>,
    /// Denied file paths.
    pub denied_paths: Vec<PathBuf>,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(30),
            working_dir: None,
            env: BTreeMap::new(),
            clear_env: true,
            allowed_paths: Vec::new(),
            denied_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
/// Result of a sandboxed command execution.
pub struct SandboxResult {
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
    /// Exit code of the process.
    pub exit_code: Option<i32>,
    /// Whether the command timed out.
    pub timed_out: bool,
}

/// Check if a command is allowed in the sandbox.
pub fn sandboxed_command_allowed(cmd: &str) -> bool {
    !cmd.trim().is_empty() && !cmd.contains("..")
}

/// Check if a path is allowed.
pub fn path_allowed(path: &Path, allowed: &[PathBuf], denied: &[PathBuf]) -> bool {
    if denied
        .iter()
        .any(|denied_path| path.starts_with(denied_path))
    {
        return false;
    }
    if allowed.is_empty() {
        return true;
    }
    allowed
        .iter()
        .any(|allowed_path| path.starts_with(allowed_path))
}

/// Runner for sandboxed commands.
pub struct SandboxRunner {
    config: SandboxConfig,
}

impl Default for SandboxRunner {
    fn default() -> Self {
        Self::new(SandboxConfig::default())
    }
}

impl SandboxRunner {
    /// Create a new sandbox runner.
    pub fn new(config: SandboxConfig) -> Self {
        Self { config }
    }

    /// Run a command in the sandbox.
    pub async fn run(&self, program: &str, args: &[&str]) -> Result<SandboxResult> {
        if program.trim().is_empty() {
            return Err(ContractError::Invalid("program must not be empty".into()));
        }
        if !sandboxed_command_allowed(program) {
            return Err(ContractError::Invalid(
                "program failed sandbox validation".into(),
            ));
        }
        for arg in args {
            if arg.contains("..") {
                return Err(ContractError::Invalid(
                    "argument failed sandbox validation".into(),
                ));
            }
        }

        let mut command = tokio::process::Command::new(program);
        command.args(args);
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());
        if self.config.clear_env {
            command.env_clear();
        }
        for (key, value) in &self.config.env {
            command.env(key, value);
        }
        if let Some(dir) = &self.config.working_dir {
            if !path_allowed(dir, &self.config.allowed_paths, &self.config.denied_paths) {
                return Err(ContractError::Invalid(
                    "working directory is not allowed".into(),
                ));
            }
            command.current_dir(dir);
        }

        let mut child = command
            .spawn()
            .map_err(|e| ContractError::Internal(e.to_string()))?;

        let stdout_task = child.stdout.take().map(|r| tokio::spawn(read_to_end(r)));
        let stderr_task = child.stderr.take().map(|r| tokio::spawn(read_to_end(r)));

        let wait = tokio::time::timeout(self.config.timeout, child.wait()).await;
        let timed_out = wait.is_err();
        let status = if timed_out {
            let _ = child.kill().await;
            None
        } else {
            Some(
                wait.unwrap()
                    .map_err(|e| ContractError::Internal(e.to_string()))?,
            )
        };

        let stdout = join_task(stdout_task).await;
        let stderr = join_task(stderr_task).await;

        Ok(SandboxResult {
            stdout: String::from_utf8_lossy(&stdout).to_string(),
            stderr: String::from_utf8_lossy(&stderr).to_string(),
            exit_code: status.and_then(|s| s.code()),
            timed_out,
        })
    }
}

async fn read_to_end<R>(mut reader: R) -> Vec<u8>
where
    R: tokio::io::AsyncRead + Unpin,
{
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::new();
    let _ = reader.read_to_end(&mut buf).await;
    buf
}

async fn join_task(task: Option<tokio::task::JoinHandle<Vec<u8>>>) -> Vec<u8> {
    match task {
        Some(handle) => handle.await.unwrap_or_default(),
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn runs_echo() {
        let runner = SandboxRunner::default();
        let res = runner.run("echo", &["hello"]).await.unwrap();
        assert_eq!(res.stdout.trim(), "hello");
        assert_eq!(res.exit_code, Some(0));
        assert!(!res.timed_out);
    }

    #[tokio::test]
    async fn rejects_traversal() {
        let runner = SandboxRunner::default();
        assert!(runner.run("../bin/sh", &[]).await.is_err());
    }

    #[tokio::test]
    async fn times_out() {
        let cfg = SandboxConfig {
            timeout: Duration::from_millis(10),
            ..Default::default()
        };
        let runner = SandboxRunner::new(cfg);
        let res = runner.run("sleep", &["1"]).await.unwrap();
        assert!(res.timed_out);
    }

    #[test]
    fn path_allowlist() {
        let allowed = vec![PathBuf::from("/tmp/allowed")];
        let denied = vec![PathBuf::from("/tmp/allowed/secret")];
        assert!(path_allowed(
            Path::new("/tmp/allowed/data"),
            &allowed,
            &denied
        ));
        assert!(!path_allowed(Path::new("/tmp/other"), &allowed, &denied));
        assert!(!path_allowed(
            Path::new("/tmp/allowed/secret/file"),
            &allowed,
            &denied
        ));
        assert!(path_allowed(Path::new("/anywhere"), &[], &[]));
    }

    #[tokio::test]
    async fn working_dir_must_be_allowed() {
        let cfg = SandboxConfig {
            working_dir: Some(PathBuf::from("/tmp/not-allowed")),
            allowed_paths: vec![PathBuf::from("/tmp/allowed")],
            ..Default::default()
        };
        let runner = SandboxRunner::new(cfg);
        assert!(runner.run("echo", &["hi"]).await.is_err());
    }
}
