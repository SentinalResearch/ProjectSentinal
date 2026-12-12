// Command blocks (design §5.1): each Command a Session ran, with its exit code,
// time and output, so the owner can fold, copy and run it again on a phone.
//
// Two sources, kept apart on purpose:
// - The daemon's Command history (GET_HISTORY) gives the command text, exit code
//   and times. The daemon counts a shell mark only when it carries the Session's
//   secret nonce, so this list is trusted.
// - The Session's saved output log gives the output: the shell's OSC 133 marks
//   (A prompt, B command, C output, D;exit end) and OSC 7420 cmd= text cut it into
//   pieces. The app cannot check the nonce, so a program could print a fake mark.
//   A piece is attached to a history Command only when its command text matches;
//   at worst a fake mark shows some output under the wrong Command. Nothing from
//   the log is ever sent to a shell: "Run again" uses the history text and only
//   fills the Line field for the owner to read and send.

import Foundation

/// A Command as the daemon recorded it (`crates/protocol` `Command`).
public struct RecordedCommand: Decodable, Sendable, Equatable, Identifiable {
    public let id: UInt64
    public let sessionId: UInt64
    public let text: String
    public let cwd: String
    public let startedAt: Timestamp
    public let finishedAt: Timestamp?
    public let exitCode: Int32?

    enum CodingKeys: String, CodingKey {
        case id, text, cwd
        case sessionId = "session_id", startedAt = "started_at", finishedAt = "finished_at", exitCode = "exit_code"
    }

    public init(id: UInt64, sessionId: UInt64, text: String, cwd: String, startedAt: Timestamp, finishedAt: Timestamp?, exitCode: Int32?) {
        self.id = id; self.sessionId = sessionId; self.text = text; self.cwd = cwd
        self.startedAt = startedAt; self.finishedAt = finishedAt; self.exitCode = exitCode
    }
}

/// One piece of output the shell's marks cut from the log.
public struct MarkedOutput: Sendable, Equatable {
    /// The command text the shell reported (OSC 7420), if any. Untrusted: used only to match.
    public var text: String?
    /// Plain text: colours and cursor moves removed, `\r` progress lines collapsed.
    public var output: String
    public var exitCode: Int32?
    /// More output than the phone keeps per Command.
    public var truncated: Bool
    /// The end mark has arrived.
    public var finished: Bool
}

/// Cuts a saved output log into pieces at the shell's marks. Feed bytes in any chunks.
public struct OutputMarkParser: Sendable {
    /// The most output kept per Command.
    public static let outputLimit = 256 * 1024
    /// The most pieces retained so forged marks in untrusted output cannot exhaust memory.
    public static let pieceLimit = 512

    public private(set) var pieces: [MarkedOutput] = []
    private var pendingText: String?
    private var inOutput = false
    private var current: [UInt8] = []
    private var carry: [UInt8] = []

    public init() {}

    public mutating func feed<C: Collection>(_ bytes: C) where C.Element == UInt8 {
        let data = carry + Array(bytes)
        carry = []
        var i = 0
        while i < data.count {
            guard data[i] == 0x1b, i + 1 < data.count else {
                if data[i] == 0x1b { carry = [0x1b]; return }   // a lone ESC at the end: wait for more
                if inOutput { keep(data[i]) }
                i += 1
                continue
            }
            guard data[i + 1] == 0x5d else {                    // not OSC: part of the output
                if inOutput { keep(data[i]) }
                i += 1
                continue
            }
            // OSC: ESC ] payload (BEL | ESC \)
            var j = i + 2
            var end: (payload: Int, next: Int)?
            let scanLimit = min(data.count, i + 4098)
            while j < scanLimit {
                if data[j] == 0x07 { end = (j, j + 1); break }
                if data[j] == 0x1b, j + 1 < data.count, data[j + 1] == 0x5c { end = (j, j + 2); break }
                if data[j] == 0x1b, j + 1 == data.count { break }
                j += 1
            }
            guard let end else {
                if data.count - i > 4096 {
                    // Unterminated OSC longer than 4 KB: treat this ESC as literal output and keep scanning for later marks.
                    if inOutput { keep(data[i]) }
                    i += 1
                    continue
                }
                carry = Array(data[i...])                          // finish it with the next chunk
                return
            }
            handle(String(decoding: data[(i + 2)..<end.payload], as: UTF8.self))
            i = end.next
        }
    }

