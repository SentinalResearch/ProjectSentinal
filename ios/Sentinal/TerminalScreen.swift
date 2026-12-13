// The phone terminal (docs/NATIVE_APP_DESIGN.md §5.1): the Session's screen on
// solid black, and under it everything a phone keyboard lacks.
//
// Typing goes straight to the terminal, as on a desktop: the keyboard belongs to
// the Session's screen. Compose (the pencil) opens a local field for a long or
// pasted command, written in peace and sent once; it keeps the keyboard up
// between sends. A full-screen program (vim, htop, less) always gets direct
// keys. The keyboard button closes and opens the keyboard to see the whole
// screen; a tap on the terminal opens it too. The key row (esc, ctrl, tab, an
// arrow stick you drag, | ~ / -) works in both. A waiting [y/N] gets an answer bar.

import SwiftUI
import UIKit
import SwiftTerm
import SentinalKit

struct TerminalScreen: View {
    @Environment(AppStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @Environment(\.verticalSizeClass) private var verticalSizeClass
    /// Fewer keys: one slim row instead of chips plus keys. Kept between terminals.
    @AppStorage("terminal.fewerKeys") private var fewerKeys = false
    @State private var newTerminal: TerminalRoute?
    @State private var starting = false
    let key: SessionKey
    @State private var session: TerminalSession?

    init(key: SessionKey, session: TerminalSession? = nil) {
        self.key = key
        _session = State(initialValue: session)
    }
    @State private var line = ""
    @State private var fontSize: CGFloat = 12
    @State private var showingCtrl = false
    @State private var showingCommands = false
    @State private var lineFocus = 0
    @State private var keysFocus = 0
    @State private var keyboardUp = false
    @State private var finding = false
    @State private var query = ""
    @State private var matches = (index: 0, total: 0)
    @State private var pendingLink: URL?
    @State private var pendingPaste: String?
    @State private var suggestions: [Completion] = []
    @State private var completionCache = CompletionCache()
    @AppStorage("settings.autocomplete") private var autocomplete = true
    @AppStorage("settings.completeFailed") private var completeFailed = false
    @FocusState private var findFocused: Bool

    var body: some View {
        let row = store.row(key)
        VStack(spacing: 0) {
            if let session {
                TerminalCanvas(session: session, fontSize: fontSize, keysFocus: keysFocus) { url in
                    pendingLink = url
                }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(Theme.terminal)
                    .overlay(alignment: .bottom) {
                        if session.scrolledBack && !finding {
                            Button { session.backToLive() } label: {
                                Label("Back to live", systemImage: "arrow.down").font(.subheadline.weight(.semibold))
                                    .padding(.horizontal, 16).frame(height: 40)
                                    .foregroundStyle(Theme.inverse).background(Theme.text1, in: Capsule())
                            }
                            .padding(.bottom, 10)
                            .transition(.move(edge: .bottom).combined(with: .opacity))
                        }
                    }
                    .animation(.default, value: session.scrolledBack)
                    .simultaneousGesture(MagnifyGesture().onEnded { value in
                        fontSize = min(20, max(8, (fontSize * value.magnification).rounded()))
                    })
                    .accessibilityLabel("Terminal for \(row?.name ?? "Session")")
                if case let .reconnecting(reason) = session.link { notice(reason, state: .stalled) }
                if case let .unavailable(reason) = session.link { notice(reason, state: .failed) }
                if finding {
                    findBar(session)
                } else if case let .ended(text) = session.link {
                    endedBar(text, row: row)
                } else {
                    controls(session: session, row: row)
                }
            }
        }
        .background(Theme.terminal)
        // The terminal is dark in both appearances, and so is everything around it.
        .environment(\.colorScheme, .dark)
        .toolbarColorScheme(.dark, for: .navigationBar)
        .navigationTitle(row?.name ?? "Terminal")
        .toolbarTitleDisplayMode(.inline)
        .toolbar(.hidden, for: .tabBar)
        // Landscape: every row counts. The bar goes; back and find move into the key row.
        .toolbar(landscape ? .hidden : .visible, for: .navigationBar)
        .statusBarHidden(landscape)
        .navigationDestination(item: $newTerminal) { route in TerminalDestination(key: route.key) }
        .onChange(of: session?.isEnded) { _, ended in
            if ended == true { _ = session?.screen?.resignFirstResponder() }
        }
        .toolbar {
            ToolbarItem(placement: .principal) { title(row) }
            ToolbarItem(placement: .topBarTrailing) {
                Button { startFind() } label: { Image(systemName: "magnifyingglass") }
                    .accessibilityLabel("Find in the scrollback")
            }
        }
        .onChange(of: showingCtrl) { _, open in if open { session?.holdSize() } }
        .onChange(of: showingCommands) { _, open in if open { session?.holdSize() } }
        .sheet(isPresented: $showingCommands, onDismiss: afterSheet) {
            CommandBlocksSheet(key: key) { command in
                line = command
                session?.mode = .line
                showingCommands = false
            } find: { text in
                query = text
                showingCommands = false
                Task { try? await Task.sleep(for: .milliseconds(450)); startFind() }
            }
            .presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
        }
        .sheet(isPresented: $showingCtrl, onDismiss: afterSheet) {
            CtrlGrid(longRunning: (row.map { Date().timeIntervalSince1970 * 1000 - Double($0.startedAt) } ?? 0) >= 30_000) { bytes in
                session?.send(bytes: bytes)
                showingCtrl = false
            }
            .presentationDetents([.height(330)])
            .presentationDragIndicator(.visible)
        }
        .alert("Open link?", isPresented: Binding(
            get: { pendingLink != nil },
            set: { if !$0 { pendingLink = nil } }
        ), presenting: pendingLink) { url in
            Button("Open") {
                UIApplication.shared.open(url)
                pendingLink = nil
            }
            Button("Cancel", role: .cancel) { pendingLink = nil }
        } message: { url in
            Text(url.absoluteString)
        }
        .alert("Paste multiple lines?", isPresented: Binding(
            get: { pendingPaste != nil },
            set: { if !$0 { pendingPaste = nil } }
        ), presenting: pendingPaste) { text in
            Button("Paste") {
                if let session { performPaste(text, into: session) }
                pendingPaste = nil
            }
            Button("Cancel", role: .cancel) { pendingPaste = nil }
        } message: { text in
            let lines = text.components(separatedBy: .newlines).count
            let preview = String(text.prefix(160))
            Text("\(lines) lines will be sent to the terminal:\n\n\(preview)\(text.count > 160 ? "…" : "")")
        }
        .onAppear {
            if session == nil {
                session = store.terminalSession(for: key)
            } else {
                session?.resumeIfNeeded()
            }
            focusInput()
        }
        .task {
            // A focus asked for during the push can be dropped: ask again once on screen.
            try? await Task.sleep(for: .milliseconds(350))
            if !keyboardUp && !finding { focusInput() }
        }
        .task {
            for await _ in NotificationCenter.default.notifications(named: UIResponder.keyboardWillShowNotification) {
                keyboardUp = true
            }
        }
        .task {
            for await _ in NotificationCenter.default.notifications(named: UIResponder.keyboardWillHideNotification) {
                keyboardUp = false
            }
        }
        .onDisappear { session?.stop() }
        .onChange(of: session?.mode) { _, mode in
            if mode == .keys { keysFocus += 1 } else { lineFocus += 1 }
        }
    }

    // MARK: Pieces

    private func title(_ row: SessionRow?) -> some View {
        VStack(spacing: 1) {
            HStack(spacing: 6) {
                if let row { StateGlyph(state: row.state, size: 13) }
                Text(row?.name ?? "Terminal").font(.subheadline.weight(.semibold)).lineLimit(1)
            }
            if let session {
                Text(subtitle(session, row)).font(.mono(10)).foregroundStyle(Theme.text3).lineLimit(1)
            }
        }
        .accessibilityElement(children: .combine)
    }

    private func subtitle(_ session: TerminalSession, _ row: SessionRow?) -> String {
        var parts = [row?.machineName ?? ""]
        if session.cols > 0 && !session.isEnded { parts.append("\(session.cols)×\(session.rows)\(session.ownsSize ? "" : " · another screen sets the size")") }
        switch session.link {
        case .connecting: parts.append("connecting")
        case .live: break
        case .reconnecting: parts.append("reconnecting")
        case .unavailable: parts.append("closed")
        case .ended: parts.append("ended · read only")
        }
        return parts.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private func notice(_ text: String, state: SessionState) -> some View {
        HStack(spacing: 8) {
            StateGlyph(state: state, size: 14)
            Text(text).font(.footnote).foregroundStyle(Theme.text2)
            Spacer()
        }
        .padding(.horizontal, 16).padding(.vertical, 8)
        .background(Theme.ground)
    }

    @ViewBuilder
    private func controls(session: TerminalSession, row: SessionRow?) -> some View {
        VStack(spacing: 8) {
            if let row, row.canAnswerYesNo, let prompt = row.prompt {
                AnswerBar(prompt: prompt) { answer in
                    if store.mode == .demo {
                        store.answer(row.key, with: answer)
                    } else {
                        session.send(bytes: Array(Answers.bytes(for: answer).utf8))
                    }
                }
            }
            KeyRow(
                send: { session.send(bytes: $0) },
                ctrl: { showingCtrl = true },
                commands: { showingCommands = true },
                paste: {
                    guard let text = UIPasteboard.general.string, !text.isEmpty else { return }
                    if session.mode == .line {
                        line += text
                    } else if text.contains("\n") || text.contains("\r") {
                        pendingPaste = text
                    } else {
                        performPaste(text, into: session)
                    }
                },
                keyboardUp: keyboardUp,
                toggleKeyboard: toggleKeyboard,
                composing: session.mode == .line,
                toggleCompose: { session.mode = session.mode == .line ? .keys : .line },
                slim: fewerKeys || landscape,
                landscape: landscape,
                toggleSlim: landscape ? nil : { withAnimation(.snappy) { fewerKeys.toggle() } },
                back: landscape ? { dismiss() } : nil,
                find: landscape ? { startFind() } : nil
            )
            if session.mode == .line {
                HStack(spacing: 10) {
                    Text("❯").font(.mono(15, weight: .bold)).foregroundStyle(Theme.accentText)
                    CommandField(text: $line, focusTick: lineFocus, placeholder: "Compose a command", send: sendLine)
                        .frame(height: 36)
                        .accessibilityLabel("Command")
                    Button(action: sendLine) {
                        Image(systemName: "arrow.up").font(.body.weight(.bold)).foregroundStyle(Theme.inverse)
                            .frame(width: 36, height: 36).background(Theme.text1, in: Circle())
                    }
                    .accessibilityLabel("Send the line and Enter")
                }
                .padding(.leading, 18).padding(.trailing, 8)
                .frame(height: 52)
                .glassEffect(.regular, in: .capsule)
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .task(id: line) { await suggest(line) }
            }
        }
        .animation(.snappy, value: session.mode)
        // Over the terminal's last row, not above the controls: showing it must not resize the Session.
        .overlay(alignment: .top) {
            if session.mode == .line && !suggestions.isEmpty {
                SuggestionStrip(suggestions: suggestions, typed: line) { text in
                    line = text
                    lineFocus += 1
                }
                .frame(height: 32)
                .offset(y: -(32 + (landscape ? 8 : 12)))
                .transition(.opacity)
            }
        }
        .animation(.snappy, value: suggestions)
        .padding(.horizontal, landscape ? 6 : 10)
        .padding(.top, landscape ? 4 : 8)
        .padding(.bottom, landscape ? 4 : 6)
        .fixedSize(horizontal: false, vertical: true)
        .background(Theme.terminal)
    }

    /// The keyboard comes back first; only then is the size released, so closing
    /// a sheet does not resize the Session to the keyboard-less box for a moment.
    private func afterSheet() {
        focusInput()
        Task {
            try? await Task.sleep(for: SizeReporter.settle + .milliseconds(200))
            session?.releaseSize()
        }
    }

    // MARK: Find

    private func startFind() {
        finding = true
        findFocused = true
        if !query.isEmpty { matches = session?.find(query) ?? (0, 0) }
    }

    private func endFind() {
        finding = false
        session?.endFind()
        focusInput()
    }

    private func findBar(_ session: TerminalSession) -> some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(Theme.text3)
            TextField("", text: $query, prompt: Text("Find in the scrollback").foregroundStyle(Theme.text3))
                .font(.mono(15))
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .focused($findFocused)
                .onSubmit { matches = session.find(query) }
                .onChange(of: query) { _, text in matches = session.find(text) }
                .accessibilityLabel("Find")
            Text(query.isEmpty ? "" : matches.total == 0 ? "none" : "\(matches.index) of \(matches.total)")
                .font(.footnote.monospacedDigit()).foregroundStyle(Theme.text3)
                .accessibilityLabel(matches.total == 0 ? "No matches" : "Match \(matches.index) of \(matches.total)")
            Button { matches = session.find(query, forward: false) } label: { Image(systemName: "chevron.up") }
                .frame(width: 36, height: 36).accessibilityLabel("Previous match")
            Button { matches = session.find(query) } label: { Image(systemName: "chevron.down") }
                .frame(width: 36, height: 36).accessibilityLabel("Next match")
            Button("Done", action: endFind).font(.subheadline.weight(.semibold))
        }
        .foregroundStyle(Theme.text1)
        .padding(.leading, 16).padding(.trailing, 12)
        .frame(height: 52)
        .glassEffect(.regular, in: .capsule)
        .padding(.horizontal, 10).padding(.vertical, 8)
        .background(Theme.terminal)
    }

