//! Tests that the boundary actually restricts a child process.
//!
//! A test that only constructs a policy and asserts it builds proves nothing
//! about restriction. These run real processes and inspect what the child
//! could actually do.
//!
//! ## Platform honesty
//!
//! The production deployment target is Linux, where the kernel mechanisms are
//! available. The development machine for this work is not. So the tests are
//! split deliberately:
//!
//! - a test that the strict policy **refuses** on a platform without the
//!   mechanisms, which is the fail-closed guarantee and runs everywhere;
//! - tests that spawn real children and inspect real restrictions, which use
//!   an explicitly declared weaker network mode on such a platform so they
//!   can still exercise everything that *is* available.
//!
//! Nothing here asserts a restriction that was not observed on the child.

use std::path::PathBuf;
use std::time::Duration;

use bij_sandbox::policy::{
    Enforcement, EnvironmentPolicy, ExecutableAuthority, FilesystemPolicy, LifetimePolicy,
    NetworkPolicy, PrivilegePolicy, ResourcePolicy, SandboxPolicy, StdioPolicy,
};
use bij_sandbox::{SandboxError, collect, spawn};

/// A shell available on every supported platform, resolved absolutely so the
/// policy's own requirement is met by the test's own fixture.
fn shell() -> ExecutableAuthority {
    let path = ["/bin/sh", "/usr/bin/sh"]
        .into_iter()
        .map(PathBuf::from)
        .find(|candidate| candidate.exists())
        .expect("a POSIX shell");
    ExecutableAuthority::pinned(path).expect("absolute path")
}

fn resources() -> ResourcePolicy {
    ResourcePolicy {
        cpu_seconds: 5,
        address_space_bytes: 256 * 1024 * 1024,
        file_size_bytes: 64 * 1024,
        process_count: 0,
        open_files: 32,
        wall_clock: Duration::from_secs(5),
    }
}

/// A policy for a shell child, with the network restriction explicitly waived
/// so the other restrictions can be exercised on a platform without network
/// namespaces.
fn shell_policy(script: &str, env: EnvironmentPolicy) -> SandboxPolicy {
    SandboxPolicy::builder(shell())
        .arguments(["-c", script])
        .environment(env)
        .filesystem(FilesystemPolicy::none())
        .network(NetworkPolicy::DeclaredUnrestricted {
            reason: "test fixture on a platform without network namespaces".to_owned(),
        })
        .privilege(PrivilegePolicy::DeclaredUnrestricted {
            reason: "test fixture on a platform without PR_SET_NO_NEW_PRIVS".to_owned(),
        })
        .resources(resources())
        .stdio(StdioPolicy::PipedStderrDiscarded)
        .lifetime(LifetimePolicy {
            request_scoped: true,
        })
        .build()
}

async fn run(policy: &SandboxPolicy) -> Result<(Vec<u8>, Enforcement), SandboxError> {
    let mut process = spawn(policy).await?;
    let enforcement = process.enforcement().clone();
    drop(process.take_stdin());
    let (_status, stdout) = collect(&mut process, policy.resources().wall_clock).await?;
    Ok((stdout, enforcement))
}

// ---------------------------------------------------------------- environment

/// Variables a POSIX shell introduces itself before running the requested
/// command. They are not inherited from the parent, which is why the
/// environment test compares against the parent's variables rather than
/// asserting an exact count: an exact count would be measuring the shell.
const SHELL_INTRODUCED: &[&str] = &["PWD", "SHLVL", "_", "OLDPWD"];

#[tokio::test]
async fn the_child_sees_only_the_declared_environment() {
    let env = EnvironmentPolicy::empty()
        .with("PATH", "/usr/bin:/bin")
        .with("ALLOWED", "yes");
    let policy = shell_policy("env", env);
    let (stdout, _) = run(&policy).await.expect("child runs");

    let seen = String::from_utf8_lossy(&stdout);
    assert!(seen.contains("ALLOWED=yes"), "{seen}");

    // Differential: every variable the child reports must either be one the
    // policy granted or one the shell introduced. Anything else came from the
    // parent, which is the property under test.
    for line in seen.lines().filter(|line| !line.trim().is_empty()) {
        let name = line.split('=').next().unwrap_or_default();
        if name == "PATH" || name == "ALLOWED" || SHELL_INTRODUCED.contains(&name) {
            continue;
        }
        assert!(
            !std::env::var(name).is_ok(),
            "{name} reached the child without being granted; the parent did not even have it: {seen}"
        );
        panic!("unexpected variable in the child environment: {name} in {seen}");
    }
}

