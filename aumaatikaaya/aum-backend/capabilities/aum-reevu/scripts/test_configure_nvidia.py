"""Offline tests; no provider account, real credentials, or app database access."""
import importlib.util
import io
from pathlib import Path
import shlex
import tempfile
import unittest
from unittest.mock import patch
import urllib.error

spec = importlib.util.spec_from_file_location("configure_nvidia", Path(__file__).with_name("configure_nvidia.py"))
setup = importlib.util.module_from_spec(spec)
spec.loader.exec_module(setup)


class ConfigureTests(unittest.TestCase):
    def test_private_file_preserves_unrelated_settings_and_disables_local_model(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / ".env.dev"
            path.write_text("DATABASE_URL='fixture-db'\nRUST_LOG=debug\nNVIDIA_API_KEY=old\nOLLAMA_URL=http://127.0.0.1:11434\nREEVU_OLLAMA_CONTAINER=fixture\n")
            key = "fixture'$(not-a-shell-command)"
            setup.save_configuration(path, key, setup.MODEL)
            text = path.read_text()
            self.assertIn("DATABASE_URL='fixture-db'", text)
            self.assertIn("RUST_LOG=debug", text)
            self.assertNotIn("OLLAMA_URL=", text)
            self.assertNotIn("REEVU_OLLAMA_CONTAINER=", text)
            self.assertEqual(text.count("NVIDIA_API_KEY="), 1)
            line = next(line for line in text.splitlines() if line.startswith("NVIDIA_API_KEY="))
            self.assertEqual(shlex.split(line.split("=", 1)[1]), [key])
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)

    def test_rejects_symlink_without_touching_its_target(self):
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "operator-file"
            target.write_text("keep")
            path = Path(directory) / ".env.dev"
            path.symlink_to(target)
            with self.assertRaises(setup.SetupError):
                setup.save_configuration(path, "fixture", setup.MODEL)
            self.assertEqual(target.read_text(), "keep")

    def test_verification_uses_exact_model_and_disables_thinking(self):
        with patch.object(setup, "request_json", side_effect=[
            {"data": [{"id": setup.MODEL}]}, {"choices": [{"message": {"content": "Connected"}}]},
        ]) as request:
            setup.verify("fixture-key", setup.MODEL)
            self.assertEqual(request.call_count, 2)
            self.assertEqual(request.call_args.args[0], "/chat/completions")
            self.assertEqual(request.call_args.args[2]["model"], setup.MODEL)
            self.assertFalse(request.call_args.args[2]["chat_template_kwargs"]["enable_thinking"])

    def test_empty_final_answer_does_not_count_as_a_success(self):
        with patch.object(setup, "request_json", side_effect=[
            {"data": [{"id": setup.MODEL}]}, {"choices": [{"message": {"reasoning_content": "private"}}]},
        ]):
            with self.assertRaises(setup.SetupError):
                setup.verify("fixture-key", setup.MODEL)

    def test_http_failures_do_not_echo_upstream_secrets(self):
        error = urllib.error.HTTPError(setup.BASE, 401, "fixture-secret", {}, io.BytesIO(b"fixture-secret"))
        with patch.object(setup.urllib.request, "build_opener") as opener:
            opener.return_value.open.side_effect = error
            with self.assertRaises(setup.SetupError) as caught:
                setup.request_json("/models", "fixture-secret")
            self.assertNotIn("fixture-secret", str(caught.exception))
            self.assertIn("401", str(caught.exception))


if __name__ == "__main__":
    unittest.main(verbosity=2)
