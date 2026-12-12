import Observation
import SentinalKit
import SwiftUI

/// Where the app can be, as the web's routes (`web/src/routes/app/pages.tsx`).
public enum Place: Hashable, Sendable {
    case overview
    case session(SessionID)
    case history
    case recipes
    case machine
    case hidden

    /// The places the island's menu lists, in the web's order.
    public static let menu: [Place] = [.overview, .history, .recipes, .machine, .hidden]

    public var title: String {
        switch self {
        case .overview: return "Overview"
        case .session: return "Session"
        case .history: return "History"
        case .recipes: return "Recipes"
        case .machine: return "Machine"
        case .hidden: return "Hidden"
        }
    }
}

/// The current place plus back history (the web's sheet stack, flattened).
@MainActor
@Observable
public final class Navigator {
    public private(set) var current: Place = .overview
    public private(set) var history: [Place] = []

    public init() {}

    public var canGoBack: Bool { !history.isEmpty }

    /// Goes somewhere new; the old place goes on the back stack.
    public func go(_ place: Place) {
        guard place != current else { return }
        history.append(current)
        if history.count > 20 { history.removeFirst() }
        current = place
    }

    public func back() {
        current = history.popLast() ?? .overview
    }

    public func reset() {
        current = .overview
        history = []
    }
}

/// The app under the live island: the current place's page, with the island
/// floating on top. Mac and iPhone both use it; `settings` fills the
/// island's ⋯ menu.
public struct MainShell<Settings: View>: View {
    let model: AppModel
    var islandTop: CGFloat
    var contentTop: CGFloat
    @ViewBuilder var settings: Settings

    public init(model: AppModel, islandTop: CGFloat = 14, contentTop: CGFloat = 76, @ViewBuilder settings: () -> Settings) {
        self.model = model
        self.islandTop = islandTop
        self.contentTop = contentTop
        self.settings = settings()
    }

    private var navigator: Navigator { model.navigator }

    public var body: some View {
        ZStack(alignment: .top) {
            page
            island.padding(.top, islandTop).padding(.horizontal, 16)
        }
    }

    @ViewBuilder private var page: some View {
        let open: (SessionID) -> Void = { navigator.go(.session($0)) }
        switch navigator.current {
        case .overview:
            OverviewView(store: model.store, topInset: contentTop, open: open)
        case .session(let id):
            if let live = model.store.sessions[id] {
                SessionDetailView(model: model, live: live, topInset: contentTop)
            } else {
                PageFrame(topInset: contentTop) {
                    Text("This Session is gone.").font(Theme.ui(15)).foregroundStyle(Theme.text2)
                }
            }
        case .history: HistoryView(model: model, topInset: contentTop)
        case .recipes: RecipesView(model: model, topInset: contentTop)
        case .machine: MachineView(model: model, topInset: contentTop)
        case .hidden: HiddenView(model: model, topInset: contentTop)
        }
    }

    private var island: some View {
        let session: LiveSession? = if case .session(let id) = navigator.current { model.store.sessions[id] } else { nil }
        return Island(
            store: model.store,
            location: session?.name ?? navigator.current.title,
            context: session == nil ? nil : model.store.machine?.name,
            onBack: navigator.canGoBack ? { navigator.back() } : nil,
            open: { navigator.go(.session($0)) },
            places: { place in navigator.go(place) },
            hiddenCount: model.store.hidden.count
        ) {
            IslandButton { settings }
        }
    }
}

/// A page's frame: the ground, room for the island, a readable width.
struct PageFrame<Content: View>: View {
    var topInset: CGFloat = 76
    var maxWidth: CGFloat = 860
    @ViewBuilder var content: Content

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 26) { content }
                .padding(.horizontal, 32)
                .padding(.top, topInset)
                .padding(.bottom, 40)
                .frame(maxWidth: maxWidth, alignment: .leading)
                .frame(maxWidth: .infinity)
        }
        .sentinalGround()
    }
}

/// A page's title block: breadcrumb, title, an optional line under it.
struct PageTitle: View {
    let title: String
    var crumb: String?
    var line: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(["Sentinal", crumb].compactMap { $0 }.joined(separator: "  /  "))
                .font(Theme.ui(12.5)).foregroundStyle(Theme.text3)
            Text(title).font(Theme.ui(40)).tracking(-1.2).foregroundStyle(Theme.text1)
            if let line { Text(line).font(Theme.ui(14)).foregroundStyle(Theme.text2) }
        }
    }
}
