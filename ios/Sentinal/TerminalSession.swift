// One attached terminal: the Session socket of the owning Machine, as the PWA
// does it (useRealTerminalSession.ts). ATTACH with history and this screen's box;
// the daemon answers SESSION_SIZE, then the scrollback and screen, then output.
// Typing makes this the active viewer, which sets the Session's size (T3).

import Foundation
import Observation
import UIKit
import SwiftTerm
import SentinalKit

@MainActor
@Observable
final class TerminalSession {
    enum Link: Equatable {
        case connecting
        case live
        case reconnecting(String)
        case unavailable(String)
        /// The terminal has ended: its saved output is shown, read only.
        case ended(String)
    }

    /// The Machine no longer has this Session (it ended, or the daemon restarted).
    private struct SessionEnded: Error {}

    /// Read only: the terminal has ended.
    var isEnded: Bool { if case .ended = link { true } else { false } }
    /// Open straight into the saved output: the list already says it ended.
    var preferSaved = false
    /// The most saved output replayed into the screen; older bytes are dropped.
    static let savedCap = 4 * 1024 * 1024

    enum InputMode: Equatable { case line, keys }

    let key: SessionKey
    private(set) var link: Link = .connecting
    /// The Session's size as the daemon set it, and whether this screen set it.
    private(set) var cols = 0
    private(set) var rows = 0
    private(set) var ownsSize = false
    /// A full-screen program (vim, htop, less) holds the screen.
    private(set) var fullScreen = false
    /// Keys (direct) by default; Line is the optional compose field.
    var mode: InputMode = .keys

    /// Where output goes; set by the view once it exists.
    var output: ((ArraySlice<UInt8>) -> Void)?
    /// Resizes the local screen to the Session's size.
    var resizeLocal: ((Int, Int) -> Void)?

    private let route: (client: ControlClient, token: String, control: String?)?
    private var socket: URLSessionWebSocketTask?
    private var task: Task<Void, Never>?
    private var hasStarted = false
    private var sized = false
    private var firstFrame = true
    private var tracker = AlternateScreenTracker()
    private var clearTracker = ScrollbackClearTracker()
    private var box = (cols: 80, rows: 24)
    private var active = false
    private var sizes = SizeReporter()
    private var settleTask: Task<Void, Never>?

    /// The screen, for find and scrolling.
    weak var screen: TerminalView?
    /// The owner scrolled up into the scrollback.
    private(set) var scrolledBack = false

    /// A live terminal on the owner's control, or a local demo when `route` is nil.
    init(key: SessionKey, route: (client: ControlClient, token: String, control: String?)?) {
        self.key = key
        self.route = route
    }

    /// Starts once the view knows its box in cells.
    func start(cols: Int, rows: Int) {
        box = (max(1, cols), max(1, rows))
        hasStarted = true
        guard task == nil else { return }
        if route == nil { runDemo(); return }
        if preferSaved {
            task = Task { [weak self] in await self?.loadSaved() }
            return
        }
        task = Task { [weak self] in await self?.run() }
    }

    /// Reconnects if the screen appeared again after `stop()` (e.g. a cancelled swipe-back).
    func resumeIfNeeded() {
        guard hasStarted, task == nil, !isEnded else { return }
        if route == nil {
            if link != .live { runDemo() }
            return
        }
        link = .connecting
        task = Task { [weak self] in await self?.run() }
    }

    func stop() {
        task?.cancel()
        task = nil
        settleTask?.cancel()
        settleTask = nil
        if let socket = self.socket {
            self.socket = nil
            if let text = try? ClientRequest.detach(sessionId: key.sessionId).envelope() {
                socket.send(.string(text)) { _ in
                    socket.cancel(with: .goingAway, reason: nil)
                }
                Task {
                    try? await Task.sleep(for: .milliseconds(250))
                    socket.cancel(with: .goingAway, reason: nil)
                }
            } else {
                socket.cancel(with: .goingAway, reason: nil)
            }
        }
    }

    /// The view measured a new box (rotation, keyboard, pinch). It is reported
    /// once it holds still, so the keyboard sliding away for a moment resizes nothing.
    func boxChanged(cols: Int, rows: Int) {
        box = (max(1, cols), max(1, rows))
        guard sizes.propose(TerminalBox(cols: box.cols, rows: box.rows)) else { return }
        settleTask?.cancel()
        settleTask = Task { [weak self] in
            try? await Task.sleep(for: SizeReporter.settle)
            guard !Task.isCancelled, let self, let settled = self.sizes.settled() else { return }
            self.report(settled)
        }
    }

    /// A sheet covers the keyboard: keep the Session's size until it closes.
    func holdSize() { sizes.hold() }

    func releaseSize() {
        if let box = sizes.release() { report(box) }
    }

    private func clamped(_ value: Int) -> UInt16 {
        UInt16(clamping: max(1, value))
    }