    private mutating func handle(_ payload: String) {
        // Drop a trailing `;sentinal=<nonce>`: the app cannot check it anyway.
        let body = payload.components(separatedBy: ";sentinal=").first ?? payload
        if body == "133;A" || body == "133;B" {
            if inOutput { close(exit: nil) }
        } else if body == "133;C" {
            if inOutput { close(exit: nil) }
            inOutput = true
            current = []
        } else if body.hasPrefix("133;D") {
            let exit = body.split(separator: ";").dropFirst(2).first.flatMap { Int32($0) }
            if inOutput { close(exit: exit) }
        } else if body.hasPrefix("7420;cmd=") {
            pendingText = Data(base64Encoded: String(body.dropFirst("7420;cmd=".count)))
                .flatMap { String(data: $0, encoding: .utf8) }
        }
        // Any other OSC (titles, cwd, links) is not output.
    }

    private mutating func keep(_ byte: UInt8) {
        if current.count < Self.outputLimit { current.append(byte) } else { overflow = true }
    }

    private var overflow = false

    private mutating func close(exit: Int32?) {
        pieces.append(MarkedOutput(text: pendingText, output: PlainText.from(current), exitCode: exit,
                                   truncated: overflow, finished: exit != nil))
        if pieces.count > Self.pieceLimit {
            pieces.removeFirst(pieces.count - Self.pieceLimit)
        }
        pendingText = nil
        inOutput = false
        overflow = false
        current = []
    }

    /// The pieces, plus the one still running (output without an end mark yet).
    public var piecesIncludingOpen: [MarkedOutput] {
        guard inOutput else { return pieces }
        return pieces + [MarkedOutput(text: pendingText, output: PlainText.from(current), exitCode: nil, truncated: overflow, finished: false)]
    }
}

/// Terminal bytes as plain text: what a person would copy.
public enum PlainText {
    public static func from(_ bytes: [UInt8]) -> String {
        // First pass: strip terminal escape sequences and control bytes while preserving UTF-8 and layout controls.
        var cleaned: [UInt8] = []
        cleaned.reserveCapacity(bytes.count)
        var i = 0
        while i < bytes.count {
            let b = bytes[i]
            switch b {
            case 0x1b:
                if i + 1 < bytes.count, bytes[i + 1] == 0x5b {
                    // CSI: ESC [ params final
                    i += 2
                    while i < bytes.count, !(0x40...0x7e).contains(bytes[i]) { i += 1 }
                } else if i + 1 < bytes.count, bytes[i + 1] == 0x5d {
                    // OSC: ESC ] ... (BEL | ST)
                    i += 2
                    while i < bytes.count, bytes[i] != 0x07,
                          !(bytes[i] == 0x1b && i + 1 < bytes.count && bytes[i + 1] == 0x5c) { i += 1 }
                    if i < bytes.count, bytes[i] == 0x1b { i += 1 }
                } else if i + 2 < bytes.count, [0x28, 0x29, 0x2a, 0x2b].contains(bytes[i + 1]) {
                    // 3-byte charset designation (e.g. ESC ( B)
                    i += 2
                } else {
                    i += 1
                }
            case 0x08, 0x09, 0x0a, 0x0d:
                cleaned.append(b)
            case 0x00..<0x20, 0x7f:
                break
            default:
                cleaned.append(b)
            }
            i += 1
        }

        // Second pass: collapse carriage-return redraws, backspaces, and tabs at scalar boundaries (in-place, O(n)).
        let decoded = String(decoding: cleaned, as: UTF8.self)
        var lines: [[UnicodeScalar]] = [[]]
        var column = 0
        for scalar in decoded.unicodeScalars {
            switch scalar.value {
            case 0x0d:
                column = 0                     // a progress bar redraws its line
            case 0x0a:
                lines.append([])
                column = 0
            case 0x08:
                column = max(0, column - 1)
            case 0x09:
                let last = lines.count - 1
                repeat {
                    if column < lines[last].count { lines[last][column] = " " } else { lines[last].append(" ") }
                    column += 1
                } while column % 8 != 0
            default:
                let last = lines.count - 1
                if column < lines[last].count { lines[last][column] = scalar } else { lines[last].append(scalar) }
                column += 1
            }
        }

        var text = lines.map { scalars -> String in
            var end = scalars.count
            while end > 0, scalars[end - 1].properties.isWhitespace { end -= 1 }
            return String(String.UnicodeScalarView(scalars[..<end]))
        }
        while text.first?.isEmpty == true { text.removeFirst() }
        while text.last?.isEmpty == true { text.removeLast() }
        return text.joined(separator: "\n")
    }
}

