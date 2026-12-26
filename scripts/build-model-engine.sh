#!/usr/bin/env bash
# Build sentinal-engine, the program that runs Sentinal's own small model.
#
#   scripts/build-model-engine.sh WORK_DIR OUTPUT_DIR
#
# Fetches the pinned llama.cpp source into WORK_DIR unless it is there, checks
# it against the sha256 below, and puts the program and llama.cpp's licence in
# OUTPUT_DIR. On Linux, ZIG must name the Zig that scripts/fetch-terminal-engine.sh
# fetched: it links musl (MIT), so no part of glibc (LGPL) is in the program.
# ENGINE_LINUX_ARCH (x86_64, aarch64) builds for Linux from any computer. Linux on x86_64 gets a second program, sentinal-engine-avx512, for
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
  chmod 755 "$output/$name"
  echo "$output/$name"
}

# The compiler for Linux on ARCH, as four programs that CMake can call. CPU is
# Zig's name for the oldest processor that must run the program.
use_zig() {
  local arch="$1" cpu="$2" tool
  : "${ZIG:?ZIG must name the pinned Zig; run scripts/fetch-terminal-engine.sh first}"
  mkdir -p "$work/zig-$arch"
  for tool in cc c++ ar ranlib; do
    case "$tool" in
      cc | c++) printf '#!/bin/sh\nexec "%s" %s -target %s-linux-musl -mcpu=%s "$@"\n' "$ZIG" "$tool" "$arch" "$cpu" ;;
      *) printf '#!/bin/sh\nexec "%s" %s "$@"\n' "$ZIG" "$tool" ;;
    esac >"$work/zig-$arch/$tool"
    chmod 755 "$work/zig-$arch/$tool"
  done
  linux=(-DCMAKE_SYSTEM_NAME=Linux "-DCMAKE_SYSTEM_PROCESSOR=$arch"
    "-DCMAKE_C_COMPILER=$work/zig-$arch/cc" "-DCMAKE_CXX_COMPILER=$work/zig-$arch/c++"
    "-DCMAKE_AR=$work/zig-$arch/ar" "-DCMAKE_RANLIB=$work/zig-$arch/ranlib")
}

platform="$(uname -s)-$(uname -m)"
[[ -z "${ENGINE_LINUX_ARCH:-}" ]] || platform="Linux-$ENGINE_LINUX_ARCH"
case "$platform" in
  # The first Apple chip and macOS version Sentinal runs on; Apple's graphics
  # part does the work, so nothing newer is needed on the processor.
  Darwin-arm64)
    build sentinal-engine -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
      -DCMAKE_OSX_ARCHITECTURES=arm64 -DGGML_CPU_ARM_ARCH=armv8.2-a+dotprod+fp16
    strip "$output/sentinal-engine"
    ;;
  # Intel since 2013, AMD since 2015. Named here: llama.cpp leaves them out
  # when it builds for another computer, which is ten times slower.
  Linux-x86_64)
    use_zig x86_64 baseline
    linux+=(-DGGML_SSE42=ON -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_BMI2=ON)
    build sentinal-engine "${linux[@]}"
    build sentinal-engine-avx512 "${linux[@]}" -DGGML_AVX512=ON -DGGML_AVX512_VNNI=ON
    ;;
  Linux-aarch64)
    use_zig aarch64 generic+v8_2a+dotprod+fullfp16
    build sentinal-engine "${linux[@]}"
    ;;
  *) die "no engine for $platform" ;;
esac
cat "$source/LICENSE" "$repo/engine/NOTICES.txt" >"$output/LICENSE-llama.cpp"