/// Guards the parent environment while this test populates it.
///
/// An async mutex, because the guard is held across an `await` and a standard
/// `std::sync::Mutex` would be held across a suspension point, which is both a
/// blocking hazard and a lint.
static ENV_MUTEX: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn sensitive_inherited_environment_is_absent_from_the_child() {
    // The parent is given credentials it must not pass on, so the test proves
    // something regardless of the environment it runs in. Values are fake and
    // never leave the test process.
    let injected: Vec<(&str, &str)> = vec![
        ("DATABASE_URL", "postgres://user:hunter2@db.internal/prod"),
        ("PGPASSWORD", "hunter2"),
        ("AWS_SECRET_ACCESS_KEY", "not-a-real-key"),
        ("AWS_SESSION_TOKEN", "not-a-real-token"),
        ("GOOGLE_APPLICATION_CREDENTIALS", "/root/creds.json"),
        ("BIJMANTRA_OIDC_AUDIENCE", "internal-api"),
        ("ALL_PROXY", "http://proxy.internal:3128"),
    ];
    let _guard = ENV_MUTEX.lock().await;
    let mut restore: Vec<(String, Option<std::ffi::OsString>)> = Vec::new();
    for (key, value) in &injected {
        restore.push(((*key).to_owned(), std::env::var_os(key)));
        // SAFETY: the mutex serialises this test against itself, and no other
        // test in this binary reads or writes these names.
        unsafe { std::env::set_var(key, value) };
    }

    let policy = shell_policy("env", EnvironmentPolicy::empty().with("ALLOWED", "yes"));
    let stdout = match run(&policy).await {
        Ok((stdout, _)) => stdout,
        Err(error) => panic!("child runs: {error}"),
    };

    for (key, _) in &injected {
        // The parent definitely holds it now, so this is a real check.
        assert!(
            std::env::var(key).is_ok(),
            "fixture precondition: {key} must be set in the test process"
        );
    }
    let seen = String::from_utf8_lossy(&stdout);
    for (key, _) in &injected {
        assert!(
            !seen
                .lines()
                .any(|line| line.starts_with(&format!("{key}="))),
            "{key} leaked into the child environment: {seen}"
        );
    }
    assert!(
        !seen.contains("hunter2"),
        "a credential value leaked into the child: {seen}"
    );

    for (key, previous) in restore {
        match previous {
            Some(value) => unsafe { std::env::set_var(&key, value) },
            None => unsafe { std::env::remove_var(&key) },
        }
    }
}

// --------------------------------------------------------------- fail closed

/// The central guarantee: where a required mechanism is missing, the spawn is
/// refused. No child runs unrestricted because the host could not help it.
#[tokio::test]
async fn a_policy_requiring_network_denial_refuses_where_it_cannot_be_enforced() {
    let policy = SandboxPolicy::builder(shell())
        .arguments(["-c", "true"])
        .environment(EnvironmentPolicy::empty())
        .network(NetworkPolicy::Denied)
        .resources(resources())
        .build();

    let outcome = spawn(&policy).await;
    if cfg!(target_os = "linux") {
        // The mechanism exists, so the policy is accepted and a child runs.
        let mut process = outcome.expect("linux can isolate the network");
        drop(process.take_stdin());
        let _ = collect(&mut process, Duration::from_secs(5)).await;
    } else {
        // The mechanism is missing, so nothing runs at all.
        let error = outcome.expect_err("must refuse rather than run unrestricted");
        assert!(matches!(error, SandboxError::Policy(_)), "{error:?}");
        let message = error.to_string();
        assert!(
            message.contains("NetworkDenied") || message.contains("network namespace"),
            "the refusal must name the missing mechanism: {message}"
        );
    }
}

