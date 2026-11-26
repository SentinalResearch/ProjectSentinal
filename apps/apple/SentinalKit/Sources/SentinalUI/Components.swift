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

/// Mark + "Sentinal", as the island and the brand lockup show it.
public struct SentinalLockup: View {
    var size: CGFloat = 15

    public init(size: CGFloat = 15) { self.size = size }

    public var body: some View {
        HStack(spacing: size * 0.5) {
            SentinalMark(size: size * 1.2)
            Text("Sentinal").font(Theme.ui(size, .bold)).foregroundStyle(Theme.text1)
        }
    }
}

/// A thin circle in the state's colour with the state's own glyph inside, as
/// the web's `StateIcon`: state is never colour alone.
public struct StateIcon: View {
    let state: SessionState
    var size: CGFloat = 22

    public init(state: SessionState, size: CGFloat = 22) {
        self.state = state
        self.size = size
    }

    public var body: some View {
        Canvas { context, canvas in
            let unit = canvas.width / 24
            let color = GraphicsContext.Shading.color(Theme.color(state))
            let stroke = StrokeStyle(lineWidth: 1.5 * unit, lineCap: .round, lineJoin: .round,
                                     dash: state == .disconnected ? [3 * unit, 3 * unit] : [])
            let ring = Path(ellipseIn: CGRect(x: 3 * unit, y: 3 * unit, width: 18 * unit, height: 18 * unit))
            context.stroke(ring, with: color, style: stroke)
            if state == .running {
                context.fill(Path(ellipseIn: CGRect(x: 8.5 * unit, y: 8.5 * unit, width: 7 * unit, height: 7 * unit)), with: color)
            } else {
                context.stroke(glyph(unit), with: color, style: StrokeStyle(lineWidth: 1.5 * unit, lineCap: .round, lineJoin: .round))
            }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    /// The glyph paths from `web/src/components/StateIcon.tsx`.
    private func glyph(_ u: CGFloat) -> Path {
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: x * u, y: y * u) }
        var path = Path()
        switch state {
        case .created:
            path.move(to: p(12, 8)); path.addLine(to: p(12, 16))
            path.move(to: p(8, 12)); path.addLine(to: p(16, 12))
        case .idle:
            path.move(to: p(8, 12)); path.addLine(to: p(16, 12))
        case .waiting:
            path.move(to: p(9.5, 9.5))
            path.addArc(center: p(12, 9.5), radius: 2.5 * u, startAngle: .degrees(180), endAngle: .degrees(60), clockwise: false)
            path.addQuadCurve(to: p(12, 13.3), control: p(12, 12.2))
            path.addLine(to: p(12, 13.7))
            path.move(to: p(12, 17)); path.addLine(to: p(12, 17.3))
        case .stalled:
            path.move(to: p(10, 9)); path.addLine(to: p(10, 15))
            path.move(to: p(14, 9)); path.addLine(to: p(14, 15))
        case .completed:
            path.move(to: p(8, 12.5)); path.addLine(to: p(10.5, 15)); path.addLine(to: p(16, 9.5))
        case .failed:
            path.move(to: p(9, 9)); path.addLine(to: p(15, 15))
            path.move(to: p(15, 9)); path.addLine(to: p(9, 15))
        case .interrupted:
            path.addRect(CGRect(x: 9.5 * u, y: 9.5 * u, width: 5 * u, height: 5 * u))
        case .running, .disconnected, .unknown:
            break
        }
        return path
    }
}

/// The state as an icon and a coloured word: "◉ RUNNING".
struct StateLabel: View {
    let state: SessionState
    var text: String?

    var body: some View {
        HStack(spacing: 5) {
            StateIcon(state: state, size: 15)
            Text((text ?? stateWord(state)).uppercased())
                .font(Theme.ui(11.5, .bold))
                .tracking(0.6)
                .foregroundStyle(Theme.color(state))
        }
        .fixedSize()
    }
}

/// A small outlined badge: "UI · FULL", "Claude Code".
struct OutlineBadge: View {
    let text: String
    var color: Color = Theme.text2

    var body: some View {
        Text(text)
            .font(Theme.mono(10.5, bold: true))
            .foregroundStyle(color)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .overlay(RoundedRectangle(cornerRadius: 4).stroke(color.opacity(0.6), lineWidth: 1))
            .fixedSize()
    }
}

/// A small mono label in capitals: "LOSS", "HEALTH".
struct Overline: View {
    let text: String
    var color: Color = Theme.text3

    init(_ text: String, color: Color = Theme.text3) {
        self.text = text
        self.color = color
    }

    var body: some View {
        Text(text.uppercased())
            .font(Theme.mono(10.5, bold: true))
            .tracking(0.8)
            .foregroundStyle(color)
    }
}