/// A Command as the phone shows it: the trusted record and, when found, its output.
public struct CommandBlock: Sendable, Equatable, Identifiable {
    public let command: RecordedCommand
    /// Nil when the log had no piece whose command text matched.
    public let output: String?
    public let truncated: Bool

    public init(command: RecordedCommand, output: String?, truncated: Bool) {
        self.command = command; self.output = output; self.truncated = truncated
    }

    public var id: UInt64 { command.id }
    public var running: Bool { command.finishedAt == nil }
    public var failed: Bool { (command.exitCode ?? 0) != 0 }

    /// Milliseconds from start to finish, when finished.
    public var durationMs: Int64? { command.finishedAt.map { max(0, $0 - command.startedAt) } }

    /// "14 s", "2 min 5 s", "1 h 31 min".
    public var durationText: String? {
        guard let ms = durationMs else { return nil }
        let s = ms / 1000
        if s < 1 { return "\(ms) ms" }
        if s < 60 { return "\(s) s" }
        if s < 3600 { return "\(s / 60) min \(s % 60) s" }
        return "\(s / 3600) h \((s % 3600) / 60) min"
    }

    /// The first and last lines of the output, for a folded block.
    public func preview(lines count: Int = 3) -> String? {
        guard let output, !output.isEmpty else { return nil }
        let lines = output.split(separator: "\n", omittingEmptySubsequences: false)
        if lines.count <= count * 2 { return output }
        return (lines.prefix(count) + ["… \(lines.count - count * 2) more lines …"] + lines.suffix(count)).joined(separator: "\n")
    }

    /// Builds blocks: every history Command, oldest first, matching from newest to oldest
    /// so recent history aligns with the newest output pieces when earlier history was truncated.
    public static func build(history: [RecordedCommand], pieces: [MarkedOutput]) -> [CommandBlock] {
        let sorted = history.sorted { ($0.startedAt, $0.id) < ($1.startedAt, $1.id) }
        var matched = Array<MarkedOutput?>(repeating: nil, count: sorted.count)
        var upperBound = pieces.count
        for index in sorted.indices.reversed() {
            let wanted = sorted[index].text.trimmingCharacters(in: .whitespacesAndNewlines)
            var j = upperBound - 1
            while j >= 0 {
                if pieces[j].text?.trimmingCharacters(in: .whitespacesAndNewlines) == wanted {
                    matched[index] = pieces[j]
                    upperBound = j
                    break
                }
                j -= 1
            }
        }
        return zip(sorted, matched).map { command, found in
            CommandBlock(command: command, output: found?.output, truncated: found?.truncated ?? false)
        }
    }
}
