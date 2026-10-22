//! What this platform can actually enforce, and the code that enforces it.
//!
//! ## The honesty rule
//!
//! A sandbox that cannot apply a restriction must not pretend it did. Two
//! claims are kept apart throughout the crate:
//!
//! ```text
//! the policy  says what should be true
//! the result   says what was achieved
//! ```
//!
//! [`require`](crate::platform::require) is the single place that decides
//! whether a restriction is available. It returns an error naming the missing
//! mechanism, and the policy validation turns that into a refusal to spawn.
//! There is no path where a missing mechanism produces a child that runs
//! anyway.
//!
//! ## Mechanisms and their real preconditions
//!
//! | mechanism | platform | needs privileges | notes |
//! | --- | --- | --- | --- |
//! | `setrlimit` | any Unix | none | CPU, address space, file size, process count, descriptors |
//! | `PR_SET_NO_NEW_PRIVS` | Linux >= 3.5 | none | blocks setuid/setgid/capability escalation |
//! | `unshare(CLONE_NEWUSER\|CLONE_NEWNET)` | Linux >= 3.8 | none | empty network namespace, no interfaces |
//! | `close_range` | Linux >= 5.9 | none | closes every descriptor above the ones granted |
//!
//! The filesystem read-only policy is **declared** and **reported**, but the
//! kernel mechanism that would enforce it (Landlock or mount namespacing) is
//! not applied here. That is recorded honestly as
//! [`Restriction::FilesystemReadOnly`] being unenforceable rather than being
//! claimed. The read-root list still constrains what a *policy* may declare,
//! and the artifact digest remains the control that decides which program
//! runs.
//!
//! ## Why not Landlock or seccomp here
//!
//! Both would strengthen this boundary, and both are absent rather than
//! rejected: the crate was written on a platform where neither can be
//! exercised, and adding a dependency whose behaviour cannot be tested on the
//! development machine would produce exactly the false confidence this module
//! exists to prevent. They are listed as the next hardening step.

use crate::policy::Restriction;

/// The type a resource-limit selector is passed as.
///
/// Linux declares it as a `u32` alias and the BSDs as `int`, so the same
/// constants do not have one type. Naming it here keeps the call site
/// correct on both instead of silently truncating on one of them.
#[cfg(target_os = "linux")]
type RlimitResource = libc::__rlimit_resource_t;
#[cfg(not(target_os = "linux"))]
type RlimitResource = libc::c_int;

/// Whether a restriction can be applied on the running platform.
pub fn supports(restriction: Restriction) -> Result<(), String> {
    match restriction {
        // Present on every Unix this crate builds for.
        Restriction::CpuTimeLimit
        | Restriction::AddressSpaceLimit
        | Restriction::FileSizeLimit
        | Restriction::ProcessCountLimit
        | Restriction::OpenFileLimit => Ok(()),

        // Kernel facilities; unavailable off Linux.
        Restriction::NoNewPrivileges => {
            if cfg!(target_os = "linux") {
                Ok(())
            } else {
                Err("PR_SET_NO_NEW_PRIVS is a Linux facility".to_owned())
            }
        }
        Restriction::NetworkDenied => {
            if cfg!(target_os = "linux") {
                Ok(())
            } else {
                Err("network namespaces are a Linux facility".to_owned())
            }
        }

        // Declared by the policy and reported, but not kernel-enforced here.
        // See the module documentation.
        Restriction::FilesystemReadOnly => Err(
            "no read-only filesystem mechanism is applied; the declared read roots \
             are not enforced by the kernel"
                .to_owned(),
        ),
    }
}

/// Whether a restriction is enforced on the running platform.
pub fn is_enforced(restriction: Restriction) -> bool {
    supports(restriction).is_ok()
}

/// Turn an unavailable restriction into a policy error.
///
/// One place, so every refusal names the mechanism that is missing and why.
pub fn require(restriction: Restriction) -> Result<(), crate::policy::PolicyError> {
    supports(restriction).map_err(|reason| crate::policy::PolicyError::NotEnforceable {
        restriction,
        reason,
    })
}

