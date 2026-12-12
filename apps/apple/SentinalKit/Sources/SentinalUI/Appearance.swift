import SwiftUI

/// Dark is the brand's default; the owner can pick light or follow the system.
public enum AppearanceChoice: String, CaseIterable, Identifiable, Sendable {
    case dark, light, system

    public static let storageKey = "appearance"

    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .dark: return "Dark"
        case .light: return "Light"
        case .system: return "Match system"
        }
    }

    public var colorScheme: ColorScheme? {
        switch self {
        case .dark: return .dark
        case .light: return .light
        case .system: return nil
        }
    }
}

extension View {
    /// Applies the owner's appearance choice (dark unless they chose otherwise).
    public func sentinalAppearance(_ raw: String) -> some View {
        preferredColorScheme((AppearanceChoice(rawValue: raw) ?? .dark).colorScheme)
            .tint(Theme.accent)
    }
}