    /// The field keeps the keyboard: Return sends, the field stays focused.
    private func sendLine() {
        session?.send(text: line + "\r")
        line = ""
        suggestions = []
        completionCache = CompletionCache()             // what was just run counts from now on
    }

    /// Asks the Machine for lines that start with what is typed; a longer prefix of the last answer is filtered here.
    private func suggest(_ typed: String) async {
        guard autocomplete, store.mode == .live, !typed.trimmingCharacters(in: .whitespaces).isEmpty else {
            suggestions = []
            return
        }
        if let cached = completionCache.answer(for: typed) {
            suggestions = CompletionCache.suggestions(cached, typed: typed)
            return
        }
        try? await Task.sleep(for: .milliseconds(150))
        guard !Task.isCancelled else { return }
        guard let list = await store.completions(for: key, prefix: typed, includeFailed: completeFailed) else {
            suggestions = []
            return
        }
        guard !Task.isCancelled else { return }
        completionCache.store(list, for: typed)
        suggestions = CompletionCache.suggestions(list, typed: typed)
    }

    private var landscape: Bool { verticalSizeClass == .compact }

    /// An ended terminal: what it printed, read only, and a way to start a new one there.
    private func endedBar(_ text: String, row: SessionRow?) -> some View {
        HStack(spacing: 10) {
            StateGlyph(state: row?.state ?? .completed, size: 16)
            Text(text).font(.footnote).foregroundStyle(Theme.text2).lineLimit(2)
            Spacer(minLength: 8)
            if landscape {
                Button { dismiss() } label: { Image(systemName: "chevron.left") }
                    .accessibilityLabel("Back")
            }
            Button {
                starting = true
                Task {
                    defer { starting = false }
                    if let made = try? await store.createTerminal(on: key.machineId, cwd: nil, title: nil) {
                        newTerminal = TerminalRoute(key: made)
                    }
                }
            } label: {
                Label(starting ? "Starting…" : "New terminal", systemImage: "plus")
                    .font(.subheadline.weight(.semibold))
                    .padding(.horizontal, 14).frame(height: 36)
                    .foregroundStyle(Theme.inverse).background(Theme.text1, in: Capsule())
            }
            .disabled(starting)
            .accessibilityHint("Starts a new terminal on \(row?.machineName ?? "this Machine")")
        }
        .padding(.leading, 16).padding(.trailing, 10).padding(.vertical, 8)
        .glassEffect(.regular, in: .capsule)
        .padding(.horizontal, 10).padding(.vertical, 8)
        .background(Theme.terminal)
    }

