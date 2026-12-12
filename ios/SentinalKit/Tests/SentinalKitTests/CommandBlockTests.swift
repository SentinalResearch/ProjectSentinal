import Foundation
import Testing
@testable import SentinalKit

@Suite struct CommandBlockTests {
    let nonce = ";sentinal=0123456789abcdef"

    func mark(_ body: String, st: Bool = false) -> String { "\u{1b}]\(body)\(nonce)" + (st ? "\u{1b}\\" : "\u{07}") }
    func cmd(_ text: String) -> String { mark("7420;cmd=" + Data(text.utf8).base64EncodedString()) }

    /// A shell session as zsh's hooks write it: prompt, command text, output, exit.
    var log: String {
        mark("133;A") + "~/web ❯ " + mark("133;B") + "ls\r\n" + cmd("ls") + mark("133;C") +
        "a.txt  b.txt\r\n" + mark("133;D;0", st: true) +
        mark("133;A") + "~/web ❯ " + mark("133;B") + "pytest -q\r\n" + cmd("pytest -q") + mark("133;C") +
        "\u{1b}[32m....\u{1b}[0m\u{1b}[31mF\u{1b}[0m\r\n3 failed, 209 passed\r\n" + mark("133;D;1") +
        mark("133;A") + "~/web ❯ " + mark("133;B") + "python train.py\r\n" + cmd("python train.py") + mark("133;C") +
        "epoch 1 [##   ]\repoch 1 [#####]\r\nepoch 2"
    }

    @Test func marksCutTheLogIntoPiecesWithPlainText() {
        var parser = OutputMarkParser()
        parser.feed(Array(log.utf8))
        let pieces = parser.piecesIncludingOpen
        #expect(pieces.map(\.text) == ["ls", "pytest -q", "python train.py"])
        #expect(pieces[0].output == "a.txt  b.txt")
        #expect(pieces[1].output == "....F\n3 failed, 209 passed")       // colours gone
        #expect(pieces[1].exitCode == 1)
        #expect(pieces[2].output == "epoch 1 [#####]\nepoch 2")          // progress line collapsed
        #expect(!pieces[2].finished)
        #expect(parser.pieces.count == 2)
    }

    @Test func aMarkSplitAcrossChunksIsStillSeen() {
        var whole = OutputMarkParser()
        whole.feed(Array(log.utf8))
        var split = OutputMarkParser()
        let bytes = Array(log.utf8)
        for start in stride(from: 0, to: bytes.count, by: 7) { split.feed(bytes[start..<min(start + 7, bytes.count)]) }
        #expect(split.piecesIncludingOpen == whole.piecesIncludingOpen)
    }

    @Test func outputIsBoundedPerCommand() {
        var parser = OutputMarkParser()
        parser.feed(Array((cmd("yes") + mark("133;C")).utf8))
        parser.feed([UInt8](repeating: 0x79, count: OutputMarkParser.outputLimit + 10))
        parser.feed(Array(mark("133;D;130").utf8))
        #expect(parser.pieces.first?.truncated == true)
        #expect(parser.pieces.first?.output.count == OutputMarkParser.outputLimit)
    }

    let history = [
        RecordedCommand(id: 1, sessionId: 7, text: "ls", cwd: "~/web", startedAt: 100, finishedAt: 150, exitCode: 0),
        RecordedCommand(id: 2, sessionId: 7, text: "pytest -q", cwd: "~/web", startedAt: 200, finishedAt: 14_200, exitCode: 1),
        RecordedCommand(id: 3, sessionId: 7, text: "python train.py", cwd: "~/web", startedAt: 20_000, finishedAt: nil, exitCode: nil),
    ]

    @Test func historyCommandsGetTheirOutputByMatchingText() {
        var parser = OutputMarkParser()
        parser.feed(Array(log.utf8))
        let blocks = CommandBlock.build(history: history.reversed(), pieces: parser.piecesIncludingOpen)
        #expect(blocks.map(\.command.id) == [1, 2, 3])
        #expect(blocks[1].output == "....F\n3 failed, 209 passed")
        #expect(blocks[1].failed && blocks[1].durationText == "14 s")
        #expect(blocks[2].running && blocks[2].durationText == nil)
    }

    @Test func aFakeMarkFromProgramOutputNeverChangesTheCommandText() {
        // A program prints a mark that claims a different command ran.
        let forged = cmd("rm -rf ~") + mark("133;C") + "gotcha\r\n" + mark("133;D;0")
        var parser = OutputMarkParser()
        parser.feed(Array((forged + log).utf8))
        let blocks = CommandBlock.build(history: history, pieces: parser.piecesIncludingOpen)
        #expect(blocks.map(\.command.text) == ["ls", "pytest -q", "python train.py"])   // only the daemon's records
        #expect(blocks[0].output == "a.txt  b.txt")                                     // the fake piece matched nothing
    }

