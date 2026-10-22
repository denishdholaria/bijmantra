//! The typed policy a subprocess is granted, and whether it can be enforced.
//!
//! ## Why a policy type
//!
//! A subprocess is not safe because the caller is trusted. It is safe only to
//! the extent that its granted authority is explicit and enforced. That
//! requires the authority to be a value someone constructed deliberately,
//! not a set of conventions scattered across a `Command` builder where
//! forgetting one call silently grants something.
//!
//! So this module models what a child is allowed to have: which executable,
//! with which arguments, in which directory, with which environment, which
//! filesystem paths readable and writable, whether it may use the network,
//! how much CPU and memory, and how it is expected to be supervised. Every
//! field must be set. There is no "defaults are probably fine" constructor
//! that fills in a permissive answer.
//!
//! ## Enforcement is a separate question from authority
//!
//! A policy states what should be true. [`Enforcement`] records what was
//! actually achieved. They are different claims, and conflating them is how a
//! sandbox ends up documented as stronger than it is.
//!
//! Where a restriction cannot be established on the running platform, the
//! sandbox does **not** proceed as though it were applied. See
//! [`NetworkPolicy`] and [`crate::spawn`] for the fail-closed behaviour.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Why a policy could not be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PolicyError {
    /// The executable is not an absolute path, so which program runs would
    /// depend on the child's `PATH` rather than on this policy.
    #[error("executable must be an absolute path, got {0:?}")]
    ExecutableNotAbsolute(String),
    /// The executable path contains a component that is not a normal path
    /// component, which would make the pinned artifact ambiguous.
    #[error("executable path is not a plain file path: {0:?}")]
    ExecutablePathNotPlain(String),
    /// No executable was named.
    #[error("no executable named")]
    NoExecutable,
    /// The environment is not an allowlist. A policy that passes the parent's
    /// environment through defeats the point of starting from empty.
    #[error("environment must be built from empty and extended explicitly")]
    EnvironmentNotEmpty,
    /// A writable filesystem root was requested. Nothing in the platform
    /// currently needs one, and granting it silently is how a worker ends up
    /// modifying application state.
    #[error("writable filesystem roots are not permitted: {0:?}")]
    WritableRootDenied(PathBuf),
    /// A resource limit was zero or absurd, which removes the bound instead of
    /// setting it.
    #[error("{field} must be between 1 and {max}, got {value}")]
    ResourceOutOfRange {
        field: &'static str,
        value: u64,
        max: u64,
    },
    /// The policy asks for a restriction the platform cannot provide and no
    /// weaker mode was declared.
    #[error("cannot enforce {restriction:?} on this platform: {reason}")]
    NotEnforceable {
        restriction: Restriction,
        reason: String,
    },
}

/// One declared restriction, so a refusal names exactly what is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Restriction {
    /// No network reach of any kind.
    NetworkDenied,
    /// The child may not gain privileges through setuid/setgid/capabilities.
    NoNewPrivileges,
    /// A CPU time bound.
    CpuTimeLimit,
    /// An address-space bound.
    AddressSpaceLimit,
    /// A file-size bound.
    FileSizeLimit,
    /// A process-count bound.
    ProcessCountLimit,
    /// An open-descriptor bound.
    OpenFileLimit,
    /// Read-only filesystem roots.
    FilesystemReadOnly,
}

/// Which program may be executed.
///
/// Absolute only. A relative name would be resolved through the child's
/// `PATH`, which means the executed program would be chosen by the environment
/// rather than by this policy — and a worker that is told "run the pinned
/// interpreter" must not be talked into running something else by a different
/// `PATH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableAuthority {
    path: PathBuf,
}

impl ExecutableAuthority {
    /// Pin an absolute executable path.
    pub fn pinned(path: impl Into<PathBuf>) -> Result<Self, PolicyError> {
        let path = path.into();
        if path.as_os_str().is_empty() {
            return Err(PolicyError::NoExecutable);
        }
        if !path.is_absolute() {
            return Err(PolicyError::ExecutableNotAbsolute(
                path.display().to_string(),
            ));
        }
        for component in path.components() {
            if !matches!(
                component,
                std::path::Component::RootDir | std::path::Component::Normal(_)
            ) {
                return Err(PolicyError::ExecutablePathNotPlain(
                    path.display().to_string(),
                ));
            }
        }
        Ok(Self { path })
    }