    private func focusInput() {
        guard session?.isEnded != true else { return }
        if session?.mode == .line { lineFocus += 1 } else { keysFocus += 1 }
    }

    /// Uses bracketed paste when the terminal has requested it.
    private func performPaste(_ text: String, into session: TerminalSession) {
        if let screen = session.screen {
            screen.pasteText(text)
        } else {
            session.send(text: text)
        }
    }

    /// Close the keyboard to see the whole screen; open it again into the same place.
    private func toggleKeyboard() {
        if keyboardUp {
            _ = session?.screen?.resignFirstResponder()
            session?.screen?.window?.endEditing(true)
        } else {
            focusInput()
        }
    }
}

/// Up to three lines the Machine suggests, above the compose line. A tap fills the field; it never sends.
struct SuggestionStrip: View {
    let suggestions: [Completion]
    let typed: String
    let pick: (String) -> Void

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(suggestions) { item in
                    Button { pick(item.text) } label: {
                        HStack(spacing: 0) {
                            Text(typed).foregroundStyle(Theme.text3)
                            Text(String(item.text.dropFirst(typed.count))).foregroundStyle(item.failedLast ? Theme.color(.failed) : Theme.text1)
                        }
                        .font(.mono(13))
                        .lineLimit(1)
                        .padding(.horizontal, 12).frame(height: 32)
                        .background(Theme.wash(0.14), in: Capsule())
                        .background(Theme.terminal, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Use \(item.text)")
                    .accessibilityHint(item.failedLast ? "It failed the last time it ran" : "Puts it in the command field")
                }
            }
        }
        .scrollClipDisabled()
    }
}

