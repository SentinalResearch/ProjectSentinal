import AppKit
import SentinalKit
import SentinalUI
import SwiftUI

/// The menu bar panel, in the Glass look: the count of what needs you, run
/// cards, the Sessions that need you, and a way into the main window.
struct MenuBarContent: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                SentinalLockup(size: 14)
                Spacer()
                Text(model.sourceText).font(Theme.mono(10.5)).foregroundStyle(Theme.text3)
            }
            if model.mode == .signedOut {
                Text("Not signed in.").font(Theme.ui(22)).foregroundStyle(Theme.text1)
            } else {
                header
                ConnectionBanner(state: model.store.connection)
                ScrollView {
                    VStack(alignment: .leading, spacing: 10) {
                        ForEach(model.store.runs) { run in
                            RunCardView(run: run, compact: true) { _ in openMain() }
                        }
                        let attention = model.store.attention.filter { ($0.session.group ?? "").isEmpty }
                        if !attention.isEmpty {
                            VStack(alignment: .leading, spacing: 0) {
                                ForEach(attention) { live in
                                    Button(action: openMain) { SessionRowView(live: live, compact: true) }
                                        .buttonStyle(.plain)
                                }
                            }
                            .padding(.horizontal, 4)
                        }
                    }
                }
                .frame(maxHeight: 440)
            }

            HStack {
                Button("Open Sentinal", action: openMain).buttonStyle(MenuPill(primary: true))
                Spacer()
                Button("Quit") { NSApplication.shared.terminate(nil) }.buttonStyle(MenuPill())
            }
        }
        .padding(16)
        .frame(width: 370)
        .sentinalGround()
    }

    /// "1 needs you." or "All quiet.", then the running summary.
    private var header: some View {
        let count = model.store.attention.count
        return VStack(alignment: .leading, spacing: 4) {
            if count > 0 {
                HStack(alignment: .lastTextBaseline, spacing: 8) {
                    Text("\(count)").font(Theme.ui(48)).tracking(-2).foregroundStyle(Theme.text1)
                    (Text(count == 1 ? "needs " : "need ") + Text("you.").foregroundStyle(Theme.accentText))
                        .font(Theme.ui(17)).foregroundStyle(Theme.text1)
                }
            } else {
                Text("All quiet.").font(Theme.ui(30)).tracking(-1).foregroundStyle(Theme.text1)
            }
            Text(compactUnits(model.store.summary.text)).font(Theme.mono(11.5)).foregroundStyle(Theme.text2)
        }
    }

    private func openMain() {
        openWindow(id: "main")
        NSApplication.shared.activate()
    }
}

/// The panel's pill buttons.
private struct MenuPill: ButtonStyle {
    var primary = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(Theme.ui(12.5, .bold))
            .foregroundStyle(primary ? Color.white : Theme.text1)
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
            .background(Capsule().fill(primary ? Theme.accent : Theme.chip))
            .opacity(configuration.isPressed ? 0.75 : 1)
    }
}

/// The product mark as a one-colour template image for the menu bar.
@MainActor
enum MenuBarMark {
    static let image: NSImage = {
        let renderer = ImageRenderer(content: SentinalMark(size: 16, monochrome: true))
        renderer.scale = 2
        let image = renderer.nsImage ?? NSImage(systemSymbolName: "circle.fill", accessibilityDescription: nil) ?? NSImage()
        image.size = NSSize(width: 16, height: 16)
        image.isTemplate = true
        return image
    }()
}
