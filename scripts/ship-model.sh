#!/usr/bin/env bash
# Owner-only, on the owner's own computer: publish Sentinal's small model as
# its own GitHub release, which `sentinal think on` downloads from.
#   1. check the file against packaging/model/SHA256SUMS, which is compiled
#      into `sentinal`;
#   2. sign that list with the release key;
#   3. upload the model, its licence and notice, the list and the signature as
#      a draft, then publish it. It is never "Latest": that is Sentinal itself.
# Nothing is published when a step fails; running it again starts over. A new
# model needs a new tag here and in crates/cli/src/think_download.rs.
set -euo pipefail

readonly SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
readonly REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
readonly TAG="model-1"

die() {
  echo "ship-model: $*" >&2
  exit 1
}

usage() {
  cat <<'EOF'
Usage: scripts/ship-model.sh MODEL_FILE [--key KEY] [--allowed-signers FILE]

  MODEL_FILE              the .gguf file named in packaging/model/SHA256SUMS
  --key KEY               release signing key; default: key=PATH in .release.local
  --allowed-signers FILE  pinned keys (default: packaging/release-keys/allowed_signers)
EOF
}

model="${1:-}"
[[ "$model" != -h && "$model" != --help ]] || { usage; exit 0; }
[[ -f "$model" ]] || { usage >&2; die "no model file '$model'"; }
shift
key=""
allowed="$REPO_ROOT/packaging/release-keys/allowed_signers"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --key) key="${2:-}"; shift 2 ;;
    --allowed-signers) allowed="${2:-}"; shift 2 ;;
    *) die "unknown argument '$1'" ;;
  esac
done
if [[ -z "$key" && -f "$REPO_ROOT/.release.local" ]]; then
  key="$(sed -n 's/^key=//p' "$REPO_ROOT/.release.local" | head -n 1)"
  key="${key/#\~/$HOME}"
fi
[[ -n "$key" && -f "$key" ]] || die "no release key: pass --key PATH or put key=PATH in .release.local"
command -v gh >/dev/null 2>&1 || die "the GitHub CLI (gh) is required"

state="$(gh release view "$TAG" --json isDraft --jq '"draft=\(.isDraft)"' 2>/dev/null || true)"
if [[ "$state" == "draft=false" ]]; then
  echo "$TAG is already published. A published model never changes."
  exit 0
fi

work="$(mktemp -d "${TMPDIR:-/tmp}/sentinal-model.XXXXXX")"
trap 'rm -rf "$work"' EXIT
cp "$REPO_ROOT"/packaging/model/{LICENSE,NOTICE.txt,SHA256SUMS} "$work/"
name="$(awk '$2 ~ /\.gguf$/ { print $2 }' "$work/SHA256SUMS")"
[[ -n "$name" ]] || die "packaging/model/SHA256SUMS names no model"
# A second name for the same file where that works: it is large.
ln "$model" "$work/$name" 2>/dev/null || cp "$model" "$work/$name"

echo "Checking $name and signing (your key may ask for its passphrase or a touch)…"
bash "$SCRIPT_DIR/sign-release.sh" --dir "$work" --key "$key" --allowed-signers "$allowed" >/dev/null

if [[ -z "$state" ]]; then
  gh release create "$TAG" --draft --latest=false --target main \
    --title "Sentinal's small model" --notes-file "$work/NOTICE.txt" >/dev/null
fi
echo "Uploading…"
gh release upload "$TAG" --clobber "$work/$name" "$work/LICENSE" "$work/NOTICE.txt" \
  "$work/SHA256SUMS" "$work/SHA256SUMS.sig"
gh release edit "$TAG" --draft=false --prerelease=false --latest=false >/dev/null
echo "Published. Any Mac or Linux Machine gets it with: sentinal think on"