// MARK: - SwiftTerm

/// SwiftTerm's view, fed by the Session socket. Its own accessory bar is
/// replaced by ours, which SwiftUI keeps above the keyboard.
struct TerminalCanvas: UIViewRepresentable {
    let session: TerminalSession
    let fontSize: CGFloat
    /// Bumped to give the terminal the keyboard (Keys mode).
    let keysFocus: Int
    let onOpenLink: (URL) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(session: session, onOpenLink: onOpenLink) }

    func makeUIView(context: Context) -> TerminalView {
        let view = TerminalView(frame: .zero, font: UIFont.monospacedSystemFont(ofSize: fontSize, weight: .regular))
        view.terminalDelegate = context.coordinator
        view.inputAccessoryView = nil
        view.nativeBackgroundColor = UIColor(red: 0.047, green: 0.047, blue: 0.047, alpha: 1)
        view.nativeForegroundColor = UIColor(red: 0.831, green: 0.831, blue: 0.816, alpha: 1)
        view.caretColor = UIColor(red: 0.549, green: 0.620, blue: 1, alpha: 1)
        view.keyboardAppearance = .dark
        view.optionAsMetaKey = true
        view.searchMatchBackgroundColor = UIColor(red: 1, green: 0.816, blue: 0, alpha: 0.45)
        view.searchMatchForegroundColor = nil
        context.coordinator.view = view
        context.coordinator.watchScrolling(view)
        session.screen = view
        session.output = { [weak view] bytes in view?.feed(byteArray: bytes) }
        session.resizeLocal = { [weak view] cols, rows in view?.resize(cols: cols, rows: rows) }
        return view
    }

    func updateUIView(_ view: TerminalView, context: Context) {
        context.coordinator.onOpenLink = onOpenLink
        if view.font.pointSize != fontSize {
            view.font = UIFont.monospacedSystemFont(ofSize: fontSize, weight: .regular)
        }
        if context.coordinator.focusTick != keysFocus {
            context.coordinator.focusTick = keysFocus
            // The line field gives the keyboard up first; take it on the next turn.
            DispatchQueue.main.async { [weak view] in _ = view?.becomeFirstResponder() }
        } else if session.mode == .line, view.isFirstResponder {
            _ = view.resignFirstResponder()
        }
    }

    static func dismantleUIView(_ uiView: TerminalView, coordinator: Coordinator) {
        coordinator.stopWatching()
        if coordinator.session.screen === uiView {
            coordinator.session.screen = nil
            coordinator.session.output = nil
            coordinator.session.resizeLocal = nil
        }
    }

    @MainActor
    final class Coordinator: NSObject, TerminalViewDelegate {
        let session: TerminalSession
        var onOpenLink: (URL) -> Void
        weak var view: TerminalView?
        var focusTick = 0
        private var started = false
        private var offsetWatch: NSKeyValueObservation?

        /// Touch scrolling moves the scroll view, not the terminal's own position: watch the offset.
        func watchScrolling(_ view: TerminalView) {
            offsetWatch = view.observe(\.contentOffset, options: [.new]) { [weak self] _, _ in
                // UIKit reports scrolling on the main thread.
                MainActor.assumeIsolated {
                    guard let self, let scroll = self.view else { return }
                    let bottom = max(0, scroll.contentSize.height - scroll.bounds.height + scroll.adjustedContentInset.bottom)
                    // Geometry only: SwiftTerm moves the offset while holding its terminal lock,
                    // and `canScroll` takes that lock again (a non-recursive lock: a crash).
                    let scrollable = scroll.contentSize.height > scroll.bounds.height + 1
                    let back = scrollable && bottom > 1 && scroll.contentOffset.y < bottom - 4
                    self.session.scrolled(to: back ? 0 : 1)
                }
            }
        }

        func stopWatching() {
            offsetWatch?.invalidate()
            offsetWatch = nil
        }

        init(session: TerminalSession, onOpenLink: @escaping (URL) -> Void) {
            self.session = session
            self.onOpenLink = onOpenLink
        }

        func sizeChanged(source: TerminalView, newCols: Int, newRows: Int) {
            guard newCols > 1, newRows > 1 else { return }
            if !started {
                started = true
                session.start(cols: newCols, rows: newRows)
            } else {
                session.boxChanged(cols: newCols, rows: newRows)
            }
        }

        func send(source: TerminalView, data: ArraySlice<UInt8>) {
            session.send(bytes: Array(data))
        }

        func setTerminalTitle(source: TerminalView, title: String) {}
        func hostCurrentDirectoryUpdate(source: TerminalView, directory: String?) {}
        func scrolled(source: TerminalView, position: Double) {
            // Called under SwiftTerm's terminal lock: read nothing from the terminal here.
            session.scrolled(to: position)
        }
        func requestOpenLink(source: TerminalView, request: TerminalLinkRequest) {
            guard let url = URL(string: request.link),
                  url.scheme?.lowercased() == "https",
                  let host = url.host, !host.isEmpty else { return }
            onOpenLink(url)
        }
        func bell(source: TerminalView) { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
        func clipboardCopy(source: TerminalView, content: Data) {
            // Untrusted terminal output (OSC 52) must not silently overwrite the clipboard.
        }
        func clipboardRead(source: TerminalView) -> Data? { nil }
        func iTermContent(source: TerminalView, content: ArraySlice<UInt8>) {}
        func rangeChanged(source: TerminalView, startY: Int, endY: Int) {}
    }
}

