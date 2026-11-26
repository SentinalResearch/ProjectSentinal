import SentinalKit
import SwiftUI

/// The Sentinal product mark: a heavy slash and a blue dot (a live status
/// light), drawn from the brand SVG's 24×24 geometry.
public struct SentinalMark: View {
    var size: CGFloat = 24
    /// Draw the dot in the slash's colour, for one-colour uses (menu bar).
    var monochrome = false

    public init(size: CGFloat = 24, monochrome: Bool = false) {
        self.size = size
        self.monochrome = monochrome
    }

    public var body: some View {
        Canvas { context, canvas in
            let unit = canvas.width / 24
            var slash = Path()
            slash.move(to: CGPoint(x: 5 * unit, y: 22 * unit))
            slash.addLine(to: CGPoint(x: 13.5 * unit, y: 2 * unit))
            context.stroke(slash, with: .foreground, style: StrokeStyle(lineWidth: 3.4 * unit, lineCap: .square))
            let dot = Path(ellipseIn: CGRect(x: (18 - 3.4) * unit, y: (18.5 - 3.4) * unit, width: 6.8 * unit, height: 6.8 * unit))
            context.fill(dot, with: monochrome ? .foreground : .color(Theme.accent))
        }
        .foregroundStyle(Theme.text1)
        .frame(width: size, height: size)
        .accessibilityLabel("Sentinal")
    }
}

/// Mark + "Sentinal" in Archivo 800, left-aligned, as the brand's lockup.
public struct SentinalLockup: View {
    var size: CGFloat = 18

    public init(size: CGFloat = 18) { self.size = size }

    public var body: some View {
        HStack(spacing: size * 0.45) {
            SentinalMark(size: size * 1.2)
            Text("Sentinal").font(Theme.ui(size, .heavy)).tracking(-0.02 * size).foregroundStyle(Theme.text1)
        }
    }
}

/// A small mono label in capitals: "RUNS · 1", "SAMPLE MAC".
struct Overline: View {
    let text: String
    var color: Color = Theme.text3

    init(_ text: String, color: Color = Theme.text3) {
        self.text = text
        self.color = color
    }

    var body: some View {
        Text(text.uppercased())
            .font(Theme.mono(11))
            .tracking(0.6)
            .foregroundStyle(color)
    }
}

/// A Swiss section: a heavy top rule, an overline, then the content.
struct RuledSection<Content: View>: View {
    let title: String
    var detail: String?
    @ViewBuilder var content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Rectangle().fill(Theme.text1).frame(height: 2)
            HStack {
                Overline(title, color: Theme.text1)
                Spacer()
                if let detail { Overline(detail) }
            }
            .padding(.top, 8)
            .padding(.bottom, 12)
            content
        }
    }
}

/// A 1 px row divider.
struct RowRule: View {
    var body: some View { Rectangle().fill(Theme.line).frame(height: 1) }
}

/// A square state tag: a solid fill with a dark mono label. DISCONNECTED is
/// outlined, as the brand says.
struct StateTag: View {
    let state: SessionState
    var text: String?

    var body: some View {
        Text((text ?? stateWord(state)).uppercased())
            .font(Theme.mono(10, bold: true))
            .tracking(0.4)
            .foregroundStyle(state == .disconnected || state == .unknown ? Theme.color(state) : Theme.ink)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Theme.fill(state))
            .overlay {
                if state == .disconnected || state == .unknown {
                    Rectangle().stroke(Theme.color(state), lineWidth: 1)
                }
            }
            .fixedSize()
    }
}

/// A square state dot.
struct StateDot: View {
    let color: Color
    var size: CGFloat = 7

    var body: some View {
        Rectangle().fill(color).frame(width: size, height: size).accessibilityHidden(true)
    }
}

/// A square progress bar on a line-coloured track.
struct Bar: View {
    let percent: Int
    let color: Color
    var height: CGFloat = 3

    var body: some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Rectangle().fill(Theme.line)
                Rectangle().fill(color)
                    .frame(width: geometry.size.width * CGFloat(min(max(percent, 0), 100)) / 100)
            }
        }
        .frame(height: height)
        .accessibilityLabel("\(percent) percent")
    }
}

/// A key and value row: mono key on the left, the value on the right.
struct FactRow<Value: View>: View {
    let key: String
    @ViewBuilder var value: Value

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text(key.uppercased()).font(Theme.mono(11)).tracking(0.5).foregroundStyle(Theme.text3)
                Spacer(minLength: 16)
                value.font(Theme.ui(14)).foregroundStyle(Theme.text1).multilineTextAlignment(.trailing)
            }
            .padding(.vertical, 10)
            RowRule()
        }
    }
}

/// The primary button: a square accent fill with a white label.
struct AccentButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(Theme.ui(14, .bold))
            .foregroundStyle(.white)
            .padding(.horizontal, 18)
            .padding(.vertical, 10)
            .background(Theme.accent.opacity(configuration.isPressed ? 0.8 : 1))
    }
}

/// A quiet square button: a 1 px line around mono text.
struct LineButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(Theme.mono(12))
            .foregroundStyle(Theme.text1)
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .background(configuration.isPressed ? Theme.bg2 : Color.clear)
            .overlay(Rectangle().stroke(Theme.line, lineWidth: 1))
    }
}

/// A square text field on the surface colour.
struct SquareField: ViewModifier {
    func body(content: Content) -> some View {
        content
            .textFieldStyle(.plain)
            .font(Theme.mono(13))
            .foregroundStyle(Theme.text1)
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Theme.bg1)
            .overlay(Rectangle().stroke(Theme.line, lineWidth: 1))
    }
}

/// The app's ground: `bg0`, or the given surface.
extension View {
    public func sentinalGround(_ color: Color = Theme.bg0) -> some View {
        background(color.ignoresSafeArea())
    }
}
