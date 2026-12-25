"""Isolated launcher tests: fake Cargo/Bun/Podman, real HTTP, no user DB access.

Run: python3 scripts/test_start.py
Requires the same Linux utilities as start.sh. Port 8080 must be free.
"""

import contextlib
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import subprocess
import tempfile
import threading
import time
import unittest


ROOT = Path(__file__).resolve().parents[1]
FAKE_SERVICE = r'''#!/usr/bin/env python3
import http.server, json, os, sys, time
from urllib.parse import urlsplit, unquote
from pathlib import Path

name = Path(sys.argv[0]).name
if name == "podman":
    if "--format" in sys.argv:
        print("true")
    else:
        print(os.environ["FAKE_INSPECT"])
    sys.exit(0)
if name == "cargo":
    assert sys.argv[1:] == ["build", "-p", "aum-wiring", "--bin", "aum-wiring", "--message-format=json-render-diagnostics"]
    mode = os.environ.get("FAKE_BUILD_MODE", "success")
    if mode == "fail":
        print("error: deliberate compiler failure", file=sys.stderr)
        sys.exit(101)
    if mode == "hang":
        time.sleep(120)
    # Put the executable in a nonstandard directory to test artifact discovery.
    executable = Path.cwd().parent / ".dev" / "custom target" / "fake-backend"
    executable.parent.mkdir()
    executable.write_text(Path(__file__).read_text())
    executable.chmod(0o755)
    print("warning: deliberate compiler warning", file=sys.stderr)
    print(json.dumps({"reason":"compiler-artifact", "target":{"name":"aum-wiring", "kind":["bin"]}, "executable":str(executable)}))
    sys.exit(0)
if name == "fake-backend":
    Path(os.environ["FAKE_PID_FILE"]).write_text(str(os.getpid()))
    assert sys.argv[1:] == []
    assert os.environ["AUM_ENV"] == "development"
    assert len(os.environ["JWT_SECRET"]) >= 32
    assert unquote(urlsplit(os.environ["DATABASE_URL"]).password) == "p@ss:/word"
    assert os.environ["AUM_RUN_MIGRATIONS"] == "true"
    mode = os.environ.get("FAKE_MODE", "serve")
    if mode == "fail":
        print("deliberate backend failure", flush=True)
        sys.exit(42)
    if mode == "hang":
        time.sleep(120)
    port = 8080
else:
    assert all(key not in os.environ for key in [
        "NVIDIA_API_KEY", "DATABASE_URL", "JWT_SECRET", "OPENAI_API_KEY",
        "WORKER_DATABASE_URL", "MIGRATOR_DATABASE_URL", "REEVU_RESEARCH_DATABASE_URL",
        "REEVU_CODEX_API_KEY", "REEVU_CODEX_BASE_URL", "REEVU_SCIENTIFIC_LIBRARY_INDEX",
    ])
    assert sys.argv[1:3] == ["run", "dev"]
    assert "--strictPort" in sys.argv
    port = int(sys.argv[sys.argv.index("--port") + 1])
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"ok")
    def log_message(self, *args):
        pass
http.server.HTTPServer.allow_reuse_address = True
server = http.server.HTTPServer(("127.0.0.1", port), Handler)
print(f"fake {name} ready", flush=True)
server.serve_forever()
'''


@contextlib.contextmanager
def tcp_listener(port=0):
    with socket.socket() as listener:
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind(("127.0.0.1", port))
        listener.listen()
        listener.settimeout(0.1)
        stop = threading.Event()

        def accept():
            while not stop.is_set():
                try:
                    connection, _ = listener.accept()
                    connection.close()
                except TimeoutError:
                    pass

        thread = threading.Thread(target=accept)
        thread.start()
        try:
            yield listener.getsockname()[1]
        finally:
            stop.set()
            thread.join()


class LauncherTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="aum-start-")
        self.root = Path(self.temp.name)
        shutil.copy(ROOT / "start.sh", self.root / "start.sh")
        (self.root / "aum-backend").mkdir()
        vite = self.root / "aum-frontend/node_modules/.bin/vite"
        vite.parent.mkdir(parents=True)
        vite.touch(mode=0o755)
        bin_dir = self.root / "bin"
        bin_dir.mkdir()
        for name in ("cargo", "bun", "podman"):
            executable = bin_dir / name
            executable.write_text(FAKE_SERVICE)
            executable.chmod(0o755)
        self.env = {key: value for key, value in os.environ.items()
                    if not key.startswith(("AUM_", "DATABASE_", "JWT_", "FRONTEND_", "FAKE_"))}
        self.env.update(PATH=f"{bin_dir}:{os.environ['PATH']}", START_TIMEOUT="5",
                        FAKE_PID_FILE=str(self.root / "backend.pid"))
        self.process = None
        self.output = None

    def tearDown(self):
        if self.process and self.process.poll() is None:
            self.process.send_signal(signal.SIGTERM)
            self.process.wait(timeout=12)
        if self.output:
            self.output.close()
        self.temp.cleanup()

    def database(self, port):
        self.env["DATABASE_URL"] = f"postgresql://dev:p%40ss%3A%2Fword@127.0.0.1:{port}/dev"

    def start(self, *args):
        self.output = (self.root / "output.log").open("w+")
        # Deliberately run outside the checkout: script must resolve its own root.
        self.process = subprocess.Popen(
            ["bash", str(self.root / "start.sh"), *args], cwd="/",
            env=self.env, stdout=self.output, stderr=subprocess.STDOUT,
        )

    def text(self):
        return (self.root / "output.log").read_text()

    def await_text(self, expected):
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            if expected in self.text():
                return
            if self.process.poll() is not None:
                break
            time.sleep(0.05)
        self.fail(f"Missing {expected!r}:\n{self.text()}")

    def test_full_stack_and_cleanup(self):
        self.env["NVIDIA_API_KEY"] = "fixture-key-not-a-real-secret"
        self.env.update(REEVU_CODEX_API_KEY="fixture", REEVU_CODEX_BASE_URL="fixture",
                        REEVU_RESEARCH_DATABASE_URL="fixture", REEVU_SCIENTIFIC_LIBRARY_INDEX="fixture",
                        WORKER_DATABASE_URL="fixture", MIGRATOR_DATABASE_URL="fixture")
        with tcp_listener() as db_port, tcp_listener() as frontend_port:
            # Reserve a free frontend port, then release it before launch.
            self.database(db_port)
        with tcp_listener(db_port):
            self.env["FRONTEND_PORT"] = str(frontend_port)
            self.start()
            self.await_text("Watching for crashes")
            self.assertTrue((self.root / ".dev/frontend.log").exists())
            self.assertEqual((self.root / ".dev/jwt-secret").stat().st_mode & 0o777, 0o600)
            self.process.send_signal(signal.SIGINT)
            self.assertEqual(self.process.wait(timeout=12), 130)
        with socket.socket() as check:
            self.assertNotEqual(check.connect_ex(("127.0.0.1", 8080)), 0)
        with socket.socket() as check:
            self.assertNotEqual(check.connect_ex(("127.0.0.1", frontend_port)), 0)

    def test_container_discovery_backend_only(self):
        with tcp_listener() as port:
            self.env["FAKE_INSPECT"] = json.dumps([{
                "Config": {"Env": ["POSTGRES_USER=dev", "POSTGRES_DB=dev", "POSTGRES_PASSWORD=p@ss:/word"]},
                "NetworkSettings": {"Ports": {"5432/tcp": [{"HostIp": "127.0.0.1", "HostPort": str(port)}]}},
            }])
            self.start("--backend-only")
            self.await_text("Watching for crashes")
            self.assertNotIn("p@ss", self.text())
            self.assertFalse((self.root / ".dev/frontend.log").exists())

    def test_backend_failure_is_visible(self):
        with tcp_listener() as port:
            self.database(port)
            self.env["FAKE_MODE"] = "fail"
            self.start("--backend-only")
            self.assertEqual(self.process.wait(timeout=12), 1)
            self.assertIn("deliberate backend failure", self.text())
            self.assertIn("exit 42", self.text())

    def test_compiler_warnings_are_separate_from_runtime(self):
        with tcp_listener() as port:
            self.database(port)
            self.start("--backend-only")
            self.await_text("Watching for crashes")
            self.assertIn("build succeeded with compiler warnings", self.text())
            self.assertNotIn("warning: deliberate compiler warning", self.text())
            self.assertIn("warning: deliberate compiler warning", (self.root / ".dev/build.log").read_text())
            self.assertNotIn("warning:", (self.root / ".dev/backend.log").read_text())

    def test_build_failure_is_visible_and_backend_is_not_started(self):
        with tcp_listener() as port:
            self.database(port)
            self.env["FAKE_BUILD_MODE"] = "fail"
            self.start("--backend-only")
            self.assertEqual(self.process.wait(timeout=12), 1)
            self.assertIn("error: deliberate compiler failure", self.text())
            self.assertIn("Backend build failed (exit 101)", self.text())
            self.assertFalse((self.root / "backend.pid").exists())

    def test_build_timeout_is_visible(self):
        with tcp_listener() as port:
            self.database(port)
            self.env.update(FAKE_BUILD_MODE="hang", START_TIMEOUT="1")
            self.start("--backend-only")
            self.assertEqual(self.process.wait(timeout=12), 1)
            self.assertIn("Backend build timed out", self.text())
            self.assertFalse((self.root / "backend.pid").exists())

    def test_timeout_stops_unhealthy_process(self):
        with tcp_listener() as port:
            self.database(port)
            self.env.update(FAKE_MODE="hang", START_TIMEOUT="1")
            self.start("--backend-only")
            self.assertEqual(self.process.wait(timeout=12), 1)
            self.assertIn("did not become healthy", self.text())

    def test_backend_crash_after_readiness_is_detected(self):
        with tcp_listener() as port:
            self.database(port)
            self.start("--backend-only")
            self.await_text("Watching for crashes")
            os.kill(int((self.root / "backend.pid").read_text()), signal.SIGKILL)
            self.assertEqual(self.process.wait(timeout=12), 1)
            self.assertIn("A dev service exited", self.text())

    def test_container_without_password_does_not_fall_back_to_memory(self):
        self.env["FAKE_INSPECT"] = json.dumps([{
            "Config": {"Env": ["POSTGRES_USER=dev"]},
            "NetworkSettings": {"Ports": {"5432/tcp": [{"HostIp": "127.0.0.1", "HostPort": "5434"}]}},
        }])
        self.start("--backend-only")
        self.assertEqual(self.process.wait(timeout=12), 1)
        self.assertIn("No POSTGRES_PASSWORD", self.text())
        self.assertFalse((self.root / "backend.pid").exists())

    def test_occupied_frontend_suggests_backend_only(self):
        with tcp_listener() as port:
            self.env["FRONTEND_PORT"] = str(port)
            self.start()
            self.assertEqual(self.process.wait(timeout=12), 1)
            self.assertIn("--backend-only", self.text())

    def test_occupied_backend_is_not_killed(self):
        with tcp_listener(8080):
            self.start("--backend-only")
            self.assertEqual(self.process.wait(timeout=12), 1)
            self.assertIn("Port 8080 is occupied", self.text())

    def test_second_launcher_refuses_to_run(self):
        with tcp_listener() as port:
            self.database(port)
            self.start("--backend-only")
            self.await_text("Watching for crashes")
            second = subprocess.run(
                ["bash", str(self.root / "start.sh"), "--backend-only"],
                env=self.env, capture_output=True, text=True, timeout=5,
            )
            self.assertEqual(second.returncode, 1)
            self.assertIn("Another start.sh", second.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