// MARK: - Controls

/// The program asks; answer without typing.
struct AnswerBar: View {
    let prompt: String
    let answer: (Character) -> Void

    var body: some View {
        HStack(spacing: 10) {
            StateGlyph(state: .waiting, size: 18)
            Text(prompt).font(.mono(14)).foregroundStyle(Theme.text1).lineLimit(2).frame(maxWidth: .infinity, alignment: .leading)
            Button("y") { answer("y") }.buttonStyle(KeyPill(filled: true)).accessibilityLabel("Answer y")
            Button("n") { answer("n") }.buttonStyle(KeyPill(filled: false)).accessibilityLabel("Answer n")
        }
        .padding(.leading, 14).padding(.trailing, 8).padding(.vertical, 8)
        .glassEffect(.regular, in: .rect(cornerRadius: 22))
    }
}

/// esc, ctrl, tab, the arrow stick, then the symbols a shell needs most, under
/// a row of chips (keyboard, compose, fewer keys, Commands, Paste, snippets).
/// Slim: one row with only what a shell needs most; landscape is always slim and
/// carries back and find, since the bar above is hidden there.
struct KeyRow: View {
    let send: ([UInt8]) -> Void
    let ctrl: () -> Void
    let commands: () -> Void
    let paste: () -> Void
    let keyboardUp: Bool
    let toggleKeyboard: () -> Void
    let composing: Bool
    let toggleCompose: () -> Void
    var slim = false
    var landscape = false
    var toggleSlim: (() -> Void)?
    var back: (() -> Void)?
    var find: (() -> Void)?

