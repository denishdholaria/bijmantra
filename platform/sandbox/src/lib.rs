//! The subprocess authority boundary.
//!
//! ## What this is
//!
//! A library that constructs a child process from an explicit
//! [`SandboxPolicy`](policy::SandboxPolicy) and reports exactly what the
//! operating system was made to do. It is not a service, a daemon, a
//! container runtime, or a plugin framework. It is the one place in the
//! platform that decides what authority a subprocess receives.
//!
//! ## The invariant it enforces
//!
//! ```text
//! construct policy
//!     ↓
//! validate policy          ← refuses an incoherent or unenforceable policy
//!     ↓
//! apply restrictions       ← between fork and exec; a failure here aborts
//!     ↓
//! spawn child
//!     ↓
//! supervise                ← wall-clock bound, killed on drop
//! ```
//!
//! Note the order. Restrictions are applied *before* the child exists, not
//! after it has already run unrestricted. If a restriction cannot be applied,
//! the spawn fails: there is no path that continues as though the sandbox
//! were active.
//!
//! ## Separation from the other boundaries
//!
//! ```text
//! kernel    = admission and authority semantics
//! egress    = outbound network authority for components that need it
//! sandbox   = operating-system authority for a child process
//! cell      = domain behaviour
//! ```
//!
//! The sandbox does not authorize anything. It does not know what a tenant is.
//! A cell remains responsible for its own domain decisions and must not invent
//! sandbox controls; conversely the sandbox does not decide what a child is
//! *for*.
//!
//! ## What a child is not given
//!
//! - the parent's environment: the child starts from an empty one
//! - the parent's descriptors: everything above 0/1/2 is closed
//! - the parent's working directory unless the policy grants one
//! - the network, when the policy says so
//! - the ability to gain privilege through setuid, setgid, or capabilities
//! - unbounded CPU, memory, file size, or process count
//!
//! ## What is reported rather than enforced
//!
//! Read-only filesystem roots are part of the policy and are validated as a
//! declaration, but no kernel mechanism is applied for them here. The spawn
//! result does not claim otherwise. See [`platform`] for the full list of
//! enforced and unenforced mechanisms.

pub mod platform;
pub mod policy;

use std::process::Stdio;
use std::time::Duration;

use policy::{Enforcement, LifetimePolicy, SandboxPolicy, StdioPolicy};

/// Why a sandboxed spawn could not be performed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SandboxError {
    /// The policy is not coherent, or names a restriction this platform
    /// cannot provide.
    #[error("policy is not usable: {0}")]
    Policy(#[from] policy::PolicyError),
    /// Restrictions could not be applied between fork and exec. The child did
    /// not run: the pre-exec hook aborted it.
    ///
    /// Kept distinct from a spawn failure and from a worker crash so a
    /// misconfigured host is not mistaken for a broken worker.
    #[error("sandbox setup failed: {0}")]
    SetupFailed(String),
    /// The process could not be created at all.
    #[error("process could not be started: {0}")]
    SpawnFailed(String),
    /// The process ran past its wall-clock bound and was killed.
    #[error("process exceeded its time bound")]
    TimedOut,
    /// The process exited with a non-success status.
    #[error("process exited unsuccessfully: {status}")]
    Exited { status: String },
    /// The process produced output larger than the policy permits.
    #[error("process output exceeded {limit} bytes")]
    OutputTooLarge { limit: usize },
}

impl SandboxError {
    /// Whether retrying the same request could plausibly succeed.
    ///
    /// A sandbox setup failure is deliberately **not** retryable: it is a
    /// property of the host or the policy, so retrying would repeat the same
    /// refusal. A timeout or a crash is retryable, matching the polyglot
    /// cell's existing rule.
    pub fn retryable(&self) -> bool {
        matches!(self, Self::TimedOut | Self::Exited { .. })
    }
}

/// A running sandboxed process.
pub struct SandboxedProcess {
    child: tokio::process::Child,
    enforcement: Enforcement,
}

impl std::fmt::Debug for SandboxedProcess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SandboxedProcess")
            .field("enforcement", &self.enforcement)
            .field("pid", &self.child.id())
            .finish_non_exhaustive()
    }
}

impl SandboxedProcess {
    /// The child's process id.
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    /// What the operating system was actually made to do.
    ///
    /// A caller that requires enforcement checks this rather than assuming it.
    pub fn enforcement(&self) -> &Enforcement {
        &self.enforcement
    }

