# Install `just`: https://github.com/casey/just  (brew install just / cargo install just)
# Run `just` with no arguments to list commands.

default:
    @just --list

# Format all code
fmt:
    cargo fmt --all

# Run all fast tests
test:
    cargo test --workspace

# Lint with warnings as errors
lint:
    cargo clippy --workspace --all-targets --all-features -- -D warnings

# Generate TypeScript protocol bindings, or verify committed bindings with --check
gen-ts mode="":
    #!/usr/bin/env bash
    set -euo pipefail
    destination="$(pwd)/web/src/protocol"
    output="$(mktemp -d)"
    trap 'rm -rf "$output"' EXIT
    case "{{mode}}" in
      "")
        ;;
      "--check")
        ;;
      *)
        echo "usage: just gen-ts [--check]" >&2
        exit 2
        ;;
    esac
    TS_RS_EXPORT_DIR="$output" TS_RS_LARGE_INT=number \
      cargo test -p protocol --features ts export_bindings --quiet
    if [[ "{{mode}}" == "--check" ]]; then
      diff -ru "$destination" "$output"
    else
      mkdir -p "$destination"
      find "$destination" -maxdepth 1 -type f -name '*.ts' -delete
      cp "$output"/*.ts "$destination"/
    fi

# Everything CI runs. Run this before every commit.
check:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets --all-features -- -D warnings
    cargo test --workspace
    just gen-ts --check
    pnpm -C web check
    pnpm -C web build
    python3 -m unittest discover -s eval -p 'test_*.py'
    python3 -m unittest discover -s intelligence/tests -p 'test_*.py'
    bash scripts/tests/run-network-test.sh
    bash scripts/tests/run-dev-test.sh
    bash scripts/tests/promote-dev-test.sh
    bash scripts/tests/run-roles-test.sh
    bash scripts/tests/install-worker-test.sh
    bash scripts/tests/shell-path-test.sh
    bash scripts/tests/bash-preexec-test.sh
    bash scripts/tests/macos-signing-test.sh
    bash scripts/tests/setup-doc-test.sh
    bash scripts/tests/deployment-plan-test.sh
    bash scripts/tests/package-release-test.sh
    bash scripts/tests/notification-examples-test.sh
    bash scripts/tests/release-workflow-test.sh
    bash scripts/tests/receive-release-test.sh
    bash scripts/tests/release-signature-test.sh
    bash scripts/tests/github-install-test.sh
    bash scripts/tests/ship-release-test.sh
    bash scripts/tests/ship-model-test.sh

# Start the daemon and web UI on this machine's Tailscale IPv4 address
network *args:
    bash scripts/run-network.sh {{args}}

# Run this checkout as an isolated dev Sentinal: own data, no link to any control
dev *args:
    bash scripts/run-dev.sh {{args}}

# Run a `sentinal` command against the dev environment, e.g. `just dev-cli ls`
dev-cli *args:
    bash scripts/dev-cli.sh {{args}}

# Merge dev into main after every automated check passes; pushes nothing
promote:
    bash scripts/promote-dev.sh

# Watch an AI agent use the running dev environment: token, job, progress, question, revocation
dev-agent *args:
    python3 scripts/dev-agent-demo.py {{args}}

# Start only the worker daemon on this Machine's exact Tailscale address
agent *args:
    bash scripts/run-agent.sh {{args}}

# Start the real-data UI for the installed control, or one selected worker
control *args:
    bash scripts/run-control.sh {{args}}

# Install or upgrade the per-user worker from this checked-out source tree
install-worker *args:
    bash scripts/install-worker.sh install {{args}}

# Uninstall worker programs while retaining config and data by default
uninstall-worker *args:
    bash scripts/install-worker.sh uninstall {{args}}

# Build one verified worker artifact for an exact supported target
package-worker version target output="dist":
    bash scripts/build-worker-release.sh --version {{version}} --target {{target}} --output "$(cd . && pwd)/{{output}}"

# Atomically publish one worker artifact to the private package directory
publish-worker version package_dir artifact:
    bash scripts/publish-worker-release.sh publish --version {{version}} --package-dir {{package_dir}} --artifact {{artifact}}

# On the control: receive a GitHub release, verify provenance and hashes, publish it, and update this control
receive-release version *args:
    bash scripts/receive-release.sh --version {{version}} {{args}}

# Move the stable package pointer to an existing immutable release
rollback-worker version package_dir:
    bash scripts/publish-worker-release.sh rollback --version {{version}} --package-dir {{package_dir}}

# Start the fixture-backed UI explicitly for a local product demonstration
demo:
    VITE_DATA=mock pnpm -C web dev --host 127.0.0.1 --port 5173 --strictPort

# Start the fixture-backed UI with repeatable Settings → Simulation controls
user-test:
    VITE_DATA=mock pnpm -C web dev --host 127.0.0.1 --port 5173 --strictPort

# Slow tests that need a real shell / PTY
test-integration:
    cargo test --workspace -- --ignored

# Host-local integration suite (F14): real shells, PTYs, sockets and daemons,
# without the real-Tailnet, controlling-terminal and timing tests
test-local-integration:
    cargo test --workspace -- --ignored --skip enrollment_tailnet_integration --skip tailnet_bootstrap_integration --skip hook_benchmark --skip raw_terminal_integration

# Type-check and run the fast web tests
web-check:
    pnpm -C web check

# Native iOS app (macOS only): SentinalKit tests against the protocol fixtures, then a simulator build
ios-check:
    swift test --package-path ios/SentinalKit
    xcodebuild -project ios/Sentinal.xcodeproj -scheme Sentinal -sdk iphonesimulator -skipPackagePluginValidation -quiet build

# Run the browser smoke test against a daemon with the fake PTY backend
test-e2e:
    pnpm -C web test:e2e

# Run all fast checks and the isolated browser acceptance suite
acceptance: check test-e2e

# Fast offline tests for the translator datasets, formats and the intelligence service
test-intelligence:
    python3 -m unittest discover -s eval -p 'test_*.py'
    python3 -m unittest discover -s intelligence/tests -p 'test_*.py'

# On the GPU machine: fine-tune FunctionGemma 270M as the screen translator.
# Checks the chat template first; set HF_TOKEN after accepting the Gemma licence.
train-functiongemma output="runs/functiongemma-270m-sft" *args:
    python3 eval/generate.py --train 5000
    python3 eval/finetune/train_sft.py --format functiongemma --check-template --train eval/data/train.jsonl --dev eval/data/dev.jsonl --output {{output}}
    python3 eval/finetune/train_sft.py --format functiongemma --train eval/data/train.jsonl --dev eval/data/dev.jsonl --output {{output}} {{args}}

# The dataset and eval code as one zip for eval/finetune/functiongemma_colab.ipynb
colab-bundle:
    python3 eval/generate.py --train 5000
    mkdir -p dist/colab && rm -f dist/colab/sentinal-eval.zip
    zip -q -r dist/colab/sentinal-eval.zip eval -x '*/__pycache__/*' 'eval/data/baseline*' 'eval/data/report*'
    @echo "dist/colab/sentinal-eval.zip: upload it in the notebook's step 3"

# Owner only, on your own machine: tag, wait for the build, sign, and publish
# one release (key from .release.local: key=PATH). Re-run to resume.
ship version:
    bash scripts/ship-release.sh {{version}}

# Owner-only: sign and publish the small model that `sentinal think on` downloads
ship-model file:
    bash scripts/ship-model.sh {{file}}