    var body: some View {
        if slim {
            HStack(spacing: 6) {
                if let back { icon("chevron.left", on: false, label: "Back", height: 36, action: back) }
                icon(keyboardUp ? "keyboard.chevron.compact.down" : "keyboard", on: false,
                     label: keyboardUp ? "Hide the keyboard" : "Show the keyboard", height: 36, action: toggleKeyboard)
                icon("square.and.pencil", on: composing,
                     label: composing ? "Type directly" : "Compose a command", height: 36, action: toggleCompose)
                key("esc", height: 36) { send(TerminalKey.escape.bytes) }
                key("ctrl", height: 36, action: ctrl)
                key("tab", height: 36) { send(TerminalKey.tab.bytes) }
                ArrowStick(send: send).frame(width: 64, height: 36)
                if landscape {
                    ForEach(["|", "~", "/", "-"], id: \.self) { symbol in
                        key(symbol, height: 36) { send(Array(symbol.utf8)) }
                    }
                    icon("doc.on.clipboard", on: false, label: "Paste", height: 36, action: paste)
                    icon("list.bullet.rectangle", on: false, label: "Commands", height: 36, action: commands)
                }
                if let find { icon("magnifyingglass", on: false, label: "Find in the scrollback", height: 36, action: find) }
                if let toggleSlim { icon("chevron.up", on: false, label: "More keys", height: 36, action: toggleSlim) }
            }
            .transition(.opacity)
        } else {
            VStack(spacing: 6) {
                ScrollView(.horizontal) {
                    HStack(spacing: 6) {
                        icon(keyboardUp ? "keyboard.chevron.compact.down" : "keyboard", on: false,
                             label: keyboardUp ? "Hide the keyboard" : "Show the keyboard", action: toggleKeyboard)
                        icon("square.and.pencil", on: composing,
                             label: composing ? "Type directly" : "Compose a command", action: toggleCompose)
                        if let toggleSlim { icon("chevron.down", on: false, label: "Fewer keys", action: toggleSlim) }
                        chip("Commands", systemImage: "list.bullet.rectangle", action: commands)
                        chip("Paste", systemImage: "doc.on.clipboard", action: paste)
                        ForEach(["&&", "| grep ", "2>&1", "~/", "../", "$("], id: \.self) { snippet in
                            chip(snippet.trimmingCharacters(in: .whitespaces)) { send(Array(snippet.utf8)) }
                        }
                    }
                }
                .scrollIndicators(.hidden)
                HStack(spacing: 6) {
                    key("esc") { send(TerminalKey.escape.bytes) }
                    key("ctrl", action: ctrl)
                    key("tab") { send(TerminalKey.tab.bytes) }
                    ArrowStick(send: send).frame(width: 74, height: 42)
                    key("|") { send(Array("|".utf8)) }
                    key("~") { send(Array("~".utf8)) }
                    key("/") { send(Array("/".utf8)) }
                    key("-") { send(Array("-".utf8)) }
                }
            }
            .transition(.opacity)
        }
    }