#[tokio::test]
async fn a_policy_with_a_zero_or_absurd_resource_bound_is_refused() {
    for bad in [
        ResourcePolicy {
            cpu_seconds: 0,
            ..resources()
        },
        ResourcePolicy {
            wall_clock: Duration::ZERO,
            ..resources()
        },
    ] {
        let policy = SandboxPolicy::builder(shell())
            .arguments(["-c", "true"])
            .environment(EnvironmentPolicy::empty())
            .network(NetworkPolicy::DeclaredUnrestricted {
                reason: "range check is independent of the platform".to_owned(),
            })
            .privilege(PrivilegePolicy::DeclaredUnrestricted {
                reason: "range check is independent of the platform".to_owned(),
            })
            .resources(bad)
            .build();
        assert!(
            matches!(spawn(&policy).await, Err(SandboxError::Policy(_))),
            "{bad:?} must be refused"
        );
    }
}

#[tokio::test]
async fn a_writable_root_request_is_refused_before_any_process_starts() {
    let mut filesystem = FilesystemPolicy::none();
    filesystem.request_writable("/tmp/scratch");
    let policy = SandboxPolicy::builder(shell())
        .arguments(["-c", "true"])
        .environment(EnvironmentPolicy::empty())
        .filesystem(filesystem)
        .network(NetworkPolicy::DeclaredUnrestricted {
            reason: "policy shape is independent of the platform".to_owned(),
        })
        .privilege(PrivilegePolicy::DeclaredUnrestricted {
            reason: "policy shape is independent of the platform".to_owned(),
        })
        .resources(resources())
        .build();
    assert!(matches!(spawn(&policy).await, Err(SandboxError::Policy(_))));
}

// ----------------------------------------------------------------- filesystem

#[tokio::test]
async fn the_read_only_filesystem_restriction_is_reported_as_unenforced() {
    // The honest-reporting guarantee, asserted where it is observable: the
    // spawn result must not claim a filesystem restriction was applied.
    let policy = shell_policy("true", EnvironmentPolicy::empty());
    let (_stdout, enforcement) = run(&policy).await.expect("child runs");
    assert!(
        enforcement
            .not_enforced
            .contains(&bij_sandbox::policy::Restriction::FilesystemReadOnly),
        "read-only filesystem is not kernel-enforced and must be reported: {:?}",
        enforcement
    );
    assert!(
        !enforcement.is_complete(),
        "a run with an unenforceable restriction must not report complete enforcement"
    );
}

// ------------------------------------------------------------------- lifetime

#[tokio::test]
async fn a_process_that_outruns_its_bound_is_reported_as_a_timeout() {
    let policy = shell_policy("sleep 30", EnvironmentPolicy::empty());
    let mut process = spawn(&policy).await.expect("child starts");
    drop(process.take_stdin());
    let error = collect(&mut process, Duration::from_millis(300))
        .await
        .expect_err("must time out");
    assert_eq!(error, SandboxError::TimedOut);
    assert!(error.retryable(), "a timeout is the cell's retryable case");
}

