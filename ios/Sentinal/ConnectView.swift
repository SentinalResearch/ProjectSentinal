// First run: the control's Tailnet address and the owner password, once.
// The password is sent to the control over HTTPS and never stored; the
// control's sign-in token goes to the Keychain (design §2.2, option A).

import SwiftUI
import SentinalKit

struct ConnectView: View {
    @Environment(AppStore.self) private var store
    @State private var address = UserDefaults.standard.string(forKey: "lastControl") ?? ""
    @State private var password = ""
    @State private var error: String?
    @State private var working = false
    @FocusState private var focus: Field?

    enum Field { case address, password }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 40) {
                VStack(alignment: .leading, spacing: 20) {
                    Mark(size: 36)
                    Text("Connect to\nyour control.").font(.heading(44)).tracking(-1.4)
                    Text("Your control is the Machine that runs the Sentinal web app. Tailscale must be on.")
                        .font(.subheadline).foregroundStyle(Theme.text2)
                }

                VStack(alignment: .leading, spacing: 0) {
                    SectionHead(title: "Control")
                    field("Address", text: $address, prompt: "mac-mini.tail1a2b.ts.net", field: .address)
                    SecureField("Password", text: $password, prompt: Text("Owner password").foregroundStyle(Theme.text3))
                        .textContentType(.password)
                        .focused($focus, equals: .password)
                        .submitLabel(.go)
                        .onSubmit(signIn)
                        .frame(minHeight: 56)
                        .overlay(alignment: .bottom) { Rectangle().fill(Theme.hairline).frame(height: 1) }
                        .accessibilityLabel("Owner password")
                    if let error {
                        Text(error).font(.footnote).foregroundStyle(Theme.color(.failed)).padding(.top, 12)
                            .accessibilityAddTraits(.updatesFrequently)
                    }
                }

                VStack(spacing: 16) {
                    Button(action: signIn) {
                        if working { ProgressView().tint(Theme.inverse) } else { Text("Sign in") }
                    }
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(working || address.isEmpty || password.isEmpty)
                    Button("Look around with demo data") { store.useDemo() }
                        .font(.subheadline).foregroundStyle(Theme.text2)
                        .frame(minHeight: 44)
                }
                Text("The password is sent once, over HTTPS, and never kept. The sign-in lives in this iPhone's Keychain and lasts 30 days from its last use (24 hours with an older control).")
                    .font(.footnote).foregroundStyle(Theme.text3)
            }
            .padding(.horizontal, Theme.margin)
            .padding(.top, 48)
            .padding(.bottom, 40)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(Theme.ground)
        .onAppear { focus = address.isEmpty ? .address : .password }
    }

    private func field(_ label: String, text: Binding<String>, prompt: String, field: Field) -> some View {
        TextField(label, text: text, prompt: Text(prompt).foregroundStyle(Theme.text3))
            .keyboardType(.URL)
            .textContentType(.URL)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
            .font(.mono(16))
            .focused($focus, equals: field)
            .submitLabel(.next)
            .onSubmit { focus = .password }
            .frame(minHeight: 56)
            .overlay(alignment: .bottom) { Rectangle().fill(Theme.hairline).frame(height: 1) }
            .accessibilityLabel("Control address")
    }

    private func signIn() {
        guard !working, !address.isEmpty, !password.isEmpty else { return }
        working = true
        error = nil
        Task {
            do {
                try await store.signIn(address: address, password: password)
                password = ""
            } catch {
                self.error = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
            }
            working = false
        }
    }
}