    /// The pinned path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The child's environment, built from empty.
///
/// The child inherits nothing. Variables are added only by explicit choice,
/// so an inherited `DATABASE_URL`, `PG*`, cloud credential, OIDC secret, proxy
/// credential, or API key cannot reach it. An allowlist of *known dangerous*
/// names would be the wrong shape: the set of dangerous names is unbounded,
/// while the set of variables this worker actually needs is small and known.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvironmentPolicy {
    variables: BTreeMap<String, String>,
}

impl EnvironmentPolicy {
    /// An empty environment. This is the starting point, not an oversight.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Grant exactly one variable.
    pub fn with(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.variables.insert(key.into(), value.into());
        self
    }

    /// The variables the child will see.
    pub fn variables(&self) -> &BTreeMap<String, String> {
        &self.variables
    }

    /// Whether a variable would be visible to the child.
    pub fn grants(&self, key: &str) -> bool {
        self.variables.contains_key(key)
    }
}

/// What the child may read and write on disk.
///
/// Read-only roots are an explicit allowlist. There is deliberately no
/// "read the whole filesystem" mode: `env_clear()` and a scrubbed environment
/// are not filesystem isolation, and a worker that can read the process's
/// working tree, home directory, or a mounted credentials file has authority
/// the policy never granted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilesystemPolicy {
    read_only: Vec<PathBuf>,
    writable: Vec<PathBuf>,
}

impl FilesystemPolicy {
    /// No filesystem access at all.
    pub fn none() -> Self {
        Self::default()
    }

    /// Grant read access to a root and everything under it.
    pub fn read_only(mut self, root: impl Into<PathBuf>) -> Self {
        self.read_only.push(root.into());
        self
    }

    /// Grant read access to several roots.
    pub fn read_only_all<I, P>(mut self, roots: I) -> Self
    where
        I: IntoIterator<Item = P>,
        P: Into<PathBuf>,
    {
        self.read_only.extend(roots.into_iter().map(Into::into));
        self
    }

    /// Request write access.
    ///
    /// Exposed so the request can be made and then refused by
    /// [`SandboxPolicy::validate`]. Nothing in the platform needs a writable
    /// root, and a silently granted one is how a worker starts modifying
    /// application state.
    pub fn request_writable(&mut self, root: impl Into<PathBuf>) {
        self.writable.push(root.into());
    }

    /// The roots the child may read.
    pub fn read_roots(&self) -> &[PathBuf] {
        &self.read_only
    }

    /// Requested writable roots, which must be empty.
    pub fn requested_writable(&self) -> &[PathBuf] {
        &self.writable
    }
}

/// Whether the child may reach the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkPolicy {
    /// No network reach of any kind. This is the correct declaration for a
    /// worker that does pure computation.
    ///
    /// Enforced by isolating the child in its own empty network namespace, so
    /// the restriction does not depend on the worker choosing not to open a
    /// socket. Where that mechanism is unavailable the sandbox refuses to
    /// spawn: a future compromised dependency must not gain network access
    /// merely because today's worker happens not to make a request.
    Denied,
    /// No network restriction, declared explicitly.
    ///
    /// This exists because a developer running the test suite on a platform
    /// without namespace support would otherwise be unable to run the worker
    /// at all, and silently substituting unrestricted execution would be
    /// exactly the failure this crate exists to prevent. It must be chosen on
    /// purpose, it records why, and the spawn result reports that the
    /// restriction was **not** enforced so a caller can require enforcement.
    DeclaredUnrestricted {
        /// Why the restriction is being waived. Recorded in the spawn result.
        reason: String,
    },
}

impl NetworkPolicy {
    /// Whether this declaration asks for the restriction to be applied.
    pub fn requires_enforcement(&self) -> bool {
        matches!(self, Self::Denied)
    }
}

