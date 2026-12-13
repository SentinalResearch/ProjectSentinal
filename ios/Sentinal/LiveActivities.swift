// The one Live Activity (ROADMAP 4.N, F11): started, updated and ended by the
// app from the Overview it already has. The control cannot push to it yet (that
// needs the paid Developer Program), so the content is marked stale 15 minutes
// after the app last saw it, and the activity says when it was last right.

import ActivityKit
import Foundation
import SentinalKit

@MainActor
final class LiveActivities {
    static let shared = LiveActivities()
    static let staleAfter: TimeInterval = 15 * 60
    private var last: LiveSummary?

    /// What the activity shows for the store, in the layout and appearance chosen in Settings;
    /// only for a real control, never the demo.
    static func summary(_ store: AppStore, layout: LiveLayout, appearance: Appearance) -> LiveSummary? {
        guard store.mode == .live else { return nil }
        return LiveSummary(overview: store.overview, layout: layout,
                           appearance: appearance == .system ? nil : appearance.rawValue.lowercased())
    }

    static var savedLayout: LiveLayout {
        UserDefaults.standard.string(forKey: "settings.liveLayout").flatMap(LiveLayout.init(rawValue:)) ?? .focus
    }

    static var savedAppearance: Appearance {
        UserDefaults.standard.string(forKey: "settings.appearance").flatMap(Appearance.init(rawValue:)) ?? .system
    }

    private var enabled: Bool { UserDefaults.standard.object(forKey: "settings.liveActivities") as? Bool ?? true }

    /// Brings the activity in line with `summary`; nil, off, or signed out ends it.
    func show(_ summary: LiveSummary?, control: String) {
        guard ActivityAuthorizationInfo().areActivitiesEnabled else { return }
        guard enabled, let summary else {
            last = nil
            Task { for activity in Activity<SentinalActivity>.activities { await activity.end(nil, dismissalPolicy: .immediate) } }
            return
        }
        // Same contents: only the stale time would move, which the next real change does anyway.
        let current = Activity<SentinalActivity>.activities.first
        guard summary != last || current == nil || current?.activityState == .stale else { return }
        last = summary
        let content = ActivityContent(state: summary, staleDate: Date().addingTimeInterval(Self.staleAfter))
        if current == nil {
            _ = try? Activity.request(attributes: SentinalActivity(control: control), content: content, pushType: nil)
            return
        }
        Task {
            let all = Activity<SentinalActivity>.activities
            await all.first?.update(content)
            for extra in all.dropFirst() { await extra.end(nil, dismissalPolicy: .immediate) }
        }
    }

    /// Called as the app goes to the background: the times on it keep counting, the rest waits for the app.
    func refreshStaleDate() {
        guard let last else { return }
        let content = ActivityContent(state: last, staleDate: Date().addingTimeInterval(Self.staleAfter))
        Task { await Activity<SentinalActivity>.activities.first?.update(content) }
    }
}
