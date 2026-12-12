import SentinalKit
import SwiftUI

/// The live island (glass spec §4, mobile §1): the only permanent chrome.
/// The mark, a back button on detail pages, where you are, one dot per
/// Session that needs you, and their count. Tapping a dot opens that Session.
public struct Island<Trailing: View>: View {
    let store: SessionStore
    let location: String
    var context: String?
    var onBack: (() -> Void)?
    let open: (SessionID) -> Void
    /// Opens a place from the location's menu; nil shows a plain label.
    var places: ((Place) -> Void)?
    var hiddenCount = 0
    @ViewBuilder var trailing: Trailing

    public init(
        store: SessionStore, location: String, context: String? = nil, onBack: (() -> Void)? = nil,
        open: @escaping (SessionID) -> Void, places: ((Place) -> Void)? = nil, hiddenCount: Int = 0,
        @ViewBuilder trailing: () -> Trailing
    ) {
        self.store = store
        self.location = location
        self.context = context
        self.onBack = onBack
        self.open = open
        self.places = places
        self.hiddenCount = hiddenCount
        self.trailing = trailing()
    }

    public var body: some View {
        let attention = store.attention
        HStack(spacing: 10) {
            SentinalMark(size: 17)
            if let onBack {
                Button(action: onBack) {
                    Text("‹ Back").font(Theme.ui(12))
                        .foregroundStyle(Theme.text2)
                        .padding(.horizontal, 9).padding(.vertical, 4)
                        .background(Capsule().fill(Theme.chip))
                }
                .buttonStyle(.plain)
                .keyboardShortcut("[", modifiers: .command)
            }
            if let context {
                Text(context).font(Theme.mono(11.5)).foregroundStyle(Theme.text3).lineLimit(1)
                Text("›").font(Theme.ui(12)).foregroundStyle(Theme.text3)
            }
            if let places {
                Menu {
                    ForEach(Place.menu, id: \.self) { place in
                        Button(place == .hidden && hiddenCount > 0 ? "Hidden (\(hiddenCount))" : place.title) { places(place) }
                    }
                } label: {
                    // One Text, so the chevron stays after the name on every platform.
                    (Text(location).font(Theme.ui(13, .bold)).foregroundStyle(Theme.text1)
                        + Text("  ") + Text(Image(systemName: "chevron.down")).font(.system(size: 8, weight: .bold)).foregroundStyle(Theme.text3))
                        .lineLimit(1)
                }
                .menuStyle(.borderlessButton)
                .menuIndicator(.hidden)
                .fixedSize()
            } else {
                Text(location).font(Theme.ui(13, .bold)).foregroundStyle(Theme.text1).lineLimit(1)
            }
            if !attention.isEmpty {
                HStack(spacing: 6) {
                    ForEach(attention.prefix(4)) { live in
                        Button { open(live.id) } label: {
                            Circle().fill(Theme.color(live.state)).frame(width: 7, height: 7)
                                .padding(3).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .help("\(live.name): \(stateWord(live.state))")
                    }
                }
                .padding(.leading, 4)
                Text("\(attention.count)")
                    .font(Theme.ui(11.5, .bold))
                    .foregroundStyle(.white)
                    .frame(minWidth: 22, minHeight: 22)
                    .background(Circle().fill(Theme.accent))
                    .accessibilityLabel("\(attention.count) need you")
            }
            trailing
        }
        .padding(.leading, 16)
        .padding(.trailing, 8)
        .frame(height: 44)
        .background(Capsule().fill(Theme.glassBar))
        .overlay(Capsule().strokeBorder(Theme.glassEdge, lineWidth: 1))
        .shadow(color: .black.opacity(0.45), radius: 24, y: 12)
    }
}

/// The island's round menu button ("/" on the web).
public struct IslandButton<Content: View>: View {
    @ViewBuilder var content: Content

    public init(@ViewBuilder content: () -> Content) { self.content = content() }

    public var body: some View {
        Menu {
            content
        } label: {
            Image(systemName: "ellipsis")
                .font(.system(size: 12, weight: .semibold))
                .foregroundStyle(Theme.text1)
                .frame(width: 28, height: 28)
                .background(Circle().strokeBorder(Theme.glassEdge, lineWidth: 1))
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
    }
}