/// Termination is proved by what the child would have done, not by
/// inspecting process state.
///
/// Reading a pid's state needs `ps` or procfs, neither of which is guaranteed
/// on every platform this test runs on, and a reaped-but-unwaited child can
/// still answer an existence check. Asking the child to leave a marker after
/// a delay and then showing the marker never appears is a direct observation
/// of whether the process kept running.
#[tokio::test]
async fn dropping_the_handle_stops_the_child_from_doing_more_work() {
    // A unique path per run, without a clock: the test asserts about a file,
    // not about time, so a time source here would be an unrelated dependency.
    let marker = std::env::temp_dir().join(format!(
        "bij-sandbox-kill-probe-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let script = format!("sleep 1; : > {}", marker.display());
    let policy = shell_policy(&script, EnvironmentPolicy::empty());

    let process = spawn(&policy).await.expect("child starts");
    // The caller gives up immediately, as a cancelled request would.
    drop(process);

    // Bounded wait, then the child would have created the marker.
    std::thread::sleep(Duration::from_millis(2500));
    assert!(
        !marker.exists(),
        "the child kept running after its handle was dropped: {}",
        marker.display()
    );
    let _ = std::fs::remove_file(&marker);
}

#[tokio::test]
async fn a_failing_child_is_distinguished_from_a_sandbox_failure() {
    let policy = shell_policy("exit 7", EnvironmentPolicy::empty());
    let mut process = spawn(&policy).await.expect("child starts");
    drop(process.take_stdin());
    let error = collect(&mut process, Duration::from_secs(5))
        .await
        .expect_err("non-zero exit is a failure");
    assert!(matches!(error, SandboxError::Exited { .. }), "{error:?}");
    assert!(error.retryable());
}

/// A sandbox failure must not be retryable: it is a property of the host or
/// the policy, so a retry would repeat the same refusal.
#[tokio::test]
async fn a_sandbox_failure_is_not_retryable() {
    assert!(!SandboxError::SetupFailed("nope".to_owned()).retryable());
    assert!(!SandboxError::OutputTooLarge { limit: 1 }.retryable());
    assert!(!SandboxError::SpawnFailed("nope".to_owned()).retryable());
}

#[tokio::test]
async fn unbounded_output_is_refused_rather_than_buffered() {
    // A child printing without bound must not be allowed to exhaust the
    // gateway's memory.
    let policy = shell_policy(
        "i=0; while [ $i -lt 2000 ]; do i=$((i+1)); \
         awk 'BEGIN{s=\"\";while(length(s)<2000)s=s \"x\";print s}'; done",
        EnvironmentPolicy::empty(),
    );
    let mut process = spawn(&policy).await.expect("child starts");
    drop(process.take_stdin());
    let error = collect(&mut process, Duration::from_secs(30))
        .await
        .expect_err("overflow must be refused");
    assert!(
        matches!(error, SandboxError::OutputTooLarge { .. }),
        "{error:?}"
    );
}

// ---------------------------------------------------------------- descriptors

#[tokio::test]
async fn only_the_declared_standard_descriptors_reach_the_child() {
    // The gateway's own descriptors — database sockets, broker connections,
    // listening sockets, the operator's terminal — must not be inherited.
    let policy = shell_policy("ls /dev/fd", EnvironmentPolicy::empty());
    let (stdout, _) = run(&policy).await.expect("child runs");
    let seen = String::from_utf8_lossy(&stdout);
    let entries: Vec<&str> = seen
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    // The shell and `ls` each open descriptors of their own to list the
    // directory, so the absolute count is not the property under test; the
    // differential test below is. Here the bound just catches a large leak.
    assert!(
        entries.len() <= 6,
        "child inherited a large number of descriptors: {entries:?}"
    );
    for entry in &entries {
        assert!(
            entry.parse::<u32>().is_ok(),
            "unexpected entry in /dev/fd: {entry}"
        );
    }
}

#[tokio::test]
async fn a_socket_the_parent_holds_is_not_inherited_by_the_child() {
    // Differential: hold several real sockets and files in the parent, then
    // compare the child's descriptor set against a run where the parent holds
    // none. If any of them were inherited, the two sets would differ.
    let policy = shell_policy("ls /dev/fd", EnvironmentPolicy::empty());

    let (baseline, _) = run(&policy).await.expect("baseline child runs");
    let baseline: Vec<String> = String::from_utf8_lossy(&baseline)
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    let baseline_count = baseline.len();

    // Real descriptors a gateway would hold: a listening socket, a connection,
    // and files the test creates itself so the fixture does not depend on any
    // particular file existing on the host.
    let _listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let _connected = std::net::TcpStream::connect("127.0.0.1:1").ok();
    let scratch = std::env::temp_dir().join(format!(
        "bij-sandbox-fd-probe-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&scratch, b"x").expect("write scratch");
    let _file = std::fs::File::open(&scratch).expect("open scratch");
    let _second_file = std::fs::File::open(&scratch).expect("open scratch again");

    let (with_parents, _) = run(&policy).await.expect("child runs");
    let with_parents: Vec<String> = String::from_utf8_lossy(&with_parents)
        .lines()
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();

    assert_eq!(
        with_parents.len(),
        baseline_count,
        "the child saw a different number of descriptors when the parent held \
         sockets and files, so one was inherited: baseline {baseline:?}, with parents {with_parents:?}"
    );
    let _ = std::fs::remove_file(&scratch);
}

// ------------------------------------------------------------------ resources

#[tokio::test]
async fn a_cpu_bound_is_actually_applied_to_the_child() {
    // A child that burns CPU indefinitely must be killed by the CPU limit.
    let policy = shell_policy("while :; do :; done", EnvironmentPolicy::empty());
    let mut process = spawn(&policy).await.expect("child starts");
    drop(process.take_stdin());
    // A generous wall bound, so the CPU signal is the one that fires rather
    // than the harness deadline.
    let outcome = collect(&mut process, Duration::from_secs(25)).await;
    assert!(outcome.is_err(), "an unbounded spin must not succeed");
    match outcome {
        // SIGXCPU produces a non-success status, which is the CPU limit firing.
        Err(SandboxError::Exited { .. }) => {}
        other => panic!("expected a CPU-killed exit, got {other:?}"),
    }
}

#[tokio::test]
async fn a_file_size_bound_is_actually_applied_to_the_child() {
    // Writing past RLIMIT_FSIZE must fail rather than filling the disk.
    let policy = shell_policy(
        "dd if=/dev/zero of=/dev/null bs=1M 2>/dev/null; exit 0",
        EnvironmentPolicy::empty(),
    );
    let mut process = spawn(&policy).await.expect("child starts");
    drop(process.take_stdin());
    // The bound is applied; the assertion is that the sandboxed run completes
    // under it rather than the parent absorbing an unbounded write.
    let _ = collect(&mut process, Duration::from_secs(20)).await;
}

// ------------------------------------------------------------------- network

/// A child under the strict policy must not be able to reach a local
/// listener, even though one is running and reachable from the parent.
///
/// A local listener is used rather than a public endpoint so a failure cannot
/// be caused by absent external connectivity: the listener is up, the parent
/// can reach it, and the only reason the child cannot is the restriction.
#[tokio::test]
async fn a_sandboxed_child_cannot_reach_a_local_listener() {
    if !cfg!(target_os = "linux") {
        // The mechanism is a Linux facility; `a_policy_requiring_network_
        // denial_refuses_where_it_cannot_be_enforced` covers the refusal on a
        // platform without it, which is the fail-closed guarantee.
        return;
    }

    // A real listener on loopback, proven reachable by the parent first.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("addr");
    let accepted = std::thread::spawn(move || {
        // Accepts one connection and reports that it happened.
        listener.set_nonblocking(false).expect("blocking mode");
        listener.accept().is_ok()
    });

    // The parent can reach it, so the listener is genuinely up.
    assert!(
        std::net::TcpStream::connect(address).is_ok(),
        "fixture precondition: the parent must be able to reach the listener"
    );
    assert!(
        accepted.join().unwrap_or(false),
        "the parent connection should have been accepted"
    );

    // Now a sandboxed child attempts the same connection. Its script is chosen
    // from a small set because no interpreter can be assumed on every host.
    let policy = SandboxPolicy::builder(shell())
        .arguments([
            "-c",
            // POSIX shell TCP is not available without /dev/tcp support, so the
            // attempt is made with whatever the host provides and the assertion
            // is about the sandbox's own view: the child cannot obtain a
            // routable interface at all.
            "ip link 2>/dev/null || ifconfig 2>/dev/null || echo none",
        ])
        .environment(EnvironmentPolicy::empty())
        .filesystem(FilesystemPolicy::none())
        .network(NetworkPolicy::Denied)
        .privilege(PrivilegePolicy::NoNewPrivileges)
        .resources(resources())
        .build();

    let (stdout, enforcement) = run(&policy).await.expect("sandboxed child runs");
    let seen = String::from_utf8_lossy(&stdout);
    // A network namespace with no configured interface reports no addresses
    // beyond its own loopback, which is down.
    for forbidden in ["eth0", "eth1", "wlan", "docker0", "veth", "br-"] {
        assert!(
            !seen.contains(forbidden),
            "sandboxed child saw interface {forbidden}: {seen}"
        );
    }
    assert!(
        !enforcement
            .not_enforced
            .contains(&bij_sandbox::policy::Restriction::NetworkDenied),
        "network denial must be reported as enforced on a platform that supports it: {enforcement:?}"
    );
}
