// Demo data for the first slice: the same Machines and Sessions as the PWA's
// mock adapter (`web/src/data/mock`), so the two clients can be compared.

import Foundation

/// A fixed control snapshot and the prompts its workers reported.
public enum Demo {
    public static let now: Timestamp = 1_797_010_800_000

    static func minutes(_ m: Int64) -> Timestamp { now - m * 60_000 }

    public static let snapshot = ControlProjectionSnapshot(
        viewRevision: 1, generatedAt: now,
        machines: [
            ControlProjectedMachine(
                machineId: "rtx-pc", displayName: "RTX-PC", registryStatus: .online, freshness: .live, lastSeen: now,
                sessions: [
                    ProjectedSession(id: 128, title: "Qwen Training", state: .running, health: ProjectedHealth(progress: 69),
                                     createdAt: minutes(91), updatedAt: now, currentCommandLabel: "python train.py --config moe.yaml"),
                    ProjectedSession(id: 131, title: "pytest failed", state: .failed, createdAt: minutes(12), updatedAt: minutes(3),
                                     exitCode: 1, currentCommandLabel: "pytest -q tests/parser"),
                    ProjectedSession(id: 133, title: "Tailed fine-tune", state: .waiting, capture: .processLog, createdAt: minutes(40), updatedAt: minutes(1),
                                     currentCommandLabel: "accelerate launch tune.py"),
                    ProjectedSession(id: 135, title: "vLLM", state: .running, createdAt: minutes(72), updatedAt: now,
                                     currentCommandLabel: "vllm serve qwen3-0.6b --port 8000"),
                ],
                events: [],
                metrics: [ProjectedMetrics(at: now, cpuPercent: 41, gpuPercent: 55)]),
            ControlProjectedMachine(
                machineId: "mac-mini", displayName: "Mac Mini", registryStatus: .online, freshness: .live, lastSeen: now,
                sessions: [
                    ProjectedSession(id: 7, title: "npm install", state: .waiting, createdAt: minutes(6), updatedAt: minutes(2),
                                     currentCommandLabel: "npm install"),
                    ProjectedSession(id: 9, title: "Compression", state: .stalled, createdAt: minutes(50), updatedAt: minutes(14),
                                     currentCommandLabel: "zstd -19 dataset.tar"),
                    ProjectedSession(id: 11, title: "zsh", state: .idle, createdAt: minutes(240), updatedAt: minutes(120)),
                ],
                events: [],
                metrics: [ProjectedMetrics(at: now, cpuPercent: 66)]),
            ControlProjectedMachine(
                machineId: "macbook", displayName: "MacBook", registryStatus: .offline, freshness: .offline,
                lastSeen: minutes(14), sessions: [], events: [], metrics: []),
        ])

    /// Questions on screen, as a worker reports them for a WAITING Session.
    public static let prompts: [SessionKey: String] = [
        SessionKey(machineId: "mac-mini", sessionId: 7): "Continue? [y/N]",
        SessionKey(machineId: "rtx-pc", sessionId: 133): "Overwrite checkpoint? [y/N]",
    ]
}
