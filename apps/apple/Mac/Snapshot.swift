import AppKit
import SentinalKit
import SentinalUI
import SwiftUI

/// `--snapshot <dir>`: render the main window, one Session and the menu bar
/// panel to PNGs in an off-screen window, then quit. It needs no Screen
/// Recording permission, so an agent can check the UI by looking at files.
/// Combine with `--mock` or `--daemon <url>`.
@MainActor
enum Snapshot {
    static func runIfAsked(model: AppModel) {
        let arguments = CommandLine.arguments
        guard let index = arguments.firstIndex(of: "--snapshot"), arguments.indices.contains(index + 1) else { return }
        let directory = URL(fileURLWithPath: arguments[index + 1], isDirectory: true)
        Task { @MainActor in
            try? FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
            // Give the feed time to deliver the Session list.
            try? await Task.sleep(for: .seconds(3))
            let shots: [(String, Place?)] = [
                ("mac-window", .overview), ("mac-session", detailSession(model).map { .session($0) }),
                ("mac-history", .history), ("mac-recipes", .recipes), ("mac-machine", .machine), ("mac-hidden", .hidden), ("mac-agent", .session(201)),
            ]
            for (suffix, appearance) in [("", NSAppearance.Name.aqua), ("-dark", .darkAqua)] {
                func file(_ name: String) -> URL { directory.appending(path: "\(name)\(suffix).png") }
                for (name, place) in shots {
                    guard let place else { continue }
                    model.navigator.go(place)
                    await render(MacMainView(model: model), size: CGSize(width: 1280, height: name == "mac-agent" || name == "mac-session" ? 1600 : 820),
                                 appearance: appearance, to: file(name))
                }
                model.navigator.reset()
                await render(MenuBarContent(model: model), size: CGSize(width: 370, height: 620), appearance: appearance, to: file("mac-menubar"))
                await render(SignInView(model: model), size: CGSize(width: 900, height: 760), appearance: appearance, to: file("mac-signin"))
            }
            print("Sentinal: snapshots written to \(directory.path)")
            NSApplication.shared.terminate(nil)
        }
    }

    /// The first live run part, else any Session.
    private static func detailSession(_ model: AppModel) -> SessionID? {
        model.store.runs.first?.live.first?.id ?? model.store.visible.first?.id
    }

    private static func render<V: View>(_ view: V, size: CGSize, appearance: NSAppearance.Name, to url: URL) async {
        // An off-screen window draws no background of its own, so give one.
        let host = NSHostingView(rootView: view
            .frame(width: size.width, height: size.height)
            .background(Theme.bgApp)
            .environment(\.colorScheme, appearance == .darkAqua ? .dark : .light))
        host.frame = CGRect(origin: .zero, size: size)
        let window = NSWindow(contentRect: host.frame, styleMask: [.borderless], backing: .buffered, defer: false)
        window.appearance = NSAppearance(named: appearance)
        window.contentView = host
        window.setFrameOrigin(NSPoint(x: -10_000, y: -10_000))
        window.orderBack(nil)
        // Let SwiftUI lay out and draw a few frames.
        try? await Task.sleep(for: .milliseconds(800))
        host.layoutSubtreeIfNeeded()
        guard let bitmap = host.bitmapImageRepForCachingDisplay(in: host.bounds) else { return }
        host.cacheDisplay(in: host.bounds, to: bitmap)
        try? bitmap.representation(using: .png, properties: [:])?.write(to: url)
        window.orderOut(nil)
    }
}