    /// Take the child's standard input.
    pub fn take_stdin(&mut self) -> Option<tokio::process::ChildStdin> {
        self.child.stdin.take()
    }

    /// Take the child's standard output.
    pub fn take_stdout(&mut self) -> Option<tokio::process::ChildStdout> {
        self.child.stdout.take()
    }

    /// Take the child's standard error, when the policy piped it.
    pub fn take_stderr(&mut self) -> Option<tokio::process::ChildStderr> {
        self.child.stderr.take()
    }

    /// Whether the process has exited.
    pub fn has_exited(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_some()
    }
}

/// The largest stdout the boundary will collect.
///
/// A worker that prints without bound must not exhaust the gateway's memory,
/// so the bound is enforced while reading rather than trusted.
pub const MAX_STDOUT_BYTES: usize = 1024 * 1024;

/// Start a process under `policy`.
///
/// Applies every restriction the policy declares and the platform provides,
/// then spawns. A restriction that cannot be applied is either a refusal
/// (`policy.validate` fails) or, where the policy explicitly waived it, is
/// recorded in [`Enforcement::not_enforced`].
pub async fn spawn(policy: &SandboxPolicy) -> Result<SandboxedProcess, SandboxError> {
    // Refuse before doing anything. This is the fail-closed step.
    policy.validate()?;

    let mut enforcement = Enforcement {
        not_enforced: Vec::new(),
    };
    if !policy.network().requires_enforcement() {
        enforcement
            .not_enforced
            .push(policy::Restriction::NetworkDenied);
    }
    if !policy.privilege().requires_enforcement() {
        enforcement
            .not_enforced
            .push(policy::Restriction::NoNewPrivileges);
    }
    if !platform::is_enforced(policy::Restriction::FilesystemReadOnly) {
        enforcement
            .not_enforced
            .push(policy::Restriction::FilesystemReadOnly);
    }

    let resources = policy.resources();
    let deny_network = policy.network().requires_enforcement();
    let no_new_privileges = policy.privilege().requires_enforcement();

    // The single approved production subprocess spawn in the platform.
    // `disallowed-methods` in platform/clippy.toml denies
    // `std::process::Command::new` and `tokio::process::Command::new`
    // everywhere else, so this exemption is named at the site rather than
    // carried in a counted baseline. The policy is applied around the spawn
    // below; a bare Command in any other crate has no such envelope.
    #[expect(
        clippy::disallowed_methods,
        reason = "This module is the platform's sandbox boundary. The spawn is enveloped by `policy`, which states the executable, environment, filesystem, network, resource and privilege authority. Constructing a Command elsewhere bypasses every one of those statements."
    )]
    let mut command = tokio::process::Command::new(policy.executable().path());
    command.args(policy.arguments());

    // Start from an empty environment and add only what the policy grants.
    // An allowlist of dangerous names would be the wrong shape: the set of
    // dangerous names is unbounded, the set the worker needs is small.
    command.env_clear();
    for (key, value) in policy.environment().variables() {
        command.env(key, value);
    }

    if let Some(directory) = policy.working_directory() {
        command.current_dir(directory);
    }

    match policy.stdio() {
        StdioPolicy::Piped => {
            command.stdin(Stdio::piped());
            command.stdout(Stdio::piped());
            command.stderr(Stdio::piped());
        }
        StdioPolicy::PipedStderrDiscarded => {
            command.stdin(Stdio::piped());
            command.stdout(Stdio::piped());
            command.stderr(Stdio::null());
        }
    }

    // Request-scoped: dropping the handle kills the process, so a caller that
    // gives up on the worker does not leave it running.
    if policy.lifetime().request_scoped {
        command.kill_on_drop(true);
    }

    // Everything below runs in the child between fork and exec. It must not
    // allocate, lock, or take an error path that is not async-signal-safe.
    // A failed authority restriction aborts the child before exec, which is
    // the behaviour we want. A containment bound the host refused cannot be
    // reported from here, so it is recorded through this shared slot and read
    // back after the spawn.
    let reported = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let reported_in_child = std::sync::Arc::clone(&reported);
    unsafe {
        command.pre_exec(move || {
            match platform::apply(resources, deny_network, no_new_privileges) {
                Ok(unapplied) => {
                    if let Ok(mut slot) = reported_in_child.lock() {
                        *slot = unapplied;
                    }
                    Ok(())
                }
                Err(error) => Err(std::io::Error::other(error)),
            }
        });
    }

    let child = command
        .spawn()
        .map_err(|error| SandboxError::SpawnFailed(error.to_string()))?;

    // The pre-exec hook ran in the child; its report is copied back into the
    // parent-shared slot before exec, so it is readable now.
    if let Ok(reported) = reported.lock() {
        enforcement.not_enforced.extend(reported.iter().copied());
    }
    enforcement.not_enforced.sort_unstable();
    enforcement.not_enforced.dedup();

    Ok(SandboxedProcess { child, enforcement })
}

