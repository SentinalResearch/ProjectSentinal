#!/usr/bin/env bash
# scripts/ship-model.sh with a fake gh: only the listed file is signed and
# published, never as the latest release, and a published model stays as it is.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
test_root="$(mktemp -d "${TMPDIR:-/tmp}/sentinal-ship-model-test.XXXXXX")"
trap 'rm -rf "$test_root"' EXIT

fail() {
  echo "ship model test failed: $*" >&2
  exit 1
}

# The licence and notice in the repository are the listed ones.
(cd "$repo_root/packaging/model" && grep -v '\.gguf$' SHA256SUMS |
  while read -r expected name; do
    if command -v sha256sum >/dev/null 2>&1; then actual="$(sha256sum "$name")"; else actual="$(shasum -a 256 "$name")"; fi
    [[ "${actual%% *}" == "$expected" ]] || exit 1
  done) || fail 'packaging/model/SHA256SUMS does not match LICENSE and NOTICE.txt'
grep -q "readonly TAG=\"$(sed -n 's/^const TAG: &str = "\(.*\)";$/\1/p' "$repo_root/crates/cli/src/think_download.rs")\"" \
  "$repo_root/scripts/ship-model.sh" || fail 'sentinal downloads from another tag than the script publishes'

# A copy of the scripts with a small stand-in for the model.
copy="$test_root/repo"
mkdir -p "$copy/packaging" "$copy/scripts/lib" "$test_root/bin" "$test_root/up"
cp -R "$repo_root/packaging/model" "$copy/packaging/"
cp "$repo_root"/scripts/{ship-model,sign-release}.sh "$copy/scripts/"
cp "$repo_root/scripts/lib/release-signature.sh" "$copy/scripts/lib/"
printf 'the model' >"$test_root/m.gguf"
sed -i.bak "s/^[0-9a-f]*  \(.*\.gguf\)$/$(printf 'the model' | { sha256sum 2>/dev/null || shasum -a 256; } | cut -d' ' -f1)  \1/" \
  "$copy/packaging/model/SHA256SUMS"
rm "$copy/packaging/model/SHA256SUMS.bak"
ssh-keygen -q -t ed25519 -N "" -C ship -f "$test_root/key"
printf 'sentinal-release namespaces="sentinal-release" %s\n' "$(cut -d' ' -f1,2 "$test_root/key.pub")" >"$test_root/allowed"

log="$test_root/calls.log"
: >"$log"
cat >"$test_root/bin/gh" <<FAKE
#!/bin/sh
echo "gh \$*" >>"$log"
case "\$1 \$2" in
  "release view") [ -f "$test_root/published" ] && echo "draft=false"; exit 0 ;;
  "release upload") shift 4; cp "\$@" "$test_root/up/" ;;
  "release edit") touch "$test_root/published" ;;
esac
exit 0
FAKE
chmod 755 "$test_root/bin/gh"
ship() {
  PATH="$test_root/bin:$PATH" bash "$copy/scripts/ship-model.sh" "$1" --key "$test_root/key" \
    --allowed-signers "$test_root/allowed" >"$test_root/stdout" 2>&1
}

# Another file is refused before anything is uploaded.
printf 'another' >"$test_root/other.gguf"
if ship "$test_root/other.gguf"; then fail 'published another file'; fi
! grep -Eq 'release (create|upload|edit)' "$log" || fail "a refused file reached GitHub: $(cat "$log")"

ship "$test_root/m.gguf" || { cat "$test_root/stdout"; fail 'ship-model failed'; }
for file in s2-r4-Q4_0.gguf LICENSE NOTICE.txt SHA256SUMS SHA256SUMS.sig; do
  [[ -f "$test_root/up/$file" ]] || fail "$file was not uploaded"
done
ssh-keygen -Y verify -f "$test_root/allowed" -I sentinal-release -n sentinal-release \
  -s "$test_root/up/SHA256SUMS.sig" <"$test_root/up/SHA256SUMS" >/dev/null 2>&1 || fail 'the signature does not verify'
grep -q 'release create model-1 --draft --latest=false' "$log" || fail 'it did not start as a draft'
grep -q 'release edit model-1 --draft=false --prerelease=false --latest=false' "$log" || fail 'it was not published, or as the latest'
[[ -f "$test_root/m.gguf" ]] || fail 'the model file is gone'

: >"$log"
ship "$test_root/m.gguf" || fail 'a second run failed'
! grep -Eq 'release (create|upload|edit)' "$log" || fail 'a published model was changed'

echo 'ship model test: passed'