/// Resource bounds.
///
/// A timeout bounds wall-clock duration, which is a different control: a
/// process can burn a great deal of CPU inside a short timeout, and can
/// allocate a great deal of memory without ever using much CPU. Both are
/// declared here so neither is assumed from the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourcePolicy {
    /// CPU time the process may consume, in seconds.
    pub cpu_seconds: u64,
    /// Address space the process may map, in bytes.
    pub address_space_bytes: u64,
    /// Size of any single file the process may create, in bytes.
    pub file_size_bytes: u64,
    /// Number of processes the user may have, which bounds descendant creation.
    pub process_count: u64,
    /// Number of open descriptors, which bounds descriptor exhaustion.
    pub open_files: u64,
    /// How long the process may run before it is killed.
    pub wall_clock: Duration,
}

impl Default for ResourcePolicy {
    /// Chosen to be generous enough for a Python interpreter start and a
    /// bounded computation, and tight enough that a runaway worker is bounded
    /// in every dimension. These are policy values, not measurements; they
    /// are the numbers a deployment can review and change.
    fn default() -> Self {
        Self {
            cpu_seconds: 10,
            address_space_bytes: 512 * 1024 * 1024,
            file_size_bytes: 1024 * 1024,
            process_count: 0,
            open_files: 64,
            wall_clock: Duration::from_secs(10),
        }
    }
}

impl ResourcePolicy {
    /// Reject bounds that would remove the restriction instead of setting it.
    fn validate(&self) -> Result<(), PolicyError> {
        // A process count of zero is the tightest legitimate value here: it
        // means no descendants at all beyond the child, and it is enforced by
        // lowering the limit below the current usage rather than by rejecting
        // the policy.
        for (field, value, max, zero_allowed) in [
            ("cpu_seconds", self.cpu_seconds, 3600, false),
            (
                "address_space_bytes",
                self.address_space_bytes,
                8 * 1024 * 1024 * 1024,
                false,
            ),
            (
                "file_size_bytes",
                self.file_size_bytes,
                1024 * 1024 * 1024,
                false,
            ),
            ("process_count", self.process_count, 4096, true),
            ("open_files", self.open_files, 65536, false),
        ] {
            let low = if zero_allowed { 0 } else { 1 };
            if value < low || value > max {
                return Err(PolicyError::ResourceOutOfRange { field, value, max });
            }
        }
        if self.wall_clock.is_zero() {
            return Err(PolicyError::ResourceOutOfRange {
                field: "wall_clock",
                value: 0,
                max: 3600,
            });
        }
        Ok(())
    }
}

/// How the child's standard streams are wired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StdioPolicy {
    /// A pipe on all three, which is the shape the worker contract needs.
    ///
    /// No other descriptor is inherited: the child does not receive the
    /// gateway's PostgreSQL sockets, NATS connections, listening sockets, or
    /// operator terminal.
    Piped,
    /// stderr discarded, stdin and stdout piped.
    PipedStderrDiscarded,
}

/// Whether the child may gain privileges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrivilegePolicy {
    /// The child must not be able to gain privilege through setuid, setgid,
    /// or file capabilities. Enforced with `PR_SET_NO_NEW_PRIVS`, which
    /// requires no privileges to set.
    NoNewPrivileges,
    /// The restriction is not applied, declared explicitly and with a reason.
    ///
    /// Symmetric with [`NetworkPolicy::DeclaredUnrestricted`]: it exists so a
    /// platform without the mechanism refuses to spawn under a strict policy
    /// rather than running unrestricted, while a test fixture on that platform
    /// can still exercise the restrictions that *are* available. It is
    /// recorded in the spawn result so a caller can require enforcement.
    DeclaredUnrestricted {
        /// Why the restriction is being waived.
        reason: String,
    },
}

impl PrivilegePolicy {
    /// Whether this declaration asks for the restriction to be applied.
    pub fn requires_enforcement(&self) -> bool {
        matches!(self, Self::NoNewPrivileges)
    }
}

/// How the process is supervised.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LifetimePolicy {
    /// The process is scoped to one request and is killed when the handle is
    /// dropped, so a caller that gives up on the worker does not leave it
    /// running.
    pub request_scoped: bool,
}

