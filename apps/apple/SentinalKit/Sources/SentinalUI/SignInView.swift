import SentinalKit
import SwiftUI

/// Sign in to a daemon with its address and the owner password, use this
/// Mac's CLI token file, or look around with sample data.
public struct SignInView: View {
    @Bindable var model: AppModel
    @State private var password = ""
    @State private var busy = false
    @State private var error: String?

    public init(model: AppModel) { self.model = model }

    public var body: some View {
        VStack(spacing: 22) {
            VStack(spacing: 6) {
                Image(systemName: "dot.radiowaves.left.and.right")
                    .font(.system(size: 34, weight: .medium))
                    .foregroundStyle(.tint)
                Text("Sentinal").font(.largeTitle.weight(.semibold))
                Text("Your terminals, their progress, and what needs you.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
            }

            VStack(alignment: .leading, spacing: 10) {
                TextField("Daemon address", text: $model.address, prompt: Text("http://100.64.0.2:7420"))
                    .textContentType(.URL)
                    #if os(iOS)
                    .keyboardType(.URL)
                    .textInputAutocapitalization(.never)
                    #endif
                    .autocorrectionDisabled()
                SecureField("Owner password", text: $password)
                    .textContentType(.password)
                    .onSubmit { Task { await run { try await model.signIn(password: password) } } }
            }
            .textFieldStyle(.roundedBorder)
            .frame(maxWidth: 360)

            if let error {
                Text(error).font(.callout).foregroundStyle(.red).multilineTextAlignment(.center).frame(maxWidth: 360)
            }

            VStack(spacing: 10) {
                Button {
                    Task { await run { try await model.signIn(password: password) } }
                } label: {
                    Text("Sign in").frame(maxWidth: 240)
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
                .disabled(busy || password.isEmpty)
                #if os(macOS)
                Button("Use this Mac's Sentinal token") {
                    Task { await run { try await model.useTokenFile() } }
                }
                .disabled(busy)
                #endif
                Button("Look around with sample data") { model.startMock() }
                    .disabled(busy)
            }
            if busy { ProgressView().controlSize(.small) }

            Text("The password is sent once and never saved; the sign-in token is kept in the Keychain.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 360)
        }
        .padding(32)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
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
