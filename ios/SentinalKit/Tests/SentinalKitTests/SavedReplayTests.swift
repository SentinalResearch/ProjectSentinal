import Testing
@testable import SentinalKit

@Suite struct SavedReplayTests {
    @Test func theHeaderReadsSizesAndSkipsBadOnes() {
        #expect(OutputSize.parse("0:120x40,500:54x30") == [OutputSize(offset: 0, cols: 120, rows: 40),
                                                          OutputSize(offset: 500, cols: 54, rows: 30)])
        #expect(OutputSize.parse("x,10:0x5,20:9999x5,30:80x24,40:80") == [OutputSize(offset: 30, cols: 80, rows: 24)])
        #expect(OutputSize.parse(nil).isEmpty)
    }

    @Test func outputIsCutWhereTheSizeChanged() {
        let bytes = Array(0..<10).map(UInt8.init)
        let sizes = [OutputSize(offset: 103, cols: 54, rows: 30), OutputSize(offset: 0, cols: 120, rows: 40),
                     OutputSize(offset: 107, cols: 80, rows: 24), OutputSize(offset: 103, cols: 54, rows: 30)]
        let segments = SavedReplay.segments(bytes, start: 100, sizes: sizes)
        #expect(segments.map(\.size?.cols) == [120, 54, 80])
        #expect(segments.map(\.bytes) == [[0, 1, 2], [3, 4, 5, 6], [7, 8, 9]])
    }

    @Test func outputSavedBeforeSizesKeepsTheScreensSize() {
        let segments = SavedReplay.segments([1, 2, 3], start: 0, sizes: [])
        #expect(segments == [SavedReplay.Segment(size: nil, bytes: [1, 2, 3])])
    }

    @Test func aChangeAtTheVeryStartAppliesToTheFirstByte() {
        let segments = SavedReplay.segments([1, 2], start: 50, sizes: [OutputSize(offset: 50, cols: 90, rows: 20)])
        #expect(segments == [SavedReplay.Segment(size: OutputSize(offset: 50, cols: 90, rows: 20), bytes: [1, 2])])
    }
}