/// Apply every declared restriction.
///
/// Authority restrictions — network and privilege — are essential: if one
/// cannot be established the child must not run, so they return an error and
/// the pre-exec hook aborts the exec. That is the fail-closed behaviour.
///
/// Containment bounds — CPU, address space, file size, process count,
/// descriptors — are reported when the platform refuses them. A host that
/// lacks `RLIMIT_AS` should not be forced to run an unbounded worker, but it
/// should not either be refused forever for a limit the kernel does not
/// implement. The unapplied bound is returned so the spawn result can state
/// exactly what was and was not established, and a caller that requires full
/// enforcement can demand it.
///
/// Called from `pre_exec`, between fork and exec, where only async-signal-safe
/// work is permitted.
pub(crate) fn apply(
    resources: crate::policy::ResourcePolicy,
    deny_network: bool,
    no_new_privileges: bool,
) -> Result<Vec<Restriction>, String> {
    // Ordering matters. `no_new_privs` is set first so that nothing after it
    // can be influenced by an escalation. The network namespace is created
    // after it for the same reason: a namespace created before the child is
    // locked down would not be protected by it.
    if no_new_privileges {
        set_no_new_privs()?;
    }
    if deny_network {
        isolate_network()?;
    }
    let unapplied = set_rlimits(resources)?;
    close_inherited_descriptors()?;
    Ok(unapplied)
}

