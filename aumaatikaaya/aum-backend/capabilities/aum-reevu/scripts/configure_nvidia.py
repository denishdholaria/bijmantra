#!/usr/bin/env python3
"""Private, interactive NVIDIA NIM setup. Never accepts a key as a CLI argument."""
import getpass
import json
import os
from pathlib import Path
import re
import shlex
import sys
import tempfile
import urllib.error
import urllib.request

BASE = "https://integrate.api.nvidia.com/v1"
MODEL = "nvidia/nemotron-3.5-super-vl-120b-a12b"


class SetupError(Exception):
    """Contains only operator-safe messages, never upstream bodies or secrets."""


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, request, fp, code, message, headers, newurl):
        return None


def request_json(path, key, body=None):
    request = urllib.request.Request(
        BASE + path,
        data=json.dumps(body).encode() if body is not None else None,
        headers={"Authorization": "Bearer " + key, "Content-Type": "application/json"},
    )
    try:
        with urllib.request.build_opener(NoRedirect()).open(request, timeout=90) as response:
            return json.load(response)
    except urllib.error.HTTPError as error:
        raise SetupError(f"NVIDIA returned HTTP {error.code}. Check key, model access, credits, and rate limits.") from None
    except (OSError, ValueError):
        raise SetupError("Could not read a valid response from NVIDIA. Check network access and retry.") from None


def verify(key, model):
    catalog = request_json("/models", key)
    if not any(item.get("id") == model for item in catalog.get("data", [])):
        raise SetupError("The selected model was not found in NVIDIA's model catalog.")
    body = {
        "model": model, "stream": False, "max_tokens": 128,
        "messages": [{"role": "user", "content": "Reply with one short sentence confirming this AI connection works."}],
    }
    if model == MODEL:
        body["chat_template_kwargs"] = {"enable_thinking": False}
    response = request_json("/chat/completions", key, body)
    try:
        content = response["choices"][0]["message"]["content"]
    except (KeyError, IndexError, TypeError):
        raise SetupError("NVIDIA returned no final answer. Check the model's API and thinking settings.") from None
    if not isinstance(content, str) or not content.strip():
        raise SetupError("NVIDIA returned an empty final answer. Configuration was not saved.")


def save_configuration(path, key, model):
    """Replace only provider settings; preserve unrelated operator assignments."""
    path = Path(path)
    if path.is_symlink():
        raise SetupError("Refusing to replace a symlinked .env.dev file.")
    previous = path.read_text() if path.exists() else ""
    managed = {
        "NVIDIA_API_KEY", "NVIDIA_MODEL", "NVIDIA_BASE_URL", "REEVU_PROVIDER_TIMEOUT_SECS",
        "REEVU_CLOUD_MAX_OUTPUT_TOKENS", "REEVU_OLLAMA_CONTAINER", "OLLAMA_URL", "OLLAMA_MODEL",
        "REEVU_OLLAMA_NUM_THREADS", "REEVU_OLLAMA_MAX_OUTPUT_TOKENS",
    }
    lines = []
    for line in previous.splitlines():
        if line.strip() == key:
            continue  # Repair an accidentally pasted bare credential without echoing it.
        match = re.match(r"\s*(?:export\s+)?([A-Z_][A-Z0-9_]*)\s*=", line)
        if not match or match.group(1) not in managed:
            lines.append(line)
    settings = {"NVIDIA_API_KEY": key, "NVIDIA_MODEL": model, "NVIDIA_BASE_URL": BASE,
                "REEVU_PROVIDER_TIMEOUT_SECS": "90", "REEVU_CLOUD_MAX_OUTPUT_TOKENS": "1024"}
    lines.extend(name + "=" + shlex.quote(value) for name, value in settings.items())
    state = path.parent / ".dev"
    state.mkdir(mode=0o700, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", dir=state, prefix="nvidia-config-", delete=False) as file:
            temporary = Path(file.name)
            os.chmod(temporary, 0o600)
            file.write("\n".join(lines) + "\n")
            file.flush()
            os.fsync(file.fileno())
        os.replace(temporary, path)
    finally:
        if temporary is not None and temporary.exists():
            temporary.unlink()


def main():
    if not sys.stdin.isatty():
        raise SetupError("Run ./start.sh --configure-ai in your own interactive terminal; keys must not be piped or echoed.")
    root = Path(__file__).resolve().parents[4]
    print("Hosted NVIDIA NIM setup — no model runs on this VPS.")
    print("Selected model: " + MODEL)
    print("Verification sends one small prompt to NVIDIA and may use API credits.")
    if input("Continue? [y/N] ").strip().lower() != "y":
        print("Cancelled; no credentials were changed.")
        return
    key = getpass.getpass("NVIDIA NIM API key (hidden): ").strip()
    if not key or any(character.isspace() for character in key):
        raise SetupError("A nonempty API key without whitespace is required.")
    verify(key, MODEL)
    save_configuration(root / ".env.dev", key, MODEL)
    print("Verified a real NVIDIA answer. Saved private server configuration in .env.dev (mode 600).")
    print("Restart start.sh to apply it. The key is never sent to Vite/browser clients.")


if __name__ == "__main__":
    try:
        main()
    except (KeyboardInterrupt, EOFError):
        print("\nCancelled; no credentials were changed.", file=sys.stderr)
        sys.exit(1)
    except SetupError as error:
        print("Setup failed: " + str(error), file=sys.stderr)
        sys.exit(1)
    except Exception:
        # A traceback from an HTTP library may include headers or secret inputs.
        print("Setup failed unexpectedly. No secrets are printed; check filesystem permissions and network configuration.", file=sys.stderr)
        sys.exit(1)