    private func report(_ box: TerminalBox) {
        guard let socket, !firstFrame else { return }
        if sized {
            send(.viewerState(sessionId: key.sessionId, cols: clamped(box.cols), rows: clamped(box.rows), active: active), on: socket)
        } else {
            send(.resize(sessionId: key.sessionId, cols: clamped(box.cols), rows: clamped(box.rows)), on: socket)
        }
    }

    // MARK: Find and scroll

    /// Finds `term` in the scrollback, forward or back; returns "3 of 41" style counts.
    func find(_ term: String, forward: Bool = true) -> (index: Int, total: Int) {
        guard let screen, !term.isEmpty else { screen?.clearSearch(); return (0, 0) }
        if forward { screen.findNext(term) } else { screen.findPrevious(term) }
        return screen.searchMatchSummary(term)
    }

    func endFind() { screen?.clearSearch() }

    func scrolled(to position: Double) {
        let back = position < 0.999
        if back != scrolledBack { scrolledBack = back }
    }

    func backToLive() {
        syncScrollToBottom()
    }

    /// Re-syncs SwiftTerm's scroll geometry (`contentSize` and `contentOffset`)
    /// to the live bottom, clearing stale scrollback space left after `ESC[3J`.
    private func syncScrollToBottom() {
        if let screen {
            screen.scrollTo(row: Int.max, notifyAccessibility: false)
        }
        scrolledBack = false
    }

    /// Typing or tapping makes this the screen in use: it takes the Session's size.
    func becameActive() {
        guard !active else { return }
        active = true
        if let socket, sized {
            send(.viewerState(sessionId: key.sessionId, cols: clamped(box.cols), rows: clamped(box.rows), active: true), on: socket)
            sizes.didReport(TerminalBox(cols: box.cols, rows: box.rows))
        }
    }

    /// Bytes to the PTY. The daemon audit-logs them before the program sees them.
    func send(bytes: [UInt8]) {
        guard !bytes.isEmpty else { return }
        becameActive()
        if route == nil { demoEcho(bytes); return }
        guard let socket else { return }
        let frame = TerminalFrame.encode(sessionId: key.sessionId, bytes: bytes)
        socket.send(.data(frame)) { [weak self] error in
            guard error != nil else { return }
            Task { @MainActor [weak self] in
                self?.handleSendFailure(on: socket)
            }
        }
    }

    func send(text: String) { send(bytes: Array(text.utf8)) }

    // MARK: Live

    private func run() async {
        guard let route else { return }
        var backoff: Double = 1
        while !Task.isCancelled {
            let socket = route.client.sessionSocket(machineId: key.machineId, controlMachineId: route.control, token: route.token)
            self.socket = socket
            sized = false
            firstFrame = true
            tracker = AlternateScreenTracker()
            clearTracker = ScrollbackClearTracker()
            fullScreen = false
            socket.resume()
            defer {
                socket.cancel(with: .goingAway, reason: nil)
                if self.socket === socket { self.socket = nil }
            }
            send(.attach(sessionId: key.sessionId, history: true, cols: clamped(box.cols), rows: clamped(box.rows), mode: .interactive), on: socket)
            sizes.didReport(TerminalBox(cols: box.cols, rows: box.rows))
            do {
                while !Task.isCancelled {
                    switch try await socket.receive() {
                    case let .string(text): try handle(text)
                    case let .data(data): handle(data)
                    @unknown default: break
                    }
                }
            } catch is SessionEnded {
                await loadSaved()
                return
            } catch let error as SentinalError {
                link = .unavailable(error.errorDescription ?? "The Session refused the attach.")
                return
            } catch {
                if Task.isCancelled { return }
                if socket.closeCode.rawValue == 4001 { link = .unavailable("Your sign-in ended."); return }
                if !firstFrame { backoff = 1 }
                link = .reconnecting("Connection lost")
                try? await Task.sleep(for: .seconds(backoff))
                backoff = min(backoff * 2, 15)
            }
        }
    }

    private func handle(_ text: String) throws {
        switch try DaemonMessage.decode(text) {
        case let .sessionSize(sessionId, cols, rows, owner) where sessionId == key.sessionId:
            sized = true
            ownsSize = owner
            self.cols = Int(cols); self.rows = Int(rows)
            resizeLocal?(Int(cols), Int(rows))
        case let .error(message, _):
            let safe = TerminalText.sanitize(message)
            // "unknown session N": the Machine no longer has it. Show what it printed instead.
            if firstFrame && safe.lowercased().contains("unknown session") { throw SessionEnded() }
            output?(ArraySlice(Array("\r\n\u{1b}[38;2;255;59;47m[error] \(safe)\u{1b}[0m\r\n".utf8)))
            // The Machine answered, so the network is fine: say what it refused.
            if firstFrame { throw SentinalError.refused(safe) }
        default:
            break
        }
    }