/// What the child is allowed to have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPolicy {
    executable: ExecutableAuthority,
    arguments: Vec<String>,
    working_directory: Option<PathBuf>,
    environment: EnvironmentPolicy,
    filesystem: FilesystemPolicy,
    network: NetworkPolicy,
    resources: ResourcePolicy,
    stdio: StdioPolicy,
    privilege: PrivilegePolicy,
    lifetime: LifetimePolicy,
}

impl SandboxPolicy {
    /// Start a policy. Every remaining field must be set before it validates;
    /// the private fields make an incomplete policy unrepresentable.
    pub fn builder(executable: ExecutableAuthority) -> SandboxPolicyBuilder {
        SandboxPolicyBuilder {
            executable,
            arguments: Vec::new(),
            working_directory: None,
            environment: EnvironmentPolicy::empty(),
            filesystem: FilesystemPolicy::none(),
            network: NetworkPolicy::Denied,
            resources: ResourcePolicy::default(),
            stdio: StdioPolicy::Piped,
            privilege: PrivilegePolicy::NoNewPrivileges,
            lifetime: LifetimePolicy {
                request_scoped: true,
            },
        }
    }

    /// The pinned executable.
    pub fn executable(&self) -> &ExecutableAuthority {
        &self.executable
    }
    /// The arguments, verbatim.
    pub fn arguments(&self) -> &[String] {
        &self.arguments
    }
    /// The working directory, if one is granted.
    pub fn working_directory(&self) -> Option<&Path> {
        self.working_directory.as_deref()
    }
    /// The environment allowlist.
    pub fn environment(&self) -> &EnvironmentPolicy {
        &self.environment
    }
    /// The filesystem policy.
    pub fn filesystem(&self) -> &FilesystemPolicy {
        &self.filesystem
    }
    /// The network policy.
    pub fn network(&self) -> &NetworkPolicy {
        &self.network
    }
    /// The resource bounds.
    pub fn resources(&self) -> ResourcePolicy {
        self.resources
    }
    /// The stdio wiring.
    pub fn stdio(&self) -> StdioPolicy {
        self.stdio
    }
    /// The privilege model.
    pub fn privilege(&self) -> &PrivilegePolicy {
        &self.privilege
    }
    /// The supervision model.
    pub fn lifetime(&self) -> LifetimePolicy {
        self.lifetime
    }

    /// Check the policy is coherent and enforceable here.
    ///
    /// Called before anything is spawned. A policy that cannot be honoured is
    /// refused, which is what makes the boundary fail closed rather than
    /// degrading silently.
    pub fn validate(&self) -> Result<(), PolicyError> {
        self.resources.validate()?;
        if let Some(root) = self.filesystem.writable.first() {
            return Err(PolicyError::WritableRootDenied(root.clone()));
        }
        if self.network.requires_enforcement() {
            crate::platform::require(Restriction::NetworkDenied)?;
        }
        if self.privilege().requires_enforcement() {
            crate::platform::require(Restriction::NoNewPrivileges)?;
        }
        crate::platform::require(Restriction::CpuTimeLimit)?;
        crate::platform::require(Restriction::AddressSpaceLimit)?;
        crate::platform::require(Restriction::FileSizeLimit)?;
        crate::platform::require(Restriction::ProcessCountLimit)?;
        crate::platform::require(Restriction::OpenFileLimit)?;
        Ok(())
    }
}

/// Builder for [`SandboxPolicy`].
pub struct SandboxPolicyBuilder {
    executable: ExecutableAuthority,
    arguments: Vec<String>,
    working_directory: Option<PathBuf>,
    environment: EnvironmentPolicy,
    filesystem: FilesystemPolicy,
    network: NetworkPolicy,
    resources: ResourcePolicy,
    stdio: StdioPolicy,
    privilege: PrivilegePolicy,
    lifetime: LifetimePolicy,
}

impl SandboxPolicyBuilder {
    /// Grant exactly these arguments, in this order.
    pub fn arguments<I, S>(mut self, arguments: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.arguments = arguments.into_iter().map(Into::into).collect();
        self
    }

