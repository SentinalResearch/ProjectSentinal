import Testing
@testable import SentinalKit

@Suite struct SizeReporterTests {
    let small = TerminalBox(cols: 54, rows: 19)
    let tall = TerminalBox(cols: 54, rows: 38)

    @Test func aBoxIsReportedOnceItHoldsStill() {
        var reporter = SizeReporter()
        reporter.didReport(small)
        let wait = reporter.propose(tall)
        #expect(wait)
        #expect(reporter.settled() == tall)
        #expect(reporter.settled() == nil)            // already reported
    }

    @Test func aBoxThatComesBackBeforeItSettlesIsNotReported() {
        var reporter = SizeReporter()
        reporter.didReport(small)
        _ = reporter.propose(tall)                     // the keyboard slides away …
        let wait = reporter.propose(small)             // … and back before the wait ends
        #expect(!wait)
        #expect(reporter.settled() == nil)
    }

    @Test func aSheetHoldsTheSizeAndReleaseReportsOnlyARealChange() {
        var reporter = SizeReporter()
        reporter.didReport(small)
        reporter.hold()
        let wait = reporter.propose(tall)              // the Ctrl grid hides the keyboard
        #expect(!wait)
        #expect(reporter.settled() == nil)
        _ = reporter.propose(small)                    // keyboard back as the sheet closes
        #expect(reporter.release() == nil)

        reporter.hold()
        _ = reporter.propose(TerminalBox(cols: 90, rows: 20))   // rotated while the sheet was open
        #expect(reporter.release() == TerminalBox(cols: 90, rows: 20))
    }
}
