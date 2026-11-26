import SentinalKit
import SwiftUI

/// Sign in to a daemon with its address and the owner password, use this
/// Mac's CLI token file, or look around with sample data. Laid out like the
/// website's opening: the mark, a mono overline, a large headline with one
/// blue phrase.
public struct SignInView: View {
    @Bindable var model: AppModel
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?

    public init(model: AppModel) { self.model = model }

    public var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 28) {
                VStack(alignment: .leading, spacing: 10) {
                    SentinalMark(size: 44)
                    Overline("sentinal")
                }
                (Text("Your terminals, ").foregroundStyle(Theme.text1)
                    + Text("watched").foregroundStyle(Theme.accentText)
                    + Text(" from anywhere.").foregroundStyle(Theme.text1))
                    .font(Theme.ui(40, .heavy))
                    .tracking(-1.8)
                    .fixedSize(horizontal: false, vertical: true)
                Text("Progress, health, questions and time left for every Session on your Machines.")
                    .font(Theme.ui(15))
                    .foregroundStyle(Theme.text2)
                    .fixedSize(horizontal: false, vertical: true)

                VStack(alignment: .leading, spacing: 8) {
                    Overline("Daemon address")
                    TextField("", text: $model.address, prompt: Text("http://100.64.0.2:7420").foregroundStyle(Theme.text3))
                        .textContentType(.URL)
                        #if os(iOS)
                        .keyboardType(.URL)
                        .textInputAutocapitalization(.never)
                        #endif
                        .autocorrectionDisabled()
                        .modifier(SquareField())
                    Overline("Owner password").padding(.top, 8)
                    SecureField("", text: $password)
                        .textContentType(.password)
                        .onSubmit { Task { await run { try await model.signIn(password: password) } } }
                        .modifier(SquareField())
                }

                if let error {
                    Text(error).font(Theme.mono(12)).foregroundStyle(Theme.color(SessionState.failed))
                        .fixedSize(horizontal: false, vertical: true)
                }

                HStack(spacing: 12) {
                    Button("Sign in") {
                        Task { await run { try await model.signIn(password: password) } }
                    }
                    .buttonStyle(AccentButtonStyle())
                    .disabled(busy || password.isEmpty)
                    .opacity(password.isEmpty ? 0.5 : 1)
                    if busy { ProgressView().controlSize(.small) }
                }
                VStack(alignment: .leading, spacing: 10) {
                    #if os(macOS)
                    Button("Use this Mac's Sentinal token") {
                        Task { await run { try await model.useTokenFile() } }
                    }
                    .buttonStyle(LineButtonStyle())
                    .disabled(busy)
                    #endif
                    Button("Look around with sample data") { model.startMock() }
                        .buttonStyle(LineButtonStyle())
                        .disabled(busy)
                }

                VStack(alignment: .leading, spacing: 0) {
                    RowRule()
                    Text("The password is sent once and never saved. The sign-in token is kept in the Keychain.")
                        .font(Theme.mono(11))
                        .foregroundStyle(Theme.text3)
                        .padding(.top, 10)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: 460, alignment: .leading)
            .padding(40)
            .frame(maxWidth: .infinity)
        }
        .sentinalGround()
    }

    private func run(_ action: () async throws -> Void) async {
        busy = true
        error = nil
        defer { busy = false }
        do {
            try await action()
            password = ""
        } catch {
            self.error = error.localizedDescription
        }
    }
}
