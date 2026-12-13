// Three taps on the `/.` on the Overview: the logo cuts itself in, then the
// small print — project, version, build, and where this app is connected.
// One tap does nothing. Light or dark with the app's Appearance; any tap closes it.
// With Reduce Motion it fades straight to the last frame.

import SwiftUI
import UIKit

struct AboutSplash: View {
    /// The three small lines at the bottom.
    let lines: [String]
    let close: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.colorScheme) private var scheme
    @State private var start = Date()
    @State private var shown = false

    var body: some View {
        TimelineView(.animation(paused: reduceMotion)) { timeline in
            let t = reduceMotion ? 10 : timeline.date.timeIntervalSince(start)
            Canvas { context, size in
                CutAnimation.draw(&context, size: size, t: t, lines: lines, dark: scheme == .dark)
            }
        }
        .background(CutAnimation.Ink(dark: scheme == .dark).ground)
        .ignoresSafeArea()
        .opacity(reduceMotion && !shown ? 0 : 1)
        .contentShape(Rectangle())
        .onTapGesture(perform: close)
        .statusBarHidden()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel((["Sentinal Research"] + lines).joined(separator: ". "))
        .accessibilityAddTraits(.isButton)
        .accessibilityHint("Closes")
        .task {
            start = Date()
            if reduceMotion {
                withAnimation(.easeOut(duration: 0.4)) { shown = true }
                return
            }
            // A quiet tick as the slash lands and as the dot sets.
            try? await Task.sleep(for: .milliseconds(450))
            UIImpactFeedbackGenerator(style: .soft).impactOccurred(intensity: 0.6)
            try? await Task.sleep(for: .milliseconds(950))
            UIImpactFeedbackGenerator(style: .rigid).impactOccurred(intensity: 0.7)
        }
    }

    /// "Project Sentinal by Sentinal Research", "Version 0.1 (1) · Build bdd8fd1 · 13 Dec 2026",
    /// "127.0.0.1 · iPhone · iOS 26.2".
    static func lines(control: String?) -> [String] {
        let info = Bundle.main.infoDictionary ?? [:]
        // Written by the "Stamp build info" build step.
        let stamp = Bundle.main.url(forResource: "BuildInfo", withExtension: "plist")
            .flatMap { NSDictionary(contentsOf: $0) as? [String: Any] } ?? [:]
        let version = info["CFBundleShortVersionString"] as? String ?? "—"
        let build = info["CFBundleVersion"] as? String ?? "—"
        var second = "Version \(version) (\(build))"
        if let commit = stamp["SentinalCommit"] as? String, !commit.isEmpty { second += " · Build \(commit)" }
        if let date = stamp["SentinalBuildDate"] as? String, !date.isEmpty { second += " · \(date)" }
        let device = UIDevice.current
        let place = control.flatMap { $0.isEmpty ? nil : $0 } ?? "Demo"
        return ["Project Sentinal by Sentinal Research", second, "\(place) · \(device.model) · iOS \(device.systemVersion)"]
    }
}

/// The Cut: the slash draws itself in place, a faint hairline at its angle sweeps right and
/// reveals the name, the blue dot sets as the full stop, then the small print fades up.
enum CutAnimation {
    /// The app's colours (Theme.swift), for the appearance the app is in.
    struct Ink {
        let dark: Bool
        private func c(_ d: UInt32, _ l: UInt32) -> Color {
            let v = dark ? d : l
            return Color(red: Double((v >> 16) & 0xFF) / 255, green: Double((v >> 8) & 0xFF) / 255, blue: Double(v & 0xFF) / 255)
        }
        var ground: Color { c(0x0A0A0A, 0xF7F6F2) }
        var ink: Color { c(0xF2F2F0, 0x0A0A0A) }
        var grey: Color { c(0xA6A6A2, 0x4A4A46) }
        var quiet: Color { c(0x8A8A86, 0x5E5E5A) }
        var faint: Color { c(0x5E5E5A, 0x8A8984) }
        var rule: Color { c(0x262626, 0xD9D8D2) }
        var blue: Color { c(0x3D5AFE, 0x2A44E0) }
    }

    private static func clamp(_ x: Double) -> Double { min(1, max(0, x)) }
    private static func out4(_ x: Double) -> Double { 1 - pow(1 - clamp(x), 4) }
    private static func out5(_ x: Double) -> Double { 1 - pow(1 - clamp(x), 5) }
    private static func inOut4(_ x: Double) -> Double {
        let x = clamp(x)
        return x < 0.5 ? 8 * pow(x, 4) : 1 - pow(-2 * x + 2, 4) / 2
    }
    private static func back(_ x: Double) -> Double {
        let x = clamp(x), a = 1.3, b = a + 1
        return 1 + b * pow(x - 1, 3) + a * pow(x - 1, 2)
    }
    private static func mix(_ a: Double, _ b: Double, _ k: Double) -> Double { a + (b - a) * k }

