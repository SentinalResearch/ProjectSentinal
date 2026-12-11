// The app's state for this slice: the demo snapshot and what the owner did to it.
// The next slice swaps the demo for the control's snapshot and live stream;
// the screens read the same OverviewModel either way.

import Observation
import SwiftUI
import SentinalKit

@MainActor
@Observable
final class AppStore {
    private(set) var snapshot: ControlProjectionSnapshot = Demo.snapshot
    private(set) var prompts: [SessionKey: String] = Demo.prompts
    private(set) var hidden: Set<SessionKey> = []
    var machineFilter: String?
    /// A one-line confirmation such as "Sent y to npm install".
    private(set) var banner: String?
    /// Counts answers and interrupts, so the view can play a haptic.
    private(set) var feedbackTick = 0

    var overview: OverviewModel {
        OverviewModel(snapshot: snapshot, prompts: prompts, hidden: hidden, machineFilter: machineFilter)
    }

    /// Every Session on every Machine, for the Terminals tab and search.
    var allRows: [SessionRow] {
        let all = OverviewModel(snapshot: snapshot, prompts: prompts)
        return all.needs + all.lanes.flatMap(\.rows)
    }

    func row(_ key: SessionKey) -> SessionRow? {
        guard let machine = snapshot.machines.first(where: { $0.machineId == key.machineId }),
              let session = machine.sessions.first(where: { $0.id == key.sessionId }) else { return nil }
        return OverviewModel.row(session, machine: machine, prompt: prompts[key])
    }

    /// Demo only: the answer is "sent" and the Session moves on. The real path sends `y\r` over the Session stream.
    func answer(_ key: SessionKey, with answer: Character) {
        guard let row = row(key), row.canAnswerYesNo else { return }
        update(key) { $0.state = .running }
        prompts[key] = nil
        say("Sent \(answer) to \(row.name)")
    }

    func hide(_ key: SessionKey) {
        hidden.insert(key)
        if let row = row(key) { say("Hid \(row.name)") }
    }

    /// Demo only: the real path sends ^C (0x03) to the PTY after the hold.
    func interrupt(_ key: SessionKey) {
        guard let row = row(key) else { return }
        update(key) { $0.state = .interrupted }
        prompts[key] = nil
        say("Sent ^C to \(row.name)")
    }

    private func say(_ text: String) {
        banner = text
        feedbackTick += 1
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(2.4))
            if self?.banner == text { self?.banner = nil }
        }
    }

    private func update(_ key: SessionKey, _ change: (inout ProjectedSession) -> Void) {
        guard let m = snapshot.machines.firstIndex(where: { $0.machineId == key.machineId }),
              let s = snapshot.machines[m].sessions.firstIndex(where: { $0.id == key.sessionId }) else { return }
        change(&snapshot.machines[m].sessions[s])
    }
}