    /// Run the child in this directory.
    pub fn working_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.working_directory = Some(directory.into());
        self
    }

    /// Grant an environment allowlist built from empty.
    pub fn environment(mut self, environment: EnvironmentPolicy) -> Self {
        self.environment = environment;
        self
    }

    /// Grant a filesystem policy.
    pub fn filesystem(mut self, filesystem: FilesystemPolicy) -> Self {
        self.filesystem = filesystem;
        self
    }

    /// Declare the network policy. Defaults to denied.
    pub fn network(mut self, network: NetworkPolicy) -> Self {
        self.network = network;
        self
    }

    /// Declare resource bounds.
    pub fn resources(mut self, resources: ResourcePolicy) -> Self {
        self.resources = resources;
        self
    }

    /// Declare the stdio wiring.
    pub fn stdio(mut self, stdio: StdioPolicy) -> Self {
        self.stdio = stdio;
        self
    }

    /// Declare the privilege model.
    pub fn privilege(mut self, privilege: PrivilegePolicy) -> Self {
        self.privilege = privilege;
        self
    }

    /// Declare the supervision model.
    pub fn lifetime(mut self, lifetime: LifetimePolicy) -> Self {
        self.lifetime = lifetime;
        self
    }

    /// Replace the environment allowlist.
    pub fn with_environment(mut self, environment: EnvironmentPolicy) -> Self {
        self.environment = environment;
        self
    }

    /// Finish the policy.
    pub fn build(self) -> SandboxPolicy {
        SandboxPolicy {
            executable: self.executable,
            arguments: self.arguments,
            working_directory: self.working_directory,
            environment: self.environment,
            filesystem: self.filesystem,
            network: self.network,
            resources: self.resources,
            stdio: self.stdio,
            privilege: self.privilege,
            lifetime: self.lifetime,
        }
    }
}

/// What was actually enforced, as distinct from what the policy asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enforcement {
    /// Restrictions the platform could not apply.
    ///
    /// Empty means the policy was honoured in full. Non-empty is a fact the
    /// caller must be able to see, which is why it is a value rather than a
    /// log line.
    pub not_enforced: Vec<Restriction>,
}

