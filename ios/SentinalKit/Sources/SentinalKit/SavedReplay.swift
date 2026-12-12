import Foundation

/// From `offset` in a Session's saved output on, the program drew at `cols` × `rows`.
public struct OutputSize: Sendable, Equatable {
    public let offset: UInt64
    public let cols: Int
    public let rows: Int

    public init(offset: UInt64, cols: Int, rows: Int) {
        self.offset = offset
        self.cols = cols
        self.rows = rows
    }

    /// The largest size a replay takes; anything bigger in the header is ignored.
    public static let maxCols = 500
    public static let maxRows = 300

    /// Reads `x-sentinal-output-sizes` (`offset:colsxrows,…`). A malformed entry is skipped:
    /// the header comes from a Machine, so it is untrusted input.
    public static func parse(_ header: String?) -> [OutputSize] {
        guard let header, header.count <= 4096 else { return [] }
        return header.split(separator: ",").prefix(64).compactMap { entry in
            let parts = entry.split(separator: ":")
            guard parts.count == 2, let offset = UInt64(parts[0]) else { return nil }
            let size = parts[1].split(separator: "x")
            guard size.count == 2, let cols = Int(size[0]), let rows = Int(size[1]),
                  (1...maxCols).contains(cols), (1...maxRows).contains(rows) else { return nil }
            return OutputSize(offset: offset, cols: cols, rows: rows)
        }
    }
}

/// Saved output cut where its terminal size changed, so each piece replays at the size it was drawn at.
public enum SavedReplay {
    public struct Segment: Sendable, Equatable {
        /// The size to take before feeding `bytes`; nil keeps the screen's own size.
        public let size: OutputSize?
        public let bytes: [UInt8]
    }

    /// `bytes` start at `start` in the saved output. `sizes` may come from several pages,
    /// in any order and with repeats.
    public static func segments(_ bytes: [UInt8], start: UInt64, sizes: [OutputSize]) -> [Segment] {
        var byOffset: [UInt64: OutputSize] = [:]
        for size in sizes { byOffset[size.offset] = size }
        let ordered = byOffset.values.sorted { $0.offset < $1.offset }
        let end = start + UInt64(bytes.count)
        var current = ordered.last { $0.offset <= start }
        var cuts = ordered.filter { $0.offset > start && $0.offset < end }
        var segments: [Segment] = []
        var from = start
        while from < end {
            let next = cuts.first
            let to = next?.offset ?? end
            let piece = Array(bytes[Int(from - start)..<Int(to - start)])
            if !piece.isEmpty { segments.append(Segment(size: current, bytes: piece)) }
            if let next { current = next; cuts.removeFirst() }
            from = to
        }
        return segments
    }
}