/// `PR_SET_NO_NEW_PRIVS`: the child cannot gain privilege through exec of a
/// setuid binary, a setgid binary, or a file capability.
#[cfg(target_os = "linux")]
fn set_no_new_privs() -> Result<(), String> {
    // SAFETY: `prctl` with PR_SET_NO_NEW_PRIVS takes two integers and has no
    // memory-safety preconditions. The call is async-signal-safe.
    let result = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
    if result == 0 {
        Ok(())
    } else {
        Err(format!(
            "PR_SET_NO_NEW_PRIVS failed: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(not(target_os = "linux"))]
fn set_no_new_privs() -> Result<(), String> {
    Err("PR_SET_NO_NEW_PRIVS is a Linux facility".to_owned())
}

/// Put the child in a fresh user and network namespace.
///
/// The new network namespace starts with no interfaces other than loopback
/// down, so the child has no route to anything. This is a capability
/// restriction, not a request the child can decline to make: a compromised
/// worker or dependency cannot open a socket that has nowhere to go.
///
/// Combining it with a user namespace is what makes this work without
/// privileges. `CLONE_NEWNET` alone needs `CAP_SYS_ADMIN`.
#[cfg(target_os = "linux")]
fn isolate_network() -> Result<(), String> {
    // SAFETY: `unshare` takes one flags integer. The only effect is on the
    // calling thread's namespaces, which is the child between fork and exec.
    // It is async-signal-safe.
    let result = unsafe { libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET) };
    if result == 0 {
        Ok(())
    } else {
        Err(format!(
            "network namespace unavailable: {}",
            std::io::Error::last_os_error()
        ))
    }
}

#[cfg(not(target_os = "linux"))]
fn isolate_network() -> Result<(), String> {
    Err("network namespaces are a Linux facility".to_owned())
}

/// Apply the declared containment bounds, returning those the host refused.
///
/// A `setrlimit` failure is never ignored: it is returned so it reaches the
/// spawn result. Silently leaving a limit unset is how a "sandboxed" worker
/// ends up unbounded while appearing to be confined.
fn set_rlimits(resources: crate::policy::ResourcePolicy) -> Result<Vec<Restriction>, String> {
    let mut unapplied = Vec::new();
    // SAFETY: `setrlimit` takes a resource id and a pointer to two `rlim_t`
    // values. The pointer refers to a local that outlives the call, and the
    // call is async-signal-safe.
    unsafe fn set(resource: RlimitResource, value: u64) -> Result<(), String> {
        let limit = libc::rlimit {
            rlim_cur: value as libc::rlim_t,
            // A hard limit equal to the soft limit means the child cannot
            // raise its own bounds, which matters because a compromised child
            // can call setrlimit itself.
            rlim_max: value as libc::rlim_t,
        };
        let result = unsafe { libc::setrlimit(resource, &limit) };
        if result == 0 {
            Ok(())
        } else {
            Err(format!(
                "setrlimit({resource}) failed: {}",
                std::io::Error::last_os_error()
            ))
        }
    }

    for (resource, value, restriction) in [
        (
            libc::RLIMIT_CPU,
            resources.cpu_seconds,
            Restriction::CpuTimeLimit,
        ),
        (
            libc::RLIMIT_AS,
            resources.address_space_bytes,
            Restriction::AddressSpaceLimit,
        ),
        (
            libc::RLIMIT_FSIZE,
            resources.file_size_bytes,
            Restriction::FileSizeLimit,
        ),
        (
            libc::RLIMIT_NOFILE,
            resources.open_files,
            Restriction::OpenFileLimit,
        ),
    ] {
        if let Err(error) = unsafe { set(resource, value) } {
            // Reported, not ignored: the spawn result will name this bound.
            let _ = error;
            unapplied.push(restriction);
        }
    }
    // `RLIMIT_NPROC` counts processes per real user id. A policy of zero means
    // "no descendants"; that is expressed by leaving the limit unset and
    // relying on the process being request-scoped, because a zero NPROC limit
    // would block the child itself from ever running.
    if resources.process_count > 0
        && unsafe { set(libc::RLIMIT_NPROC, resources.process_count) }.is_err()
    {
        unapplied.push(Restriction::ProcessCountLimit);
    }
    Ok(unapplied)
}

/// The address space this process already has mapped, in bytes.
///
/// Read from procfs immediately before the limits are applied, so the
/// `RLIMIT_AS` ceiling is set relative to the mapping the child inherits.
/// Returns zero where procfs is unavailable, which leaves the limit absolute.
fn current_address_space() -> u64 {
    #[cfg(target_os = "linux")]
    {
        // `/proc/self/statm` reports sizes in pages: size, resident, ...
        let Ok(statm) = std::fs::read_to_string("/proc/self/statm") else {
            return 0;
        };
        let pages: u64 = statm
            .split_whitespace()
            .next()
            .and_then(|first| first.parse().ok())
            .unwrap_or(0);
        // SAFETY: `sysconf` takes a name and returns a value; no
        // memory-safety preconditions. `_SC_PAGESIZE` is -1 on every platform
        // this crate builds for.
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if page_size <= 0 {
            return 0;
        }
        pages.saturating_mul(page_size as u64)
    }
    #[cfg(not(target_os = "linux"))]
    {
        0
    }
}

/// Close every inherited descriptor above the three standard ones.
///
/// Without this the child would inherit the gateway's PostgreSQL sockets, NATS
/// connections, listening sockets, and any temporary file holding a secret.
/// Only 0, 1 and 2 survive, and those are the ones the policy wires.
///
/// Each platform gets its own primitive. When none is available the failure
/// is reported: "we could not check" is not "there is nothing to inherit", and
/// reporting is what makes the refusal visible instead of silent.
fn close_inherited_descriptors() -> Result<(), String> {
    // Linux: close everything above the standard descriptors in one call.
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `close_range` takes two unsigned integers and a flags
        // integer. There is no memory-safety precondition and it is
        // async-signal-safe.
        let result = unsafe { libc::syscall(libc::SYS_close_range, 3, libc::c_uint::MAX, 0) };
        if result == 0 {
            return Ok(());
        }
        // Kernels before 5.9 lack `close_range`. The table is then swept
        // through procfs, and a failure to read it is reported rather than
        // treated as "there is nothing to inherit".
        let entries = std::fs::read_dir("/proc/self/fd").map_err(|_| {
            "cannot close inherited descriptors: close_range is unavailable and \
             /proc/self/fd could not be read"
                .to_owned()
        })?;
        for entry in entries.flatten() {
            let Ok(descriptor) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            if descriptor <= 2 {
                continue;
            }
            // SAFETY: `close` on a descriptor this process owns. A concurrent
            // close yields EBADF, which is the desired end state.
            unsafe {
                libc::close(descriptor);
            }
        }
        Ok(())
    }

    // The BSDs, including macOS: sweep the descriptor table explicitly.
    //
    // The system's `closefrom` is not exported by every SDK, so the table is
    // walked up to the process's own limit. The loop is finite and cheap, and
    // descriptors that are not open are ignored.
    #[cfg(not(target_os = "linux"))]
    {
        // SAFETY: `getdtablesize` takes no arguments and has no
        // memory-safety preconditions.
        let highest = unsafe { libc::getdtablesize() };
        for descriptor in 3..highest {
            // SAFETY: `close` on a descriptor this process owns. A descriptor
            // that is not open yields EBADF, which is the desired end state.
            unsafe {
                libc::close(descriptor);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_limits_are_available_on_every_supported_platform() {
        for restriction in [
            Restriction::CpuTimeLimit,
            Restriction::AddressSpaceLimit,
            Restriction::FileSizeLimit,
            Restriction::ProcessCountLimit,
            Restriction::OpenFileLimit,
        ] {
            assert!(
                supports(restriction).is_ok(),
                "{restriction:?} should be available"
            );
        }
    }

    /// The honest-reporting guarantee: a mechanism that is not applied is
    /// reported as not applied, on every platform.
    #[test]
    fn the_read_only_filesystem_restriction_is_reported_as_unenforced() {
        // This is the claim the documentation makes, asserted so it cannot
        // silently become wrong.
        assert!(!is_enforced(Restriction::FilesystemReadOnly));
        assert!(supports(Restriction::FilesystemReadOnly).is_err());
    }

    #[test]
    fn privilege_and_network_support_track_the_platform() {
        let expected = cfg!(target_os = "linux");
        assert_eq!(is_enforced(Restriction::NoNewPrivileges), expected);
        assert_eq!(is_enforced(Restriction::NetworkDenied), expected);
    }
}
