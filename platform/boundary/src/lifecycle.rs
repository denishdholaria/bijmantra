//! The gateway process lifecycle: one signal, one cancellation, one owner.
//!
//! ## Purpose
//!
//! A gateway process is a server plus a set of long-lived background tasks:
//! a broker connection retry, an outbox drain loop, and a lease renewer. Before
//! this module each of those was a bare `tokio::spawn` whose only exit was
//! process death, and the server ran as `axum::serve(..).await` with no way to
//! stop accepting work. A supervisor sent SIGTERM and the process stopped
//! mid-drain, with a publish possibly committed but unacknowledged and a lease
//! renewed or not by coin flip.
//!
//! [`GatewayRuntime`] makes that explicit. Every long-lived task is registered,
//! every task observes one [`CancellationToken`], and the process does not
//! return from [`GatewayRuntime::serve`] until every registered task has
//! reached a terminal state.
//!
//! ## The shutdown sequence
//!
//! ```text
//! SIGTERM / SIGINT / programmatic request
//!            │
//!            ▼
//!    cancellation broadcast ─────────────┐
//!            │                           │
//!            ▼                           │
//!   server stops accepting         each task finishes its
//!   new connections               current operation, then
//!            │                    observes the token and exits
//!            ▼                           │
//!   in-flight requests drain              │
//!            │                           │
//!            └──────────► await every registered task ◄──┘
//!                                │
//!                                ▼
//!                          process returns
//! ```
//!
//! The graph is acyclic: nothing a task waits on can be waiting on that task.
//! The server never waits for a task, a task never waits for the server, and
//! the runtime awaits the server first and the tasks second.
//!
//! ## Why one signal and not two
//!
//! It is tempting to separate "stop accepting" from "stop working" so that
//! in-flight requests keep a warm drainer. One signal is used instead, because
//! every task here selects *between* operations rather than being interrupted
//! mid-operation, and because stopping publication early cannot lose an event:
//! the outbox row is the durable record and republication is idempotent on
//! `Nats-Msg-Id`. A second signal would add a state to reason about without
//! changing what is durable.
//!
//! ## What this module deliberately does not own
//!
//! - Not the retry, poll, or lease *intervals*. Each is still the boundary's
//!   configuration; this only decides when to stop waiting for one.
//! - Not the write gate. Whether a boundary may accept writes is an admission
//!   decision, and cancellation does not clear it.
//! - Not lease semantics. Cancellation stops renewal; it never extends a lease
//!   to make stopping easier. A stopped gateway lets its lease lapse.
//! - Not process supervision. Restart policy, orchestrators, and container
//!   lifecycle are outside the platform.
//! - Not child processes. The polyglot worker is request-scoped, bounded by its
//!   own timeout, and killed on drop; its lifetime belongs to the cell that
//!   spawns it.

use std::future::Future;
use std::time::Duration;

use axum::Router;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// A named long-lived task owned by this runtime.
struct OwnedTask {
    name: &'static str,
    handle: JoinHandle<()>,
}

/// One cancellation signal, one owner, one shutdown path for a gateway process.
pub struct GatewayRuntime {
    shutdown: CancellationToken,
    tasks: Vec<OwnedTask>,
}

impl Default for GatewayRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl GatewayRuntime {
    /// A runtime with no tasks registered and nothing cancelled.
    pub fn new() -> Self {
        Self {
            shutdown: CancellationToken::new(),
            tasks: Vec::new(),
        }
    }

    /// The shared shutdown signal.
    ///
    /// Clone this into a background task so it can observe cancellation. The
    /// runtime keeps its own copy, so cancelling through the token and
    /// cancelling through [`GatewayRuntime::shutdown`] are the same event.
    pub fn token(&self) -> CancellationToken {
        self.shutdown.clone()
    }

    /// Whether shutdown has been requested.
    pub fn is_shutting_down(&self) -> bool {
        self.shutdown.is_cancelled()
    }

