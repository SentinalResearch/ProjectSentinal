// Sentinal's look on iOS: minimal and Swiss (docs/NATIVE_APP_DESIGN.md §6).
// Monochrome, light or dark; colour only for a state's glyph, red for ^C and blue for "you.".
// One 24 pt margin; a heavy rule opens a section, hairlines split rows.

import SwiftUI
import SentinalKit

enum Theme {
    static let margin: CGFloat = 24
    // Dark values first, light second: the web app's tokens (web/src/styles/tokens.css).
    static let ground = dynamic(0x0A0A0A, 0xF7F6F2)
    /// The terminal is #0c0c0c in both appearances, so program colours stay true; never glass.
    static let terminal = Color(red: 0.047, green: 0.047, blue: 0.047)
    static let text1 = dynamic(0xF2F2F0, 0x0A0A0A)
    static let text2 = dynamic(0xA6A6A2, 0x4A4A46)
    static let text3 = dynamic(0x8A8A86, 0x5E5E5A)
    static let hairline = dynamic(0x262626, 0xD9D8D2)
    static let outline = dynamic(0x3B3B3B, 0xB5B4AE)
    /// A card one step above the ground.
    static let raised = dynamic(0x161616, 0xEFEEE9)
    static let accent = dynamic(0x3D5AFE, 0x2A44E0)
    static let accentText = dynamic(0x8C9EFF, 0x2A44E0)
    static let destructive = dynamic(0xFF3B30, 0xC4210F)
    /// Text and glyphs on a `text1` fill: black on the light capsule, white on the dark one.
    static let inverse = dynamic(0x000000, 0xFFFFFF)

    /// A quiet fill for chips and keys: white over dark, ink over light.
    static func wash(_ opacity: Double) -> Color {
        Color(UIColor { traits in
            traits.userInterfaceStyle == .light ? UIColor(white: 0.04, alpha: opacity * 0.75) : UIColor(white: 1, alpha: opacity)
        })
    }

    static func dynamic(_ dark: UInt32, _ light: UInt32) -> Color {
        Color(UIColor { traits in UIColor(rgb: traits.userInterfaceStyle == .light ? light : dark) })
    }

    static func color(_ state: SessionState) -> Color {
        switch state {
        case .waiting: dynamic(0xFFD000, 0x7D5B00)
        case .failed: dynamic(0xFF3B2F, 0xC4210F)
        case .stalled: dynamic(0xFF8A00, 0x9A4B00)
        case .running: dynamic(0x29D35F, 0x0A7030)
        case .completed: dynamic(0x36C5E8, 0x0A6680)
        case .interrupted: dynamic(0xFF5CA8, 0xB01F6A)
        case .created: dynamic(0xB9A8FF, 0x5B45C9)
        default: dynamic(0x9C9C98, 0x5E5E5A)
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

extension UIColor {
    convenience init(rgb: UInt32) {
        self.init(red: CGFloat((rgb >> 16) & 0xFF) / 255, green: CGFloat((rgb >> 8) & 0xFF) / 255,
                  blue: CGFloat(rgb & 0xFF) / 255, alpha: 1)
    }
}

/// The owner's choice in Settings → Appearance; System follows iOS.
enum Appearance: String, CaseIterable {
    case system = "System", light = "Light", dark = "Dark"

    var scheme: ColorScheme? {
        switch self {
        case .system: nil
        case .light: .light
        case .dark: .dark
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
            .foregroundStyle(Theme.inverse)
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
            .background(Theme.wash(configuration.isPressed ? 0.08 : 0), in: Capsule())
            .overlay(Capsule().strokeBorder(Theme.outline, lineWidth: 1))
    }
}
