import CoreText
import SentinalKit
import SwiftUI

#if canImport(AppKit)
import AppKit
private typealias PlatformColor = NSColor
#else
import UIKit
private typealias PlatformColor = UIColor
#endif

/// The Sentinal brand in SwiftUI, from `sentinal-brand-package/BRAND.md` and
/// `web/src/styles/tokens.css`: dark first, one blue accent per view, Archivo
/// for words, JetBrains Mono for labels and numbers, square corners, rules
/// instead of boxes, and state colours that always come with a label.
public enum Theme {
    // MARK: Colour

    public static let bg0 = dynamic(light: 0xF7F6F2, dark: 0x0A0A0A)
    public static let bg1 = dynamic(light: 0xEFEEE9, dark: 0x111111)
    public static let bg2 = dynamic(light: 0xE4E3DD, dark: 0x1C1C1C)
    public static let text1 = dynamic(light: 0x0A0A0A, dark: 0xF2F2F0)
    public static let text2 = dynamic(light: 0x4A4A46, dark: 0xA6A6A2)
    public static let text3 = dynamic(light: 0x5E5E5A, dark: 0x8A8A86)
    public static let line = dynamic(light: 0xD9D8D2, dark: 0x262626)
    public static let lineStrong = dynamic(light: 0x8A8984, dark: 0x6B6B67)
    /// The one accent: fills (buttons, the mark's dot).
    public static let accent = dynamic(light: 0x2A44E0, dark: 0x3D5AFE)
    /// The accent for text on a surface.
    public static let accentText = dynamic(light: 0x2A44E0, dark: 0x8C9EFF)
    /// Labels on state fills and on the accent.
    public static let ink = Color(hex: 0x0A0A0A)

    /// A state drawn on a surface: dots, bars, text.
    public static func color(_ state: SessionState) -> Color {
        switch state {
        case .created: return dynamic(light: 0x5B45C9, dark: 0xB9A8FF)
        case .idle: return dynamic(light: 0x5E5E5A, dark: 0x9C9C98)
        case .running: return dynamic(light: 0x0A7030, dark: 0x29D35F)
        case .waiting: return dynamic(light: 0x7D5B00, dark: 0xFFD000)
        case .stalled: return dynamic(light: 0x9A4B00, dark: 0xFF8A00)
        case .completed: return dynamic(light: 0x0A6680, dark: 0x36C5E8)
        case .failed: return dynamic(light: 0xC4210F, dark: 0xFF3B2F)
        case .interrupted: return dynamic(light: 0xB01F6A, dark: 0xFF5CA8)
        case .disconnected, .unknown: return dynamic(light: 0x62625E, dark: 0x8A8A86)
        }
    }

    /// A state's solid tag fill (the same in both themes); its label is `ink`.
    public static func fill(_ state: SessionState) -> Color {
        switch state {
        case .created: return Color(hex: 0xB9A8FF)
        case .idle: return Color(hex: 0x9C9C98)
        case .running: return Color(hex: 0x29D35F)
        case .waiting: return Color(hex: 0xFFD000)
        case .stalled: return Color(hex: 0xFF8A00)
        case .completed: return Color(hex: 0x36C5E8)
        case .failed: return Color(hex: 0xFF3B2F)
        case .interrupted: return Color(hex: 0xFF5CA8)
        case .disconnected, .unknown: return .clear
        }
    }

    /// A run's state, as the Session state it looks like.
    public static func state(_ tone: RunGroup.Tone) -> SessionState {
        switch tone {
        case .failed: return .failed
        case .waiting: return .waiting
        case .running: return .running
        case .done: return .completed
        }
    }

    public static func color(_ tone: RunGroup.Tone) -> Color { color(state(tone)) }

    // MARK: Type

    /// Archivo, 400–800. Display sizes are 800 with tight tracking.
    public static func ui(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        registerFonts()
        let name: String
        switch weight {
        case .heavy, .black: name = "Archivo-ExtraBold"
        case .bold, .semibold: name = "Archivo-Bold"
        default: name = "Archivo-Regular"
        }
        return .custom(name, size: size)
    }

    /// JetBrains Mono: commands, paths, numbers, labels and meta lines.
    public static func mono(_ size: CGFloat, bold: Bool = false) -> Font {
        registerFonts()
        return .custom(bold ? "JetBrainsMono-Bold" : "JetBrainsMono-Regular", size: size).monospacedDigit()
    }

    /// Registers the bundled fonts once per process.
    public static func registerFonts() { _ = fontsRegistered }

    private static let fontsRegistered: Bool = {
        guard let folder = Bundle.module.url(forResource: "Fonts", withExtension: nil),
              let files = try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
        else { return false }
        for file in files where file.pathExtension == "ttf" {
            CTFontManagerRegisterFontsForURL(file as CFURL, .process, nil)
        }
        return true
    }()

    private static func dynamic(light: UInt32, dark: UInt32) -> Color {
        #if canImport(AppKit)
        let color = NSColor(name: nil) { appearance in
            let isDark = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            return PlatformColor(hex: isDark ? dark : light)
        }
        #else
        let color = UIColor { traits in PlatformColor(hex: traits.userInterfaceStyle == .dark ? dark : light) }
        #endif
        return Color(color)
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255)
    }
}

extension PlatformColor {
    fileprivate convenience init(hex: UInt32) {
        self.init(
            red: CGFloat((hex >> 16) & 0xFF) / 255,
            green: CGFloat((hex >> 8) & 0xFF) / 255,
            blue: CGFloat(hex & 0xFF) / 255,
            alpha: 1)
    }
}

/// "1h31m", "4m", "45s": the brand's fixed duration units, for meta lines.
func compactDuration(_ secs: Int) -> String {
    shortDuration(secs).replacingOccurrences(of: " ", with: "")
}

/// "1 h 4 m" since a Unix-millisecond timestamp.
func elapsedText(since start: Timestamp, now: Date) -> String {
    let secs = Int(now.timeIntervalSince1970 - Double(start) / 1000)
    return shortDuration(max(0, secs))
}

/// The brand's fixed units in any phrase: "3 h 25 m left" → "3h25m left",
/// "about 40 m left" → "about 40m left".
public func compactUnits(_ text: String) -> String {
    text.replacing(/(\d+) ([hms])\b/) { "\($0.1)\($0.2)" }
        .replacing(/(\d+h) (\d+m)/) { "\($0.1)\($0.2)" }
}