    static func draw(_ ctx: inout GraphicsContext, size: CGSize, t: Double, lines: [String], dark: Bool) {
        let palette = Ink(dark: dark)
        let ink = palette.ink, grey = palette.grey, quiet = palette.quiet, faint = palette.faint, rule = palette.rule, blue = palette.blue
        let s = min(size.width / 250, 1.6)
        let u = 1.15 * s, fontSize = 19 * s, gap = 9 * s
        let baseline = size.height * 0.47

        let first = ctx.resolve(Text("Sentinal").font(.system(size: fontSize, weight: .heavy)).tracking(-0.2).foregroundStyle(ink))
        let space = ctx.resolve(Text(" ").font(.system(size: fontSize, weight: .heavy)))
        let second = ctx.resolve(Text("Research").font(.system(size: fontSize, weight: .regular)).tracking(-0.2).foregroundStyle(grey))
        let big = CGSize(width: 1000, height: 1000)
        let w1 = first.measure(in: big).width, ws = space.measure(in: big).width, w2 = second.measure(in: big).width
        let markWidth = 21.4 * u
        let left = (size.width - (markWidth + gap + w1 + ws + w2)) / 2
        let textX = left + markWidth + gap
        let end = textX + w1 + ws + w2
        func point(_ ux: Double, _ uy: Double) -> CGPoint { CGPoint(x: left + ux * u, y: baseline + 2 * s - (22 - uy) * u) }

        let a = point(5, 22), b = point(13.5, 2)
        let length = hypot(b.x - a.x, b.y - a.y)
        let dx = (b.x - a.x) / length, dy = (b.y - a.y) / length
        let mid = CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2)

        // The name, behind a cut that moves right along the slash's angle.
        let t0 = 0.55
        let cutX = mix(mid.x, end + 14 * s, out4((t - t0) / 0.8))
        if t > t0 {
            var reveal = ctx
            var edge = Path()
            edge.move(to: CGPoint(x: cutX - dx * 900, y: mid.y - dy * 900))
            edge.addLine(to: CGPoint(x: cutX + dx * 900, y: mid.y + dy * 900))
            edge.addLine(to: CGPoint(x: -2000, y: mid.y + dy * 900))
            edge.addLine(to: CGPoint(x: -2000, y: mid.y - dy * 900))
            edge.closeSubpath()
            reveal.clip(to: edge)
            reveal.clip(to: Path(CGRect(x: mid.x + 2 * s, y: 0, width: size.width, height: size.height)))
            let shift = mix(-6 * s, 0, out5(t - t0))
            func place(_ text: GraphicsContext.ResolvedText, _ x: Double) {
                let top = baseline - text.firstBaseline(in: big)
                reveal.draw(text, at: CGPoint(x: x + shift, y: top), anchor: .topLeading)
            }
            place(first, textX)
            place(second, textX + w1 + ws)

            if t < 1.6 {
                var hair = Path()
                let h = length * 0.55
                hair.move(to: CGPoint(x: cutX - dx * h, y: mid.y - dy * h))
                hair.addLine(to: CGPoint(x: cutX + dx * h, y: mid.y + dy * h))
                ctx.stroke(hair, with: .color(ink.opacity(0.35 * (1 - clamp((t - 1.1) / 0.4)))), lineWidth: 0.75)
            }
        }

        // The slash draws itself in place, bottom to top.
        let k = out4((t - 0.1) / 0.42)
        if k > 0 {
            var slash = Path()
            let over = 1.9 * s
            slash.move(to: CGPoint(x: a.x - dx * over, y: a.y - dy * over))
            slash.addLine(to: CGPoint(x: mix(a.x, b.x + dx * over, k), y: mix(a.y, b.y + dy * over, k)))
            ctx.stroke(slash, with: .color(ink.opacity(clamp((t - 0.1) / 0.15))), style: StrokeStyle(lineWidth: 3.4 * u, lineCap: .butt))
        }

        // The full stop.
        if t > 1.35 {
            let r = 3.4 * u * back((t - 1.35) / 0.3), c = point(18, 18.5)
            ctx.fill(Path(ellipseIn: CGRect(x: c.x - r, y: c.y - r, width: 2 * r, height: 2 * r)),
                     with: .color(blue.opacity(clamp((t - 1.35) / 0.12))))
        }

        // The small print, low on the screen.
        let bottom = size.height - 44
        if t > 1.85 {
            let w = 28 * inOut4((t - 1.85) / 0.5)
            ctx.fill(Path(CGRect(x: size.width / 2 - w / 2, y: bottom - 62, width: w, height: 1)), with: .color(rule))
        }
        let styles: [(Font, Color, Double)] = [
            (.system(size: 11, weight: .medium), quiet, 1.9),
            (.system(size: 10, design: .monospaced), faint, 2.15),
            (.system(size: 10, design: .monospaced), faint, 2.35),
        ]
        for (i, line) in lines.prefix(3).enumerated() {
            let (font, color, at) = styles[i]
            let alpha = out4((t - at) / 0.6)
            guard alpha > 0 else { continue }
            let text = ctx.resolve(Text(line).font(font).tracking(i == 0 ? 0.2 : 0).foregroundStyle(color))
            var faded = ctx
            faded.opacity = alpha
            faded.draw(text, at: CGPoint(x: size.width / 2, y: bottom - 40 + Double(i) * 17 + (1 - alpha) * 4), anchor: .center)
        }
    }
}