    private func key(_ label: String, height: CGFloat = 42, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(label).font(.mono(14, weight: .medium)).frame(maxWidth: .infinity, minHeight: height)
                .foregroundStyle(Theme.text1)
                .background(Theme.wash(0.1), in: RoundedRectangle(cornerRadius: 12))
        }
        .buttonStyle(.plain)
        .buttonRepeatBehavior(.enabled)
        .accessibilityLabel(label == "esc" ? "Escape" : label == "ctrl" ? "Control keys" : label == "tab" ? "Tab" : label)
    }

    private func icon(_ name: String, on: Bool, label: String, height: CGFloat = 32, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: name).font(.subheadline)
                .contentTransition(.symbolEffect(.replace))
                .frame(width: 40, height: height)
                .foregroundStyle(on ? Theme.inverse : Theme.text1)
                .background(on ? Theme.text1 : Theme.wash(0.08), in: Capsule())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }

    private func chip(_ label: String, systemImage: String? = nil, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 5) {
                if let systemImage { Image(systemName: systemImage).font(.caption) }
                Text(label).font(.mono(13))
            }
            .padding(.horizontal, 13).frame(height: 32)
            .foregroundStyle(Theme.text1)
            .background(Theme.wash(0.08), in: Capsule())
        }
        .buttonStyle(.plain)
    }
}

/// Drag in any direction to send arrow keys: one per 14 pt of travel, so a long drag moves far.
struct ArrowStick: View {
    let send: ([UInt8]) -> Void
    @State private var sent = CGSize.zero
    @State private var offset = CGSize.zero
    private let step: CGFloat = 14

    var body: some View {
        RoundedRectangle(cornerRadius: 12)
            .fill(Theme.wash(0.1))
            .overlay {
                ZStack {
                    Image(systemName: "arrow.up.and.down.and.arrow.left.and.right").font(.system(size: 15, weight: .medium))
                        .foregroundStyle(Theme.text1)
                    Circle().fill(Theme.text1.opacity(0.25)).frame(width: 14, height: 14)
                        .offset(x: max(-20, min(20, offset.width)), y: max(-12, min(12, offset.height)))
                }
            }
            .frame(minHeight: 42)
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 4)
                .onChanged { value in
                    offset = value.translation
                    let dx = value.translation.width - sent.width
                    let dy = value.translation.height - sent.height
                    if abs(dx) >= step, abs(dx) >= abs(dy) {
                        send((dx > 0 ? TerminalKey.right : TerminalKey.left).bytes)
                        sent.width += dx > 0 ? step : -step
                    } else if abs(dy) >= step {
                        send((dy > 0 ? TerminalKey.down : TerminalKey.up).bytes)
                        sent.height += dy > 0 ? step : -step
                    }
                }
                .onEnded { _ in sent = .zero; withAnimation(.spring(duration: 0.2)) { offset = .zero } })
            .sensoryFeedback(.selection, trigger: sent)
            .accessibilityElement()
            .accessibilityLabel("Arrow keys")
            .accessibilityHint("Drag in a direction to move the cursor")
            .accessibilityAdjustableAction { direction in
                send((direction == .increment ? TerminalKey.right : TerminalKey.left).bytes)
            }
            .accessibilityActions {
                Button("Up") { send(TerminalKey.up.bytes) }
                Button("Down") { send(TerminalKey.down.bytes) }
            }
    }
}

/// Ctrl with each key named (MOBILE_GLASS_SPEC §4). ^C on a job running 30 s or more is hold-to-send.
struct CtrlGrid: View {
    let longRunning: Bool
    let send: ([UInt8]) -> Void

