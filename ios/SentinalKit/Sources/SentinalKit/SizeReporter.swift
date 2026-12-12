// When to tell the daemon this screen's box. The keyboard sliding away for a
// moment (a sheet, Line ↔ Keys) must not resize a running program twice, so a
// new box is reported only once it has held still, never while a sheet holds
// the size, and never when it is the box already reported.

import Foundation

/// A terminal box in cells.
public struct TerminalBox: Equatable, Sendable {
    public let cols: Int
    public let rows: Int
    public init(cols: Int, rows: Int) { self.cols = cols; self.rows = rows }
}

public struct SizeReporter: Sendable {
    /// How long a box must hold still before it is reported.
    public static let settle: Duration = .milliseconds(400)

    public private(set) var reported: TerminalBox?
    public private(set) var pending: TerminalBox?
    public private(set) var held = false

    public init() {}

    /// The view measured a box. Returns true when the caller should wait `settle` and then call `settled()`.
    public mutating func propose(_ box: TerminalBox) -> Bool {
        pending = box
        return !held && box != reported
    }

    /// The wait ended: the box to report, if it still differs from the last one reported.
    public mutating func settled() -> TerminalBox? {
        guard !held, let box = pending, box != reported else { return nil }
        reported = box
        return box
    }

    /// The box was reported some other way (the ATTACH or the first VIEWER_STATE).
    public mutating func didReport(_ box: TerminalBox) {
        reported = box
        pending = box
    }

    /// A sheet covers the keyboard: keep the Session's size as it is.
    public mutating func hold() { held = true }

    /// The sheet is gone: report the current box if it changed meanwhile.
    public mutating func release() -> TerminalBox? {
        held = false
        return settled()
    }
}
