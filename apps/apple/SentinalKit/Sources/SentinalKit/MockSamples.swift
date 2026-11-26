import Foundation

/// The sample Machine, Commands, Events, Recipes and agent chat the mock
/// feed answers with, so every screen has something real-looking to show.
enum MockSamples {
    static let minute: Timestamp = 60_000

    static func machine() -> Machine {
        Machine(id: "mock", name: "Sample Mac", os: "MACOS", cpu: "Apple M2 Pro", cpuCores: 12,
                ramBytes: 32 << 30, gpus: [Gpu(name: "Apple M2 Pro GPU", vramBytes: nil)])
    }

    static func details(now: Timestamp) -> MachineDetails {
        MachineDetails(hostname: "sample-mac.local", osVersion: "macOS 27.0", kernelVersion: "Darwin 27.0.0",
                       daemonVersion: "2.12.0", startedAt: now - 26 * 60 * minute, bind: "127.0.0.1:7420")
    }

    static func metrics(now: Timestamp, tick: Int) -> MachineMetrics {
        let wobble = Double((tick * 7) % 11)
        return MachineMetrics(at: now, cpuPercent: 38 + wobble, ramUsedBytes: (19 << 30) + Int64(tick % 5) << 28,
                              ramTotalBytes: 32 << 30,
                              gpus: [GpuMetrics(index: 0, utilPercent: 82 + wobble / 2, vramUsedBytes: 14 << 30,
                                                vramTotalBytes: 24 << 30, tempC: 64)])
    }

    /// One Command per sample Session, plus earlier ones for history.
    static func commands(now: Timestamp) -> [Command] {
        func command(_ id: Int, _ session: SessionID, _ text: String, cwd: String, startedAgo: Timestamp,
                     tookMinutes: Timestamp? = nil, exit: Int? = nil, kind: String) -> Command {
            Command(id: id, sessionId: session, machineId: "mock", text: text, cwd: cwd,
                    startedAt: now - startedAgo * minute,
                    finishedAt: tookMinutes.map { now - (startedAgo - $0) * minute }, exitCode: exit, class: kind)
        }
        let layout = "~/work/layout-tests"
        return [
            command(1010, 101, "python queue.py --jobs 22", cwd: layout, startedAgo: 64, kind: "OTHER"),
            command(1020, 102, "python run.py --model gemma --job 1", cwd: layout, startedAgo: 51, kind: "ML_TRAINING"),
            command(1030, 103, "python run.py --model gemma --job 2", cwd: layout, startedAgo: 22, kind: "ML_TRAINING"),
            command(1040, 104, "python run.py --model ministral --job 1", cwd: layout, startedAgo: 9, kind: "ML_TRAINING"),
            command(1050, 105, "python run.py --model ministral --job 2", cwd: layout, startedAgo: 30, tookMinutes: 12, exit: 1, kind: "ML_TRAINING"),
            command(1060, 106, "python run.py --model qwen --job 1", cwd: layout, startedAgo: 80, tookMinutes: 41, exit: 0, kind: "ML_TRAINING"),
            command(2010, 201, "claude", cwd: "~/work/sentinal", startedAgo: 18, kind: "OTHER"),
            command(2020, 202, "python train.py --config moe.yaml", cwd: "~/Projects/TIM", startedAgo: 140, kind: "ML_TRAINING"),
            command(2030, 203, "cargo build --release", cwd: "~/work/sentinal", startedAgo: 35, tookMinutes: 4, exit: 0, kind: "BUILD"),
            command(2040, 204, "npm test", cwd: "~/work/site", startedAgo: 300, tookMinutes: 2, exit: 0, kind: "TEST"),
            command(1001, 202, "python prepare.py --shards 64", cwd: "~/Projects/TIM", startedAgo: 190, tookMinutes: 38, exit: 0, kind: "OTHER"),
            command(1002, 203, "cargo test --workspace", cwd: "~/work/sentinal", startedAgo: 50, tookMinutes: 9, exit: 0, kind: "TEST"),
        ]
    }

    /// A few notable Events per Session, oldest first.
    static func events(now: Timestamp) -> [Event] {
        var id = 5000
        func event(_ session: SessionID, _ ago: Timestamp, _ kind: Event.Kind) -> Event {
            id += 1
            return Event(id: id, sessionId: session, at: now - ago * minute, kind: kind)
        }
        return [
            event(202, 140, .commandStarted(text: "python train.py --config moe.yaml")),
            event(202, 95, .checkpointCreated(path: "ckpt/epoch_20.pt")),
            event(202, 61, .warningDetected(message: "VRAM usage high (96 %)")),
            event(202, 12, .checkpointCreated(path: "ckpt/epoch_40.pt")),
            event(105, 30, .commandStarted(text: "python run.py --model ministral --job 2")),
            event(105, 19, .errorDetected(message: "RuntimeError: CUDA out of memory at page 212")),
            event(105, 18, .commandFinished(exitCode: 1)),
            event(102, 51, .commandStarted(text: "python run.py --model gemma --job 1")),
            event(201, 18, .commandStarted(text: "claude")),
            event(203, 35, .commandStarted(text: "cargo build --release")),
            event(203, 31, .commandFinished(exitCode: 0)),
        ]
    }

    static let recipes: [Recipe] = [
        Recipe(id: "layout-run", name: "Layout test run", category: "ML_TRAINING", project: "layout-tests", machineId: nil,
               command: "python run.py --model {model} --job {job}",
               params: [.init(name: "model", default: "gemma", description: "gemma, ministral or qwen"),
                        .init(name: "job", default: "1", description: nil)]),
        Recipe(id: "cargo-test", name: "Cargo test", category: "TEST", project: "sentinal", machineId: nil,
               command: "cargo test {package}", params: [.init(name: "package", default: "--workspace", description: nil)]),
        Recipe(id: "vllm", name: "Qwen vLLM server", category: "SERVER", project: nil, machineId: "mock",
               command: "vllm serve Qwen/Qwen3-8B --port {port}", params: [.init(name: "port", default: "8000", description: nil)]),
    ]

    static func chat(now: Timestamp) -> [ChatEntry] {
        let entries: [(Timestamp, ChatEntry.Item)] = [
            (17, .user("The session smoke test is flaky on CI. Find out why and fix it.")),
            (16, .agent("I'll run it a few times to see how it fails.")),
            (16, .tool(tool: "Bash", summary: "pnpm -C web test:e2e session-smoke --repeat-each 5")),
            (12, .toolResult(ok: false, preview: "2 of 5 runs failed: timed out waiting for 'attached'")),
            (11, .agent("It waits for the terminal before the WebSocket is open. I'll wait for the socket first.")),
            (9, .tool(tool: "Read", summary: "web/e2e/session-smoke.spec.ts")),
            (2, .agent("I need permission to edit the test file.")),
        ]
        return entries.map { ChatEntry(at: now - $0.0 * minute, item: $0.1) }
    }
}
