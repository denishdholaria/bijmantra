#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
exec python3 -IB scripts/deploy_pilot.py "$@"