    private let keys: [(Character, String)] = [
        ("c", "interrupt"), ("d", "EOF / exit"), ("z", "suspend"), ("l", "clear"),
        ("r", "search history"), ("a", "line start"), ("e", "line end"), ("u", "delete line"),
        ("w", "delete word"), ("k", "kill to end"), ("p", "previous"), ("n", "next"),
    ]

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("CTRL").font(.overline).tracking(0.9).foregroundStyle(Theme.text3)
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 4), spacing: 8) {
                ForEach(keys, id: \.0) { letter, name in
                    let bytes = TerminalKey.control(letter) ?? []
                    if letter == "c" && longRunning {
                        HoldKey(label: "^C", name: "hold") { send(bytes) }
                    } else {
                        Button { send(bytes) } label: { CtrlKeyFace(label: "^\(letter.uppercased())", name: name, red: letter == "c") }
                            .buttonStyle(.plain)
                            .accessibilityLabel("Control \(letter.uppercased()), \(name)")
                    }
                }
            }
        }
        .padding(20)
        .presentationBackground(Theme.ground)
    }
}

private struct CtrlKeyFace: View {
    let label: String
    let name: String
    var red = false

    var body: some View {
        VStack(spacing: 2) {
            Text(label).font(.mono(16, weight: .bold)).foregroundStyle(red ? Theme.destructive : Theme.text1)
            Text(name).font(.system(size: 10)).foregroundStyle(Theme.text3).lineLimit(1).minimumScaleFactor(0.8)
        }
        .frame(maxWidth: .infinity, minHeight: 54)
        .background(Theme.wash(0.08), in: RoundedRectangle(cornerRadius: 12))
    }
}

/// ^C for a long-running job: hold for 0.6 s.
private struct HoldKey: View {
    let label: String
    let name: String
    let action: () -> Void
    @State private var progress: CGFloat = 0

    var body: some View {
        CtrlKeyFace(label: label, name: name, red: true)
            .overlay(alignment: .bottom) {
                GeometryReader { geo in
                    Rectangle().fill(Theme.destructive).frame(width: geo.size.width * progress, height: 3)
                }
                .frame(height: 3)
                .clipShape(RoundedRectangle(cornerRadius: 2))
            }
            .onLongPressGesture(minimumDuration: 0.6) { action() } onPressingChanged: { pressing in
                withAnimation(.linear(duration: pressing ? 0.6 : 0.15)) { progress = pressing ? 1 : 0 }
            }
            .accessibilityElement()
            .accessibilityLabel("Control C, interrupt. The job has run 30 seconds or more")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { action() }
    }
}

/// The compose field. UIKit's text field, because SwiftUI's gives the keyboard
/// up on every Return; this one sends and keeps it.
struct CommandField: UIViewRepresentable {
    @Binding var text: String
    /// Bumped to take the keyboard.
    let focusTick: Int
    let placeholder: String
    let send: () -> Void

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> UITextField {
        let field = UITextField()
        field.delegate = context.coordinator
        field.font = UIFont.monospacedSystemFont(ofSize: 15, weight: .regular)
        field.textColor = UIColor(white: 0.95, alpha: 1)
        field.tintColor = UIColor(red: 0.549, green: 0.620, blue: 1, alpha: 1)
        field.attributedPlaceholder = NSAttributedString(string: placeholder,
                                                         attributes: [.foregroundColor: UIColor(white: 0.45, alpha: 1)])
        field.autocapitalizationType = .none
        field.autocorrectionType = .no
        field.spellCheckingType = .no
        field.smartQuotesType = .no
        field.smartDashesType = .no
        field.keyboardType = .asciiCapable
        field.keyboardAppearance = .dark
        field.returnKeyType = .send
        field.addTarget(context.coordinator, action: #selector(Coordinator.changed(_:)), for: .editingChanged)
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return field
    }

    func updateUIView(_ field: UITextField, context: Context) {
        context.coordinator.parent = self
        if field.text != text { field.text = text }
        if context.coordinator.focusTick != focusTick {
            context.coordinator.focusTick = focusTick
            DispatchQueue.main.async { [weak field] in _ = field?.becomeFirstResponder() }
        }
    }

    @MainActor
    final class Coordinator: NSObject, UITextFieldDelegate {
        var parent: CommandField
        var focusTick = -1
        init(_ parent: CommandField) { self.parent = parent }

        @objc func changed(_ field: UITextField) { parent.text = field.text ?? "" }

        func textFieldShouldReturn(_ field: UITextField) -> Bool {
            parent.send()
            field.text = ""
            return false
        }
    }
}