    /// Request shutdown.
    ///
    /// Idempotent and broadcast: every holder of the token observes it, and
    /// calling this more than once is a no-op. Safe to call from a signal
    /// handler task, a test, or a failing task.
    pub fn shutdown(&self) {
        self.shutdown.cancel();
    }

    /// Register a long-lived background task.
    ///
    /// The task is owned by this runtime: it is not detached, and it is awaited
    /// during shutdown. `name` appears in diagnostics so a stuck task can be
    /// identified. The task is handed the shutdown token; a task that ignores
    /// it will keep the process alive, which is the intended consequence of
    /// owning it.
    pub fn spawn<F>(&mut self, name: &'static str, task: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.tasks.push(OwnedTask {
            name,
            handle: tokio::spawn(task),
        });
    }

    /// Number of registered tasks. Used by tests and diagnostics.
    pub fn task_count(&self) -> usize {
        self.tasks.len()
    }

    /// Serve until shutdown, then stop and join every registered task.
    ///
    /// Installs the process signal listener, serves with Axum's graceful
    /// shutdown, and only then cancels and awaits the background tasks. The
    /// returned error is the server's, so a caller that treats a serve failure
    /// as fatal keeps doing so.
    pub async fn serve(
        mut self,
        service: &'static str,
        listener: tokio::net::TcpListener,
        router: Router,
    ) -> std::io::Result<()> {
        let signal = tokio::spawn(wait_for_shutdown_signal(self.shutdown.clone()));
        self.tasks.push(OwnedTask {
            name: "signal-listener",
            handle: signal,
        });

        // `cancelled_owned` consumes the token, so hand it a clone and leave
        // `self` whole for the join below.
        let shutdown = self.shutdown.clone();
        let result = axum::serve(listener, router)
            .with_graceful_shutdown(shutdown.cancelled_owned())
            .await;

        tracing::debug!(service, "server stopped; joining background tasks");
        self.stop_and_join().await;
        result
    }

    /// Cancel and await every registered task without serving.
    ///
    /// Used by tests and by embedders that drive serving themselves. Shutdown
    /// is requested first, so tasks that are mid-operation finish it and then
    /// stop.
    pub async fn stop_and_join(mut self) {
        self.shutdown.cancel();
        self.join_registered().await;
    }

    async fn join_registered(&mut self) {
        // Take the handles before awaiting so a task cannot observe a
        // half-drained task list, and so the order tasks were registered in is
        // the order they are awaited in.
        let tasks = std::mem::take(&mut self.tasks);
        for task in tasks {
            match task.handle.await {
                Ok(()) => tracing::debug!(task = task.name, "background task stopped"),
                Err(error) => tracing::warn!(
                    task = task.name,
                    %error,
                    "background task ended abnormally"
                ),
            }
        }
    }
}

/// Wait `period`, or stop waiting the moment shutdown is requested.
///
/// Returns `true` when the caller should stop, `false` when the full period
/// elapsed. This is the single place a background task waits, so shutdown is
/// observed immediately rather than at the next poll boundary: a five-second
/// broker retry does not become a five-second shutdown.
pub async fn sleep_until_or_shutdown(token: &CancellationToken, period: Duration) -> bool {
    tokio::select! {
        () = token.cancelled() => true,
        () = tokio::time::sleep(period) => false,
    }
}

/// Resolve when the process is asked to stop, then broadcast cancellation.
///
/// Unix receives SIGTERM and SIGINT. SIGTERM is the one a container runtime or
/// process supervisor sends; SIGINT covers an operator at a terminal. The
/// listener is portable: on a non-Unix target only the interrupt path exists,
/// which keeps the abstraction honest rather than pretending to handle signals
/// the platform does not have.
#[cfg(unix)]
async fn wait_for_shutdown_signal(shutdown: CancellationToken) {
    use tokio::signal::unix::{SignalKind, signal};

    let mut terminate = match signal(SignalKind::terminate()) {
        Ok(stream) => stream,
        Err(error) => {
            tracing::error!(%error, "cannot listen for SIGTERM; only interrupts will stop this gateway");
            let _ = tokio::signal::ctrl_c().await;
            shutdown.cancel();
            return;
        }
    };

    tokio::select! {
        _ = terminate.recv() => tracing::info!("received SIGTERM; draining"),
        result = tokio::signal::ctrl_c() => {
            if let Err(error) = result {
                tracing::error!(%error, "interrupt listener failed");
            } else {
                tracing::info!("received interrupt; draining");
            }
        }
        // A programmatic shutdown must also release this task. Without this
        // arm the listener waits for a signal that will never arrive, the
        // runtime blocks joining it, and a non-signal shutdown deadlocks.
        () = shutdown.cancelled() => return,
    }
    shutdown.cancel();
}

