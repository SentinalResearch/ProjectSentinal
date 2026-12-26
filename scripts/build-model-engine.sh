#!/usr/bin/env bash
# Build sentinal-engine, the program that runs Sentinal's own small model.
#
#   scripts/build-model-engine.sh WORK_DIR OUTPUT_DIR
#
# Fetches the pinned llama.cpp source into WORK_DIR unless it is there, checks
# it against the sha256 below, and puts the program and llama.cpp's licence in
# OUTPUT_DIR. Linux on x86_64 gets a second program, sentinal-engine-avx512, for
# processors with AVX-512 and VNNI: twice as fast there. `sentinal think` picks.
# Change the version only together with the scores in
# docs/MODEL_ENGINE_DESIGN.md.
set -euo pipefail

# llama.cpp v1.1.1
readonly COMMIT="1579b02545274244eb159d204218d8dfab37baf0"
readonly SHA256="4dbb399c78926173db017bf6305c2293193d6701def327ecb886790ec8016862"

die() {
  echo "build-model-engine: $*" >&2
  exit 1
}

[[ $# -eq 2 ]] || die "usage: $0 WORK_DIR OUTPUT_DIR"
command -v cmake >/dev/null 2>&1 || die "cmake is required"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
mkdir -p "$1" "$2"
work="$(cd "$1" && pwd)"
output="$(cd "$2" && pwd)"

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

archive="$work/llama.cpp-$COMMIT.tar.gz"
if [[ ! -f "$archive" ]]; then
  curl --fail --silent --show-error --location --proto '=https' --tlsv1.2 --retry 3 \
    --output "$archive.part" "https://github.com/ggml-org/llama.cpp/archive/$COMMIT.tar.gz"
  mv "$archive.part" "$archive"
fi
[[ "$(sha256_of "$archive")" == "$SHA256" ]] || die "$archive does not match its pinned sha256"

source="$work/llama.cpp-$COMMIT"
if [[ ! -f "$source/include/llama.h" ]]; then
  mkdir -p "$source"
  tar -xzf "$archive" -C "$source" --strip-components 1
fi

# build NAME CMAKE_OPTION...
build() {
  local name="$1"
  shift
  cmake -S "$repo/engine" -B "$work/build-$name" -DCMAKE_BUILD_TYPE=Release \
    -DLLAMA_SOURCE="$source" "$@" >/dev/null
  cmake --build "$work/build-$name" --target sentinal-engine \
    --parallel "${ENGINE_BUILD_JOBS:-4}" >/dev/null
  cp "$work/build-$name/sentinal-engine" "$output/$name"
  strip "$output/$name"
  chmod 755 "$output/$name"
  echo "$output/$name"
}

case "$(uname -s)-$(uname -m)" in
  # The first Apple chip and macOS version Sentinal runs on; Apple's graphics
  # part does the work, so nothing newer is needed on the processor.
  Darwin-arm64)
    build sentinal-engine -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
      -DCMAKE_OSX_ARCHITECTURES=arm64 -DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16
    ;;
  # Without options: AVX2, FMA, F16C and BMI2 (Intel since 2013, AMD since 2015).
  Linux-x86_64)
    build sentinal-engine
    build sentinal-engine-avx512 -DGGML_AVX512=ON -DGGML_AVX512_VNNI=ON
    ;;
  Linux-aarch64)
    build sentinal-engine -DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16
    ;;
  *) die "no engine for $(uname -s) on $(uname -m)" ;;
esac
cp "$source/LICENSE" "$output/LICENSE-llama.cpp"
