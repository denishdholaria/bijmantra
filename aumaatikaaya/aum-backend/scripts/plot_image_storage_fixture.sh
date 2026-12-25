#!/usr/bin/env bash
# Shared loopback storage for the plot-image application and object-store rehearsals.

plot_image_init() {
  local digest=$1 directory=$2
  if [[ ! "$digest" =~ ^docker\.io/rustfs/rustfs@sha256:[0-9a-f]{64}$ ]]; then
    printf 'Supply a local RustFS image by digest.\n' >&2
    return 2
  fi
  podman image exists "$digest" || return
  plot_image_digest=$digest
  plot_image_instance="aum-plot-images-${directory##*.}"
  plot_image_container=''
  plot_image_volumes=()
  plot_image_bucket=plot-image-verification

  python3 - "$directory" <<'PY'
import struct
import sys
import zlib
from pathlib import Path

directory = Path(sys.argv[1])

def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

for name, pixel in (("original", b"\x00\x20\x80\x20"), ("replacement", b"\x00\x80\x20\x20")):
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(pixel)) + chunk(b"IEND", b"")
    (directory / f"{name}.png").write_bytes(png)
PY
}

plot_image_start_storage() {
  local address attempt
  plot_image_container=$(podman create --pull=never --cgroups=disabled --name "$plot_image_instance" \
    --publish 127.0.0.1::9000 -v "$plot_image_volume:/data" \
    --env RUSTFS_ACCESS_KEY --env RUSTFS_SECRET_KEY --env RUSTFS_CONSOLE_ENABLE=false \
    "$plot_image_digest" /data)
  podman start "$plot_image_container" >/dev/null
  address=$(podman port "$plot_image_container" 9000/tcp)
  plot_image_endpoint="http://$address"
  for ((attempt=0; attempt<60; attempt++)); do
    if curl --disable --silent --fail --max-time 2 --noproxy '*' "$plot_image_endpoint/health/ready" >/dev/null; then return; fi
    sleep 1
  done
  printf 'The disposable object store did not become ready.\n' >&2
  return 1
}

plot_image_stop_storage() {
  podman stop -t 10 "$plot_image_container" >/dev/null
  podman rm "$plot_image_container" >/dev/null
  plot_image_container=''
}

plot_image_cleanup() {
  if [[ -n "${plot_image_container-}" ]]; then podman rm -f "$plot_image_container" >/dev/null 2>&1 || true; fi
  local volume
  for volume in "${plot_image_volumes[@]}"; do podman volume rm "$volume" >/dev/null 2>&1 || true; done
}

plot_image_signed_request() {
  local method=$1 key=$2 body=$3 result=$4 digest
  shift 4
  digest=$(sha256sum "$body")
  printf 'user = "%s:%s"\n' "$RUSTFS_ACCESS_KEY" "$RUSTFS_SECRET_KEY" |
    curl --disable --config - --silent --show-error --max-time 20 --noproxy '*' --request "$method" \
      --aws-sigv4 'aws:amz:us-east-1:s3' --header "x-amz-content-sha256: ${digest%% *}" \
      --output "$result" --write-out '%{http_code}' "$@" "$plot_image_endpoint/$key"
}

plot_image_create_png() {
  local key=$1 body=$2 result=$3
  plot_image_signed_request PUT "$key" "$body" "$result" \
    --header 'If-None-Match: *' --header 'Content-Type: image/png' --upload-file "$body"
}

plot_image_anonymous_status() {
  curl --disable --silent --show-error --max-time 20 --noproxy '*' --output /dev/null \
    --write-out '%{http_code}' "$plot_image_endpoint/$1"
}

plot_image_expect_status() {
  local expected=$1 actual=$2 operation=$3
  if [[ "$actual" != "$expected" ]]; then
    printf '%s returned HTTP %s, expected %s.\n' "$operation" "$actual" "$expected" >&2
    exit 1
  fi
}

plot_image_create_storage() {
  local label=$1
  plot_image_volume=$(podman volume create "$plot_image_instance-$label")
  plot_image_volumes+=("$plot_image_volume")
  export RUSTFS_ACCESS_KEY RUSTFS_SECRET_KEY
  RUSTFS_ACCESS_KEY=$(openssl rand -hex 12)
  RUSTFS_SECRET_KEY=$(openssl rand -hex 24)
  plot_image_start_storage
  plot_image_expect_status 200 "$(plot_image_signed_request PUT "$plot_image_bucket" /dev/null /dev/null)" 'Create bucket'
}

plot_image_export_api_config() {
  export AUM_PLOT_IMAGE_S3_ENDPOINT="$plot_image_endpoint" AUM_PLOT_IMAGE_S3_BUCKET="$plot_image_bucket"
  export AUM_PLOT_IMAGE_S3_REGION=us-east-1 AUM_PLOT_IMAGE_S3_ACCESS_KEY="$RUSTFS_ACCESS_KEY"
  export AUM_PLOT_IMAGE_S3_SECRET_KEY="$RUSTFS_SECRET_KEY"
}