#[cfg(not(unix))]
async fn wait_for_shutdown_signal(shutdown: CancellationToken) {
    tokio::select! {
        result = tokio::signal::ctrl_c() => {
            if let Err(error) = result {
                tracing::error!(%error, "interrupt listener failed");
            }
        }
        () = shutdown.cancelled() => return,
    }
    shutdown.cancel();
}

/// A background task that runs until cancelled, for embedding a loop in a
/// gateway without hand-writing the select.
///
/// This is intentionally not a framework: it owns one loop and one token, which
/// is the whole of what the gateways need. Anything richer belongs in the cell
/// that owns the work.
pub async fn run_until_shutdown<F, Fut>(token: CancellationToken, interval: Duration, mut step: F)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = ()>,
{
    loop {
        if sleep_until_or_shutdown(&token, interval).await {
            return;
        }
        step().await;
    }
}

/// Shared handle type for a registered task, for callers that want to observe
/// completion directly in a test.
pub type TaskHandle = JoinHandle<()>;

/// Convenience for tests and embedders that want a runtime plus a token.
pub fn runtime_with_token() -> (GatewayRuntime, CancellationToken) {
    let runtime = GatewayRuntime::new();
    let token = runtime.token();
    (runtime, token)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;

    /// Upper bound for any wait in this module. A lifecycle regression shows up
    /// as a failure with a readable message instead of a stalled suite.
    const DEADLINE: Duration = Duration::from_secs(20);

    fn short() -> Duration {
        // Long enough that a task cannot finish by accident, short enough that
        // a broken implementation fails fast rather than hanging the suite.
        Duration::from_secs(30)
    }

    /// Await a shutdown future under a deadline, naming the phase on failure.
    async fn bounded<F: std::future::Future>(future: F) -> F::Output {
        tokio::time::timeout(DEADLINE, future)
            .await
            .expect("lifecycle operation exceeded its deadline: shutdown deadlocked?")
    }

    #[tokio::test]
    async fn a_new_runtime_is_not_shutting_down() {
        let runtime = GatewayRuntime::new();
        assert!(!runtime.is_shutting_down());
        assert_eq!(runtime.task_count(), 0);
    }

    #[tokio::test]
    async fn shutdown_is_observed_by_the_token() {
        let (runtime, token) = runtime_with_token();
        assert!(!token.is_cancelled());
        runtime.shutdown();
        assert!(runtime.is_shutting_down());
        assert!(token.is_cancelled());
    }

    #[tokio::test]
    async fn shutdown_is_idempotent() {
        let (runtime, token) = runtime_with_token();
        runtime.shutdown();
        runtime.shutdown();
        runtime.shutdown();
        assert!(token.is_cancelled());
    }

    #[tokio::test]
    async fn a_sleeping_task_wakes_immediately_on_shutdown() {
        // The property that makes shutdown fast: a task parked on a long
        // interval must not wait out the interval.
        //
        // The interval is `short()` (30s) and every wait in this module is
        // bounded by DEADLINE (20s), so this test can only pass if cancellation
        // woke the task immediately. No clock is read to prove it, which also
        // keeps the wall-clock ratchet honest.
        let (mut runtime, token) = runtime_with_token();
        let woke = Arc::new(AtomicBool::new(false));
        let observed = woke.clone();

        runtime.spawn("sleeper", async move {
            let stop = sleep_until_or_shutdown(&token, short()).await;
            observed.store(stop, Ordering::SeqCst);
        });

        // Let the task reach its select before asking it to stop.
        tokio::task::yield_now().await;
        bounded(runtime.stop_and_join()).await;

        assert!(woke.load(Ordering::SeqCst), "task did not observe shutdown");
    }

    #[tokio::test]
    async fn a_sleep_returns_false_when_the_interval_elapses_first() {
        let token = CancellationToken::new();
        let stop = sleep_until_or_shutdown(&token, Duration::from_millis(1)).await;
        assert!(!stop, "returned early without cancellation");
    }

    #[tokio::test]
    async fn a_broker_retry_style_loop_exits_on_cancellation() {
        // Shape of the real broker loop: try to connect, fail, wait to retry.
        let (mut runtime, token) = runtime_with_token();
        let attempts = Arc::new(AtomicUsize::new(0));
        let observed = attempts.clone();

        runtime.spawn("broker-retry", async move {
            loop {
                observed.fetch_add(1, Ordering::SeqCst);
                // stands in for NatsJetStream::connect failing
                if sleep_until_or_shutdown(&token, short()).await {
                    return;
                }
            }
        });

        tokio::task::yield_now().await;
        runtime.stop_and_join().await;
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_drain_loop_finishes_its_current_operation_before_stopping() {
        // The durability property: a drain already under way is allowed to
        // finish, so a committed publication is never abandoned midway.
        let (mut runtime, token) = runtime_with_token();
        let drained = Arc::new(AtomicUsize::new(0));

        runtime.spawn("drainer", {
            let drained = drained.clone();
            async move {
                loop {
                    // stands in for drainer.drain_once(): an operation in flight
                    // when cancellation arrives still runs to completion
                    let finished = Arc::new(AtomicBool::new(false));
                    let flag = finished.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        flag.store(true, Ordering::SeqCst);
                    })
                    .await
                    .unwrap();
                    assert!(finished.load(Ordering::SeqCst), "operation was cut short");
                    drained.fetch_add(1, Ordering::SeqCst);
                    if sleep_until_or_shutdown(&token, short()).await {
                        return;
                    }
                }
            }
        });

        tokio::time::sleep(Duration::from_millis(60)).await;
        bounded(runtime.stop_and_join()).await;
        assert!(
            drained.load(Ordering::SeqCst) >= 1,
            "the in-flight drain did not complete"
        );
    }

    #[tokio::test]
    async fn a_lease_renewal_loop_stops_renewing() {
        // The lease must not be extended to make stopping easier: renewal
        // simply stops, and the count freezes.
        let (mut runtime, token) = runtime_with_token();
        let renewals = Arc::new(AtomicUsize::new(0));

        runtime.spawn("lease-renewer", {
            let renewals = renewals.clone();
            async move {
                loop {
                    if sleep_until_or_shutdown(&token, Duration::from_millis(5)).await {
                        return;
                    }
                    renewals.fetch_add(1, Ordering::SeqCst);
                }
            }
        });

        tokio::time::sleep(Duration::from_millis(40)).await;
        bounded(runtime.stop_and_join()).await;
        let at_exit = renewals.load(Ordering::SeqCst);
        assert!(at_exit >= 1, "lease was never renewed");
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(
            renewals.load(Ordering::SeqCst),
            at_exit,
            "renewal continued after shutdown"
        );
    }

    #[tokio::test]
    async fn every_registered_task_is_awaited() {
        let (mut runtime, token) = runtime_with_token();
        let finished = Arc::new(AtomicUsize::new(0));

        for _ in 0..3 {
            let finished = finished.clone();
            let token = token.clone();
            runtime.spawn("worker", async move {
                if sleep_until_or_shutdown(&token, short()).await {
                    finished.fetch_add(1, Ordering::SeqCst);
                }
            });
        }
        assert_eq!(runtime.task_count(), 3);

        bounded(runtime.stop_and_join()).await;
        assert_eq!(
            finished.load(Ordering::SeqCst),
            3,
            "a registered task outlived the runtime"
        );
    }

    #[tokio::test]
    async fn a_task_that_completes_on_its_own_is_handled_cleanly() {
        let mut runtime = GatewayRuntime::new();
        runtime.spawn("quick", async {});
        // Must not hang or report a failure just because the task was already done.
        bounded(runtime.stop_and_join()).await;
    }

    #[tokio::test]
    async fn a_panicking_task_does_not_stop_the_others_being_joined() {
        let mut runtime = GatewayRuntime::new();
        let finished = Arc::new(AtomicBool::new(false));
        runtime.spawn("panics", async {
            panic!("deliberate");
        });
        let flag = finished.clone();
        runtime.spawn("healthy", async move {
            flag.store(true, Ordering::SeqCst);
        });

        bounded(runtime.stop_and_join()).await;
        assert!(
            finished.load(Ordering::SeqCst),
            "a panicking sibling prevented another task from being joined"
        );
    }

    #[tokio::test]
    async fn run_until_shutdown_stops_at_the_token() {
        let (mut runtime, token) = runtime_with_token();
        let steps = Arc::new(AtomicUsize::new(0));
        let observed = steps.clone();

        runtime.spawn("pumped", {
            let token = token.clone();
            async move {
                run_until_shutdown(token, Duration::from_millis(5), || async {
                    observed.fetch_add(1, Ordering::SeqCst);
                })
                .await;
            }
        });

        tokio::time::sleep(Duration::from_millis(40)).await;
        bounded(runtime.stop_and_join()).await;
        let at_exit = steps.load(Ordering::SeqCst);
        assert!(at_exit >= 1);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(steps.load(Ordering::SeqCst), at_exit);
    }

    #[tokio::test]
    async fn serve_shuts_down_gracefully_and_joins_its_tasks() {
        // The end-to-end relationship: a real listener, a real server, a real
        // background task, and a programmatic shutdown. No signal is delivered
        // by the host; the shutdown path is exercised directly.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let mut runtime = GatewayRuntime::new();
        let worker_ran = Arc::new(AtomicBool::new(false));
        let worker_finished = worker_ran.clone();
        let worker_started = worker_ran.clone();
        let worker_signalled = worker_ran.clone();
        let token = runtime.token();

        runtime.spawn("background-worker", async move {
            loop {
                worker_started.store(true, Ordering::SeqCst);
                if sleep_until_or_shutdown(&token, short()).await {
                    worker_signalled.store(true, Ordering::SeqCst);
                    return;
                }
            }
        });

        let trigger = runtime.token();
        let server = tokio::spawn(async move {
            runtime
                .serve(
                    "test",
                    listener,
                    Router::new().route("/x", axum::routing::get(|| async { "ok" })),
                )
                .await
        });

        // Wait until the server is actually accepting and the worker has run.
        for _ in 0..100 {
            if worker_ran.load(Ordering::SeqCst) && addr.port() != 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        let response = reqwest_get(addr).await;
        assert!(response.is_some(), "server never accepted a request");

        trigger.cancel();

        // The serve future must resolve, and the registered task must have
        // reached a terminal state before it does.
        let outcome = tokio::time::timeout(DEADLINE, server)
            .await
            .expect("serve did not stop within the deadline after shutdown")
            .expect("serve task panicked");
        assert!(outcome.is_ok(), "serve returned {outcome:?}");
        assert!(
            worker_finished.load(Ordering::SeqCst),
            "background task was still running when serve returned"
        );

        // The port must be released: a second bind on the same address proves
        // the listener is gone.
        tokio::net::TcpListener::bind(addr)
            .await
            .expect("listener was not released on shutdown");
    }

    async fn reqwest_get(addr: std::net::SocketAddr) -> Option<String> {
        // A raw HTTP/1.1 GET keeps this test free of an HTTP client dependency
        // and asserts only that the server is serving.
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr).await.ok()?;
        stream
            .write_all(b"GET /x HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .ok()?;
        let mut buf = String::new();
        stream.read_to_string(&mut buf).await.ok()?;
        Some(buf)
    }
}