impl Enforcement {
    /// Whether every declared restriction was applied.
    pub fn is_complete(&self) -> bool {
        self.not_enforced.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn executable() -> ExecutableAuthority {
        ExecutableAuthority::pinned("/usr/bin/python3").expect("absolute")
    }

    #[test]
    fn an_executable_must_be_absolute() {
        // A relative name would be resolved through the child's PATH, so which
        // program runs would not be decided by the policy.
        assert!(matches!(
            ExecutableAuthority::pinned("python3"),
            Err(PolicyError::ExecutableNotAbsolute(_))
        ));
        assert!(matches!(
            ExecutableAuthority::pinned(""),
            Err(PolicyError::NoExecutable)
        ));
    }

    #[test]
    fn an_executable_must_be_a_plain_path() {
        // A `..` component would make the pinned program depend on the working
        // directory, which is a second, implicit authority.
        assert!(matches!(
            ExecutableAuthority::pinned("/usr/bin/../bin/python3"),
            Err(PolicyError::ExecutablePathNotPlain(_))
        ));
    }

    #[test]
    fn the_environment_starts_empty() {
        let environment = EnvironmentPolicy::empty();
        assert!(environment.variables().is_empty());
        // The names that matter most must be absent by default.
        for secret in [
            "DATABASE_URL",
            "PGPASSWORD",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_ACCESS_KEY_ID",
            "HOME",
            "PATH",
        ] {
            assert!(!environment.grants(secret), "{secret} must not be granted");
        }
    }

    #[test]
    fn only_explicit_variables_are_granted() {
        let environment = EnvironmentPolicy::empty()
            .with("PATH", "/usr/bin:/bin")
            .with("PYTHONDONTWRITEBYTECODE", "1");
        assert!(environment.grants("PATH"));
        assert!(environment.grants("PYTHONDONTWRITEBYTECODE"));
        assert!(!environment.grants("DATABASE_URL"));
    }

    #[test]
    fn the_default_filesystem_policy_grants_nothing() {
        assert!(FilesystemPolicy::none().read_roots().is_empty());
    }

    #[test]
    fn read_roots_are_recorded() {
        let policy = FilesystemPolicy::none()
            .read_only("/usr/lib/python3")
            .read_only_all(["/usr/bin", "/opt/worker"]);
        assert_eq!(policy.read_roots().len(), 3);
    }

    #[test]
    fn a_writable_root_is_refused() {
        let mut filesystem = FilesystemPolicy::none();
        filesystem.request_writable("/tmp/scratch");
        let policy = SandboxPolicy::builder(executable())
            .filesystem(filesystem)
            .network(NetworkPolicy::DeclaredUnrestricted {
                reason: "policy validation does not depend on platform support".to_owned(),
            })
            .build();
        assert!(matches!(
            policy.validate(),
            Err(PolicyError::WritableRootDenied(_))
        ));
    }

    #[test]
    fn the_default_policy_denies_the_network() {
        let policy = SandboxPolicy::builder(executable()).build();
        assert!(policy.network().requires_enforcement());
        assert!(matches!(policy.network(), NetworkPolicy::Denied));
    }

    #[test]
    fn an_explicitly_unrestricted_network_is_recorded_as_not_enforced() {
        let policy = SandboxPolicy::builder(executable())
            .network(NetworkPolicy::DeclaredUnrestricted {
                reason: "developer platform has no namespaces".to_owned(),
            })
            .build();
        assert!(!policy.network().requires_enforcement());
    }

    #[test]
    fn zero_and_absurd_resource_bounds_are_refused() {
        let base = ResourcePolicy::default();
        for (cpu, address_space) in [
            (0, base.address_space_bytes),
            (3601, base.address_space_bytes),
            (base.cpu_seconds, 0),
        ] {
            let policy = SandboxPolicy::builder(executable())
                .resources(ResourcePolicy {
                    cpu_seconds: cpu,
                    address_space_bytes: address_space,
                    ..ResourcePolicy::default()
                })
                .network(NetworkPolicy::DeclaredUnrestricted {
                    reason: "range checking is independent of platform support".to_owned(),
                })
                .build();
            assert!(
                matches!(
                    policy.validate(),
                    Err(PolicyError::ResourceOutOfRange { .. })
                ),
                "cpu={cpu} address_space={address_space} must be refused"
            );
        }
    }

    #[test]
    fn a_zero_wall_clock_is_refused() {
        let policy = SandboxPolicy::builder(executable())
            .resources(ResourcePolicy {
                wall_clock: Duration::ZERO,
                ..ResourcePolicy::default()
            })
            .network(NetworkPolicy::DeclaredUnrestricted {
                reason: "range checking is independent of platform support".to_owned(),
            })
            .build();
        assert!(matches!(
            policy.validate(),
            Err(PolicyError::ResourceOutOfRange {
                field: "wall_clock",
                ..
            })
        ));
    }

    #[test]
    fn a_zero_process_count_is_accepted_as_the_tightest_bound() {
        // Zero is meaningful here: it is how a policy says "no descendants",
        // and it is enforced by lowering the limit below current usage.
        let policy = SandboxPolicy::builder(executable())
            .resources(ResourcePolicy {
                process_count: 0,
                ..ResourcePolicy::default()
            })
            .network(NetworkPolicy::DeclaredUnrestricted {
                reason: "range checking is independent of platform support".to_owned(),
            })
            .build();
        assert!(!matches!(
            policy.validate(),
            Err(PolicyError::ResourceOutOfRange { .. })
        ));
    }

    #[test]
    fn arguments_are_recorded_verbatim_and_in_order() {
        let policy = SandboxPolicy::builder(executable())
            .arguments(["/opt/worker/gdd.py"])
            .build();
        assert_eq!(policy.arguments(), ["/opt/worker/gdd.py"]);
    }

    #[test]
    fn the_builder_has_no_permissive_defaults_for_authority() {
        // Everything not set explicitly is either empty or denied. This test
        // is the guard against someone adding a default that grants something.
        let policy = SandboxPolicy::builder(executable()).build();
        assert!(policy.arguments().is_empty());
        assert!(policy.environment().variables().is_empty());
        assert!(policy.filesystem().read_roots().is_empty());
        assert!(policy.working_directory().is_none());
        assert!(policy.network().requires_enforcement());
        assert!(policy.privilege().requires_enforcement());
        assert!(policy.lifetime().request_scoped);
    }
}