/// A section head as the web's dashboard draws it: a title on a 1 px rule.
struct SectionHead<Trailing: View>: View {
    let title: String
    @ViewBuilder var trailing: Trailing

    var body: some View {
        VStack(spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                Text(title).font(Theme.ui(15, .bold)).foregroundStyle(Theme.text1)
                Spacer()
                trailing
            }
            Rectangle().fill(Theme.lineStrong.opacity(0.7)).frame(height: 1)
        }
    }
}

extension SectionHead where Trailing == EmptyView {
    init(title: String) {
        self.init(title: title) { EmptyView() }
    }
}

/// A 1 px row divider.
struct RowRule: View {
    var body: some View { Rectangle().fill(Theme.line).frame(height: 1) }
}

/// A thin progress bar on a line-coloured track, blue by default.
struct Bar: View {
    let percent: Int
    var color: Color = Theme.accent
    var height: CGFloat = 3

    var body: some View {
        GeometryReader { geometry in
            ZStack(alignment: .leading) {
                Capsule().fill(Theme.line)
                Capsule().fill(color)
                    .frame(width: geometry.size.width * CGFloat(min(max(percent, 0), 100)) / 100)
            }
        }
        .frame(height: height)
        .accessibilityLabel("\(percent) percent")
    }
}

/// A label and value row, as the web's Health list: label left, value right.
struct FactRow<Value: View>: View {
    let key: String
    @ViewBuilder var value: Value

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text(key).font(Theme.ui(13.5)).foregroundStyle(Theme.text2)
                Spacer(minLength: 16)
                value.font(Theme.ui(13.5)).foregroundStyle(Theme.text1).multilineTextAlignment(.trailing)
            }
            .padding(.vertical, 10)
            RowRule()
        }
    }
}

/// A pill button: the accent fill for the one primary action, a quiet chip
/// otherwise.
struct PillButtonStyle: ButtonStyle {
    var primary = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(Theme.ui(12.5, .bold))
            .foregroundStyle(primary ? Color.white : Theme.text1)
            .padding(.horizontal, 13)
            .padding(.vertical, 7)
            .background(Capsule().fill(primary ? Theme.accent : Theme.chip))
            .opacity(configuration.isPressed ? 0.75 : 1)
    }
}

/// A text field as the web's sign-in draws it: a 1 px line, no fill.
struct SquareField: ViewModifier {
    func body(content: Content) -> some View {
        content
            .textFieldStyle(.plain)
            .font(Theme.mono(13))
            .foregroundStyle(Theme.text1)
            .padding(.horizontal, 12)
            .padding(.vertical, 10)
            .background(Theme.bg0.opacity(0.6))
            .overlay(Rectangle().stroke(Theme.lineStrong.opacity(0.8), lineWidth: 1))
    }
}

extension View {
    /// A glass panel: translucent fill, a soft 1 px edge, rounded corners.
    func glassPanel(radius: CGFloat = 18, padding: CGFloat = 16) -> some View {
        self.padding(padding)
            .background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(Theme.glassPanel))
            .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(Theme.glassEdgeSoft, lineWidth: 1))
    }

    /// An attention card, tinted with its state rather than blurred.
    func tinted(_ color: Color, radius: CGFloat = 18) -> some View {
        self.padding(16)
            .background(RoundedRectangle(cornerRadius: radius, style: .continuous).fill(color.opacity(0.07)))
            .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(color.opacity(0.35), lineWidth: 1))
    }

    /// The app's ground: near-black with at most two soft glows, as the
    /// glass spec allows (blue ≤ .16 alpha).
    public func sentinalGround() -> some View {
        background {
            GeometryReader { geometry in
                ZStack {
                    Theme.bgApp
                    RadialGradient(colors: [Theme.glow.opacity(0.16), .clear], center: .topLeading,
                                   startRadius: 0, endRadius: max(geometry.size.width, 600) * 0.6)
                    RadialGradient(colors: [Theme.glow.opacity(0.06), .clear], center: .bottomTrailing,
                                   startRadius: 0, endRadius: max(geometry.size.width, 600) * 0.5)
                }
            }
            .ignoresSafeArea()
        }
    }

    /// The faint dot grid behind the sign-in screen, as the web's setup page.
    func dotGrid() -> some View {
        background {
            Canvas { context, size in
                let step: CGFloat = 22
                var y: CGFloat = 11
                while y < size.height {
                    var x: CGFloat = 11
                    while x < size.width {
                        context.fill(Path(ellipseIn: CGRect(x: x, y: y, width: 1.4, height: 1.4)), with: .color(Theme.text3.opacity(0.18)))
                        x += step
                    }
                    y += step
                }
            }
            .ignoresSafeArea()
        }
    }
}