    private func handle(_ data: Data) {
        guard let frame = TerminalFrame.decode(data), frame.sessionId == key.sessionId else { return }
        if firstFrame {
            // The first frame redraws the whole screen: start from a clean one.
            firstFrame = false
            link = .live
            output?(ArraySlice([0x1b, 0x63]))
            if let socket {
                if sized {
                    send(.viewerState(sessionId: key.sessionId, cols: clamped(box.cols), rows: clamped(box.rows), active: active), on: socket)
                } else {
                    send(.resize(sessionId: key.sessionId, cols: clamped(box.cols), rows: clamped(box.rows)), on: socket)
                }
                sizes.didReport(TerminalBox(cols: box.cols, rows: box.rows))
            }
        }
        if tracker.feed(frame.bytes) {
            fullScreen = tracker.active
            if tracker.active { mode = .keys }
        }
        let clearedScrollback = clearTracker.feed(frame.bytes)
        output?(frame.bytes)
        if clearedScrollback {
            syncScrollToBottom()
        }
    }

    private func send(_ request: ClientRequest, on socket: URLSessionWebSocketTask) {
        guard let text = try? request.envelope() else { return }
        socket.send(.string(text)) { [weak self] error in
            guard error != nil else { return }
            Task { @MainActor [weak self] in
                self?.handleSendFailure(on: socket)
            }
        }
    }

    private func handleSendFailure(on failed: URLSessionWebSocketTask) {
        guard self.socket === failed else { return }
        failed.cancel(with: .abnormalClosure, reason: nil)
    }

    // MARK: Ended

    /// Replays the Session's saved output (the same log the PWA's history reads)
    /// into the screen, read only. Bytes are terminal output and only ever drawn.
    private func loadSaved() async {
        guard let route else { return }
        link = .ended("Ended · loading what it printed…")
        var saved = Data()
        var sizes: [OutputSize] = []
        var offset: UInt64 = 0
        var end: UInt64 = 0
        do {
            for _ in 0..<64 {
                let page = try await route.client.output(machineId: key.machineId, controlMachineId: route.control,
                                                         sessionId: key.sessionId, offset: offset, token: route.token)
                saved.append(page.bytes)
                sizes += page.sizes
                end = offset + UInt64(page.bytes.count)
                if saved.count > Self.savedCap { saved = Data(saved.suffix(Self.savedCap)) }
                if page.complete || page.next <= offset { break }
                offset = page.next
            }
        } catch {
            if Task.isCancelled { return }
            link = .ended("Ended. What it printed could not be loaded: \((error as? SentinalError)?.errorDescription ?? error.localizedDescription)")
            return
        }
        output?(ArraySlice([0x1b, 0x63]))
        guard !saved.isEmpty else {
            link = .ended("Ended. Nothing it printed was saved.")
            return
        }
        // Draw each piece at the width the program drew it at, then wrap it to this screen.
        let phone = box
        let start = end - UInt64(saved.count)
        for segment in SavedReplay.segments(Array(saved), start: start, sizes: sizes) {
            if let size = segment.size { resizeLocal?(size.cols, size.rows) }
            output?(ArraySlice(segment.bytes))
        }
        if !sizes.isEmpty { resizeLocal?(phone.cols, phone.rows) }
        output?(ArraySlice(Array("\r\n\u{1b}[0m\u{1b}[90m── ended ──\u{1b}[0m\r\n".utf8)))
        link = .ended("Ended · read only")
        backToLive()
    }

    // MARK: Demo

    private var demoLine: [UInt8] = []

    private func runDemo() {
        link = .live
        cols = box.cols; rows = box.rows; ownsSize = true
        let screen = "\u{1b}[90m~/web ❯\u{1b}[0m npm install\r\nadded 412 packages, audited 413 in 9s\r\n\r\n2 moderate severity vulnerabilities\r\n\r\n\u{1b}[33mContinue? [y/N]\u{1b}[0m "
        output?(ArraySlice(Array(screen.utf8)))
    }

    private func demoEcho(_ bytes: [UInt8]) {
        for byte in bytes {
            switch byte {
            case 0x0d:
                let line = String(decoding: demoLine, as: UTF8.self)
                demoLine = []
                output?(ArraySlice(Array("\r\n(demo) nothing is sent: \(line)\r\n\u{1b}[90m~/web ❯\u{1b}[0m ".utf8)))
            case 0x7f:
                if !demoLine.isEmpty { demoLine.removeLast(); output?(ArraySlice([0x08, 0x20, 0x08])) }
            case 0x03:
                demoLine = []
                output?(ArraySlice(Array("^C\r\n\u{1b}[90m~/web ❯\u{1b}[0m ".utf8)))
            case 0x20...0x7e:
                demoLine.append(byte)
                output?(ArraySlice([byte]))
            default:
                break
            }
        }
    }
}
