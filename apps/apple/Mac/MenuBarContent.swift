import AppKit
import SentinalKit
import SentinalUI
import SwiftUI

/// The menu bar panel: the summary as a small headline, compact run blocks,
/// what needs you, and a way into the main window.
struct MenuBarContent: View {
    let model: AppModel
    @Environment(\.openWindow) private var openWindow

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                SentinalLockup(size: 14)
                Spacer()
                Text(model.sourceText.uppercased()).font(Theme.mono(10)).foregroundStyle(Theme.text3)
            }
            if model.mode == .signedOut {
                Text("Not signed in.").font(Theme.ui(18, .heavy)).foregroundStyle(Theme.text1)
            } else {
                Headline(summary: model.store.summary, size: 22)
                ConnectionBanner(state: model.store.connection)
                ScrollView {
                    VStack(alignment: .leading, spacing: 18) {
                        ForEach(model.store.runs) { run in
                            RunCardView(run: run, compact: true) { _ in openMain() }
                        }
                        let waiting = model.store.needingOwner.filter { ($0.session.group ?? "").isEmpty }
                        if !waiting.isEmpty {
                            VStack(alignment: .leading, spacing: 0) {
                                Rectangle().fill(Theme.text1).frame(height: 2)
                                Text("NEEDS YOU").font(Theme.mono(10.5)).tracking(0.6).foregroundStyle(Theme.text1)
                                    .padding(.top, 6)
                                ForEach(waiting) { live in
                                    Button(action: openMain) { SessionRowView(live: live, compact: true) }
                                        .buttonStyle(.plain)
                                }
                            }
                        }
                    }
                }
                .frame(maxHeight: 440)
            }

            HStack {
                Button("Open Sentinal", action: openMain)
                Spacer()
                Button("Quit") { NSApplication.shared.terminate(nil) }
            }
            .buttonStyle(MenuButtonStyle())
        }
        .padding(16)
        .frame(width: 370)
        .sentinalGround()
    }

    private func openMain() {
        openWindow(id: "main")
        NSApplication.shared.activate()
    }
}

/// A quiet square button for the panel's footer.
private struct MenuButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(Theme.mono(12))
            .foregroundStyle(Theme.text1)
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(configuration.isPressed ? Theme.bg2 : Theme.bg1)
            .overlay(Rectangle().stroke(Theme.line, lineWidth: 1))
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
