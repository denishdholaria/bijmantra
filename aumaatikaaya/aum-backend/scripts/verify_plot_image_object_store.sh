#!/usr/bin/env bash
# Probe plot-image storage on disposable RustFS instances using synthetic images.
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 || ! "$1" =~ ^docker\.io/rustfs/rustfs@sha256:[0-9a-f]{64}$ || ${2-} != "" && ${2-} != --application ]]; then
  printf 'Usage: %s docker.io/rustfs/rustfs@sha256:<local-image-digest> [--application]\n' "$0" >&2
  exit 2
fi
script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
if [[ ${2-} == --application ]]; then
  exec bash "$script_dir/../../aum-frontend/scripts/assurance/field-pg.sh" image-uploads "$1"
fi

source "$script_dir/plot_image_storage_fixture.sh"
scratch=$(mktemp -d /tmp/aum-plot-images.XXXXXX)
plot_image_volumes=()
cleanup() {
  plot_image_cleanup
  rm -r -- "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
plot_image_init "$1" "$scratch"
plot_image_create_storage primary

key="$plot_image_bucket/fixtures/plot-01.png"
plot_image_expect_status 200 "$(plot_image_create_png "$key" "$scratch/original.png" /dev/null)" 'Create image'
plot_image_expect_status 412 "$(plot_image_create_png "$key" "$scratch/replacement.png" /dev/null)" 'Conditional replacement'
plot_image_expect_status 403 "$(plot_image_anonymous_status "$key")" 'Anonymous image read'
plot_image_expect_status 200 "$(plot_image_signed_request GET "$key" /dev/null "$scratch/backup.png")" 'Read original image'
cmp "$scratch/original.png" "$scratch/backup.png"
printf 'Verified private read and immutable conditional write for the original PNG fixture.\n'

race_key="$plot_image_bucket/fixtures/concurrent.png"
plot_image_create_png "$race_key" "$scratch/original.png" /dev/null >"$scratch/first-status" &
first_request=$!
plot_image_create_png "$race_key" "$scratch/replacement.png" /dev/null >"$scratch/second-status" &
second_request=$!
wait "$first_request"
wait "$second_request"
case "$(cat "$scratch/first-status"):$(cat "$scratch/second-status")" in
  200:412) winning_file="$scratch/original.png" ;;
  412:200) winning_file="$scratch/replacement.png" ;;
  *) printf 'Concurrent conditional writes did not produce one success and one rejection.\n' >&2; exit 1 ;;
esac
plot_image_expect_status 200 "$(plot_image_signed_request GET "$race_key" /dev/null "$scratch/race-result.png")" 'Read concurrent write winner'
cmp "$winning_file" "$scratch/race-result.png"
printf 'Verified that two concurrent conditional writes preserve exactly one winner.\n'

plot_image_stop_storage
plot_image_start_storage
plot_image_expect_status 200 "$(plot_image_signed_request GET "$key" /dev/null "$scratch/restarted.png")" 'Read image after recreation'
cmp "$scratch/original.png" "$scratch/restarted.png"
plot_image_stop_storage

plot_image_create_storage restore
plot_image_expect_status 404 "$(plot_image_signed_request GET "$key" /dev/null /dev/null)" 'Check empty restore bucket'
plot_image_expect_status 200 "$(plot_image_create_png "$key" "$scratch/backup.png" /dev/null)" 'Restore image'
plot_image_expect_status 200 "$(plot_image_signed_request GET "$key" /dev/null "$scratch/restored.png")" 'Read restored image'
plot_image_expect_status 403 "$(plot_image_anonymous_status "$key")" 'Anonymous restored image read'
cmp "$scratch/original.png" "$scratch/restored.png"
digest=$(sha256sum "$scratch/restored.png")
printf 'Verified byte-identical image recovery from retained storage and from an independent restore. SHA-256 %s\n' "${digest%% *}"