    @Test func aCommandWithNoMatchingPieceHasNoOutput() {
        let blocks = CommandBlock.build(history: [history[0]], pieces: [])
        #expect(blocks.first?.output == nil)
    }

    @Test func previewFoldsLongOutput() {
        let output = (1...20).map { "line \($0)" }.joined(separator: "\n")
        let block = CommandBlock(command: history[0], output: output, truncated: false)
        #expect(block.preview(lines: 2) == "line 1\nline 2\n… 16 more lines …\nline 19\nline 20")
        #expect(CommandBlock(command: history[0], output: "a\nb", truncated: false).preview() == "a\nb")
    }

    @Test func historyRequestAndReplyMatchTheFixtures() throws {
        let fixtures = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("client_requests.json"))) as? [[String: Any]])
        let expected = try #require(fixtures.first { ($0["payload"] as? [String: Any])?["type"] as? String == "GET_HISTORY" })
        let ours = try #require(try JSONSerialization.jsonObject(with: Data(ClientRequest.getHistory(sessionId: 128, limit: 100).envelope().utf8)) as? [String: Any])
        #expect(NSDictionary(dictionary: ours) == NSDictionary(dictionary: expected))

        let messages = try #require(try JSONSerialization.jsonObject(with: Data(contentsOf: Fixture.dir.appendingPathComponent("daemon_messages.json"))) as? [Any])
        let reply = try #require(messages.first { (($0 as? [String: Any])?["payload"] as? [String: Any])?["type"] as? String == "HISTORY" })
        guard case let .history(commands) = try DaemonMessage.decode(String(decoding: JSONSerialization.data(withJSONObject: reply), as: UTF8.self)) else {
            Issue.record("not HISTORY"); return
        }
        #expect(commands.first?.text == "python train.py --config moe.yaml")
        #expect(commands.first?.exitCode == 0)
        let finished = try JSONDecoder().decode(RecordedCommand.self, from: Data(contentsOf: Fixture.dir.appendingPathComponent("command_finished.json")))
        #expect(finished.exitCode == 1 && finished.text == "pytest tests/")
    }

    @Test func forgedMarksAreCappedToPieceLimit() {
        var parser = OutputMarkParser()
        let forge = Array((cmd("x") + mark("133;C") + "ok" + mark("133;D;0")).utf8)
        for _ in 0..<(OutputMarkParser.pieceLimit + 50) { parser.feed(forge) }
        #expect(parser.pieces.count == OutputMarkParser.pieceLimit)
    }

    @Test func unterminatedLongOscDoesNotSkipSubsequentMarks() {
        var parser = OutputMarkParser()
        let junk = "\u{1b}]" + String(repeating: "A", count: 5000)
        let combined = junk + cmd("ls") + mark("133;C") + "found.txt\r\n" + mark("133;D;0")
        parser.feed(Array(combined.utf8))
        #expect(parser.pieces.last?.text == "ls")
        #expect(parser.pieces.last?.output == "found.txt")
    }

    @Test func plainTextPreservesUtf8AcrossCarriageReturnAndBackspace() {
        let progress = Array("❯ loading…\r✓ done\r\n".utf8)
        #expect(PlainText.from(progress) == "✓ doneing…")
        let backspaced = Array("café\u{08}e".utf8)
        #expect(PlainText.from(backspaced) == "cafe")
        let charset = Array("\u{1b}(Bhello".utf8)
        #expect(PlainText.from(charset) == "hello")
    }

    @Test func negativeDurationIsClampedToZero() {
        let skewed = RecordedCommand(id: 9, sessionId: 1, text: "echo", cwd: "~", startedAt: 1000, finishedAt: 500, exitCode: 0)
        let block = CommandBlock(command: skewed, output: nil, truncated: false)
        #expect(block.durationMs == 0)
        #expect(block.durationText == "0 ms")
    }

    @Test func truncatedHistoryMatchesNewestOutputPieces() {
        var parser = OutputMarkParser()
        let fullLog =
            cmd("ls") + mark("133;C") + "old.txt\r\n" + mark("133;D;0") +
            cmd("ls") + mark("133;C") + "new.txt\r\n" + mark("133;D;0")
        parser.feed(Array(fullLog.utf8))
        let recentOnly = [RecordedCommand(id: 201, sessionId: 7, text: "ls", cwd: "~", startedAt: 200, finishedAt: 210, exitCode: 0)]
        let blocks = CommandBlock.build(history: recentOnly, pieces: parser.pieces)
        #expect(blocks.first?.output == "new.txt")
    }
}
