import SentinalKit
import SwiftUI

/// Sign in to a daemon with its address and the owner password, use this
/// Mac's CLI token file, or look around with sample data. Laid out like the
/// web's first-run page: the mark, a mono prompt line and a heavy headline
/// with a blue block cursor on the left; the form on the right.
public struct SignInView: View {
    @Bindable var model: AppModel
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?

    public init(model: AppModel) { self.model = model }

    public var body: some View {
        GeometryReader { geometry in
            let wide = geometry.size.width >= 760
            ScrollView {
                Group {
                    if wide {
                        HStack(alignment: .center, spacing: 0) {
                            intro.frame(maxWidth: .infinity, alignment: .leading).padding(.trailing, 40)
                            Rectangle().fill(Theme.line).frame(width: 1, height: 300)
                            form.frame(width: 300).padding(.leading, 40)
                        }
                        .frame(maxWidth: 820)
                    } else {
                        VStack(alignment: .leading, spacing: 36) { intro; form }
                    }
                }
                .padding(.horizontal, wide ? 48 : 22)
                .padding(.vertical, 60)
                .frame(maxWidth: .infinity, minHeight: geometry.size.height)
            }
        }
        .dotGrid()
        .sentinalGround()
    }

    private var intro: some View {
        VStack(alignment: .leading, spacing: 18) {
            SentinalMark(size: 52)
            Text("> sign in").font(Theme.mono(12.5)).foregroundStyle(Theme.accentText)
            HStack(alignment: .lastTextBaseline, spacing: 4) {
                Text("Sign in to\nyour Machines")
                    .font(Theme.ui(38, .heavy))
                    .tracking(-1.2)
                    .lineSpacing(-4)
                    .foregroundStyle(Theme.text1)
                    .fixedSize(horizontal: false, vertical: true)
                Rectangle().fill(Theme.accent).frame(width: 14, height: 34)
            }
            Text("Progress, health, questions and time left for every Session.")
                .font(Theme.ui(14)).foregroundStyle(Theme.text2)
                .fixedSize(horizontal: false, vertical: true)
        }
    }

    private var form: some View {
        VStack(alignment: .leading, spacing: 14) {
            VStack(alignment: .leading, spacing: 7) {
                Text("Daemon address").font(Theme.ui(12.5, .bold)).foregroundStyle(Theme.text1)
                TextField("", text: $model.address, prompt: Text("http://100.64.0.2:7420").foregroundStyle(Theme.text3))
                    .textContentType(.URL)
                    #if os(iOS)
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                    .modifier(SquareField())
            }
            VStack(alignment: .leading, spacing: 7) {
                Text("Owner password").font(Theme.ui(12.5, .bold)).foregroundStyle(Theme.text1)
                SecureField("", text: $password)
                    .textContentType(.password)
                    .onSubmit { Task { await run { try await model.signIn(password: password) } } }
                    .modifier(SquareField())
            }
            if let error {
                Text(error).font(Theme.ui(12.5)).foregroundStyle(Theme.color(SessionState.failed))
                    .fixedSize(horizontal: false, vertical: true)
            }
            Button {
                Task { await run { try await model.signIn(password: password) } }
            } label: {
                HStack {
                    Spacer()
                    if busy { ProgressView().controlSize(.small) }
                    Text("Sign in").font(Theme.ui(13.5, .bold))
                    Spacer()
                }
                .foregroundStyle(password.isEmpty ? Theme.text3 : .white)
                .padding(.vertical, 11)
                .background(password.isEmpty ? Theme.chip : Theme.accent)
            }
            .buttonStyle(.plain)
            .disabled(busy || password.isEmpty)

            HStack(spacing: 8) {
                #if os(macOS)
                Button("Use this Mac's token") { Task { await run { try await model.useTokenFile() } } }
                    .buttonStyle(PillButtonStyle())
                    .disabled(busy)
                #endif
                Button("Sample data") { model.startMock() }
                    .buttonStyle(PillButtonStyle())
                    .disabled(busy)
            }
            .padding(.top, 4)

            Text("The password is sent once and never saved. The sign-in token stays in the Keychain.")
                .font(Theme.ui(11.5)).foregroundStyle(Theme.text3)
                .fixedSize(horizontal: false, vertical: true)
        }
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
