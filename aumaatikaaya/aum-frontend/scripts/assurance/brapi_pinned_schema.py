"""Verify responses against the BrAPI OpenAPI artifact pinned by the roadmap."""

import json
import sys
from hashlib import sha256
from pathlib import Path

from jsonschema import Draft7Validator


def load_spec(path):
    source = Path(path).read_bytes()
    assert sha256(source).hexdigest() == "52ae330a3a2694843eec7ed2e71546b4c9a78c15d741b579d3b329ac525381d8", (
        "Expected the BrAPI OpenAPI artifact pinned in the Plant Sciences roadmap"
    )
    spec = json.loads(source)
    assert spec["info"]["version"] == "2.1"
    return spec


def validate_schema(spec, schema, data):
    Draft7Validator({**schema, "components": spec["components"]}).validate(data)


def validate_response(spec, path, data, method="get"):
    response = spec["paths"][path][method]["responses"]["200"]
    if "$ref" in response:
        response_name = response["$ref"].rsplit("/", 1)[1]
        response = spec["components"]["responses"][response_name]
    validate_schema(spec, response["content"]["application/json"]["schema"], data)


if __name__ == "__main__":
    # Each JSON member on stdin pairs an official GET path with its response.
    pinned = load_spec(sys.argv[1])
    for path, data in json.load(sys.stdin).items():
        validate_response(pinned, path, data)
