// Sentinal's look on iOS: minimal and Swiss (docs/NATIVE_APP_DESIGN.md §6).
// Monochrome; colour only for a state's glyph, red for ^C and blue for "you.".
// One 24 pt margin; a heavy rule opens a section, hairlines split rows.

import SwiftUI
import SentinalKit

enum Theme {
    static let margin: CGFloat = 24
    static let ground = Color(red: 0.039, green: 0.039, blue: 0.039)          // #0a0a0a
    static let terminal = Color(red: 0.047, green: 0.047, blue: 0.047)        // #0c0c0c, never glass
    static let text1 = Color(red: 0.949, green: 0.949, blue: 0.941)           // #f2f2f0
    static let text2 = Color(red: 0.651, green: 0.651, blue: 0.635)           // #a6a6a2
    static let text3 = Color(red: 0.541, green: 0.541, blue: 0.525)           // #8a8a86
    static let hairline = Color(red: 0.149, green: 0.149, blue: 0.149)        // #262626
    static let outline = Color(white: 0.23)
    /// A card one step above the ground.
    static let raised = Color(white: 0.085)
    static let accent = Color(red: 0.239, green: 0.353, blue: 0.996)          // #3d5afe
    static let accentText = Color(red: 0.549, green: 0.620, blue: 1.0)        // #8c9eff
    static let destructive = Color(red: 1.0, green: 0.231, blue: 0.188)       // #ff3b30

    static func color(_ state: SessionState) -> Color {
        switch state {
        case .waiting: Color(red: 1.0, green: 0.816, blue: 0.0)
        case .failed: Color(red: 1.0, green: 0.231, blue: 0.184)
        case .stalled: Color(red: 1.0, green: 0.541, blue: 0.0)
        case .running: Color(red: 0.161, green: 0.827, blue: 0.373)
        case .completed: Color(red: 0.212, green: 0.773, blue: 0.910)
        case .interrupted: Color(red: 1.0, green: 0.361, blue: 0.659)
        case .created: Color(red: 0.725, green: 0.659, blue: 1.0)
        default: Color(red: 0.612, green: 0.612, blue: 0.596)
        }
    }

    /// State words for people; the glyph carries the same meaning.
    static func word(_ state: SessionState) -> String {
        switch state {
        case .waiting: "Waiting for you"
        case .failed: "Failed"
        case .stalled: "Stalled"
        case .running: "Running"
        case .completed: "Finished"
        case .idle: "Idle"
        case .created: "Starting"
        case .interrupted: "Interrupted"
        case .disconnected: "Disconnected"
        case .unknown(let raw): raw.capitalized
        }
    }
}

extension Font {
    /// Bold display headings (Archivo in the design; SF until the font is bundled).
    static func heading(_ size: CGFloat) -> Font { .system(size: size, weight: .bold).width(.standard) }
    /// The very large thin numbers.
    static func thin(_ size: CGFloat) -> Font { .system(size: size, weight: .ultraLight) }
    /// Anything a machine says.
    static func mono(_ size: CGFloat, weight: Font.Weight = .regular) -> Font { .system(size: size, weight: weight, design: .monospaced) }
    /// Uppercase overlines.
    static let overline = Font.system(size: 11, weight: .bold)
}

/// The `/.` mark: a heavy slash and a blue dot.
struct Mark: View {
    var size: CGFloat = 22

    var body: some View {
        Canvas { context, canvas in
            let unit = canvas.width / 24
            var slash = Path()
            slash.move(to: CGPoint(x: 5 * unit, y: 22 * unit))
            slash.addLine(to: CGPoint(x: 13.5 * unit, y: 2 * unit))
            context.stroke(slash, with: .color(Theme.text1), style: StrokeStyle(lineWidth: 3.4 * unit, lineCap: .square))
            let r = 3.4 * unit
            context.fill(Path(ellipseIn: CGRect(x: 18 * unit - r, y: 18.5 * unit - r, width: 2 * r, height: 2 * r)), with: .color(Theme.accent))
        }
        .frame(width: size, height: size)
        .accessibilityLabel("Sentinal")
    }
}

/// A state as a thin circle in its colour with its own glyph inside, so it is never colour alone.
struct StateGlyph: View {
    let state: SessionState
    var size: CGFloat = 22

    var body: some View {
        Canvas { context, canvas in
            let u = canvas.width / 24
            let color = Theme.color(state)
            let ring = Path(ellipseIn: CGRect(x: 2.5 * u, y: 2.5 * u, width: 19 * u, height: 19 * u))
            let stroke = StrokeStyle(lineWidth: 1.5 * u, lineCap: .round, lineJoin: .round,
                                     dash: state == .disconnected ? [3 * u, 3 * u] : [])
            context.stroke(ring, with: .color(color), style: stroke)
            var glyph = Path()
            func line(_ a: (Double, Double), _ b: (Double, Double)) {
                glyph.move(to: CGPoint(x: a.0 * u, y: a.1 * u)); glyph.addLine(to: CGPoint(x: b.0 * u, y: b.1 * u))
            }
            switch state {
            case .running:
                context.fill(Path(ellipseIn: CGRect(x: 8.5 * u, y: 8.5 * u, width: 7 * u, height: 7 * u)), with: .color(color)); return
            case .waiting:
                glyph.move(to: CGPoint(x: 9.5 * u, y: 9.5 * u))
                glyph.addCurve(to: CGPoint(x: 12 * u, y: 14 * u), control1: CGPoint(x: 9.5 * u, y: 6 * u), control2: CGPoint(x: 16 * u, y: 7 * u))
                line((12, 16.8), (12, 17))
            case .failed: line((9, 9), (15, 15)); line((15, 9), (9, 15))
            case .stalled: line((10, 8.5), (10, 15.5)); line((14, 8.5), (14, 15.5))
            case .completed: glyph.move(to: CGPoint(x: 8 * u, y: 12.5 * u)); glyph.addLine(to: CGPoint(x: 10.6 * u, y: 15.1 * u)); glyph.addLine(to: CGPoint(x: 16 * u, y: 9.5 * u))
            case .idle: line((8, 12), (16, 12))
            case .created: line((12, 8), (12, 16)); line((8, 12), (16, 12))
            case .interrupted: glyph.addRect(CGRect(x: 9.5 * u, y: 9.5 * u, width: 5 * u, height: 5 * u))
            default: break
            }
            context.stroke(glyph, with: .color(color), style: StrokeStyle(lineWidth: 1.7 * u, lineCap: .round, lineJoin: .round))
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }
}

/// A section start: an overline on a heavy rule, with an optional quiet value on the right.
struct SectionHead: View {
    let title: String
    var value: String = ""

    var body: some View {
        VStack(spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(title.uppercased()).font(.overline).tracking(0.9).foregroundStyle(Theme.text1)
                Spacer()
                Text(value).font(.footnote).foregroundStyle(Theme.text3)
            }
            Rectangle().fill(Theme.text1).frame(height: 1.5)
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }
}

/// White capsule for the one primary action on a screen.
struct PrimaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .frame(maxWidth: .infinity, minHeight: 56)
            .foregroundStyle(Color.black)
            .background(Theme.text1.opacity(configuration.isPressed ? 0.8 : 1), in: Capsule())
    }
}

/// Outlined capsule for the second choice.
struct OutlineButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .frame(maxWidth: .infinity, minHeight: 56)
            .foregroundStyle(Theme.text1)
            .background(Color.white.opacity(configuration.isPressed ? 0.08 : 0), in: Capsule())
            .overlay(Capsule().strokeBorder(Theme.outline, lineWidth: 1))
    }
}