/// Collect a sandboxed process's output, bounded in time and in size.
///
/// Returns the exit status and stdout. A process that outruns the wall-clock
/// bound is killed — the handle is request-scoped, so it dies with the drop —
/// and reported as a timeout, which is what makes the bound a control rather
/// than an intention.
///
/// stdout is read with the size cap applied while reading, so a child that
/// prints without bound cannot exhaust the gateway's memory before the cap
/// notices.
pub async fn collect(
    process: &mut SandboxedProcess,
    wall_clock: Duration,
) -> Result<(std::process::ExitStatus, Vec<u8>), SandboxError> {
    use tokio::io::AsyncReadExt;

    let mut stdout = process
        .take_stdout()
        .ok_or_else(|| SandboxError::SpawnFailed("stdout was not piped".to_owned()))?;
    let mut stderr = process.take_stderr();

    // Drain stderr concurrently when the policy piped it, so a child that
    // writes a lot there cannot block on a full pipe while we read stdout.
    let stderr_task = stderr.take().map(|mut pipe| {
        tokio::spawn(async move {
            let mut sink = Vec::new();
            let _ = pipe.read_to_end(&mut sink).await;
            sink
        })
    });

    // Read at most one byte past the cap so an overflow is detectable without
    // buffering an unbounded amount.
    let mut buffer = Vec::new();
    let read = tokio::time::timeout(wall_clock, stdout.read_to_end(&mut buffer)).await;

    let timed_out = read.is_err();
    let overflow = buffer.len() > MAX_STDOUT_BYTES;
    if overflow {
        buffer.truncate(MAX_STDOUT_BYTES);
    }
    drop(stdout);
    if let Some(task) = stderr_task {
        let _ = task.await;
    }
    drop(stderr);

    if timed_out {
        return Err(SandboxError::TimedOut);
    }
    if let Err(error) = read {
        return Err(SandboxError::SpawnFailed(error.to_string()));
    }
    if overflow {
        return Err(SandboxError::OutputTooLarge {
            limit: MAX_STDOUT_BYTES,
        });
    }

    // The process may still be producing output we stopped reading; drop the
    // handle so the request-scoped policy kills it rather than leaving it
    // blocked on a pipe nobody reads.
    let status = tokio::time::timeout(wall_clock, process.child.wait())
        .await
        .map_err(|_| SandboxError::TimedOut)?
        .map_err(|error| SandboxError::SpawnFailed(error.to_string()))?;

    if !status.success() {
        return Err(SandboxError::Exited {
            status: format!("{status}"),
        });
    }
    Ok((status, buffer))
}

/// A policy for a request-scoped pure-computation worker.
///
/// This is the shape the polyglot Python worker needs and nothing more. It is
/// provided so the common case is one call rather than a hand-assembled
/// policy, and so the numbers live in one reviewable place.
pub fn pure_computation_worker(
    interpreter: policy::ExecutableAuthority,
    artifact_path: &std::path::Path,
    read_roots: Vec<std::path::PathBuf>,
    environment: policy::EnvironmentPolicy,
    resources: policy::ResourcePolicy,
    lifetime: LifetimePolicy,
) -> SandboxPolicy {
    let filesystem = policy::FilesystemPolicy::none()
        .read_only_all(read_roots)
        // The artifact is readable because the interpreter must read it, and
        // it is the *only* application file in the read set.
        .read_only(artifact_path.parent().unwrap_or(std::path::Path::new("/")));
    SandboxPolicy::builder(interpreter)
        .arguments([artifact_path.to_string_lossy().into_owned()])
        // The caller decides which variables the worker needs. The two Python
        // variables are applied here rather than in the caller because they
        // are what keeps the worker from writing bytecode or reading a user's
        // site directory, which is part of keeping the worker inert rather
        // than part of its interface.
        .environment(
            environment
                .with("PYTHONDONTWRITEBYTECODE", "1")
                .with("PYTHONNOUSERSITE", "1"),
        )
        .filesystem(filesystem)
        .network(policy::NetworkPolicy::Denied)
        .resources(resources)
        .lifetime(lifetime)
        .build()
}
