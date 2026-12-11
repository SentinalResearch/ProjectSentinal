import SentinalKit
import SwiftUI

/// The Machine: live resources (pushed `MACHINE_METRICS`), hardware, and
/// what the daemon says about itself (`GET_MACHINE_DETAILS`), as the web's
/// Machine panel.
struct MachineView: View {
    let model: AppModel
    var topInset: CGFloat = 76
    @State private var details: MachineDetails?
    @State private var error: String?

    var body: some View {
        PageFrame(topInset: topInset) {
            let machine = model.store.machine
            PageTitle(title: machine?.name ?? "Machine", crumb: "Machine",
                      line: model.store.connection == .connected ? "Online" : "Offline")
            if let metrics = model.store.metrics {
                HStack(alignment: .top, spacing: 14) {
                    Meter(label: "CPU", value: "\(Int(metrics.cpuPercent.rounded())) %", percent: metrics.cpuPercent,
                          note: machine?.cpuCores.map { "\($0) cores" } ?? "")
                    Meter(label: "RAM", value: bytesText(metrics.ramUsedBytes),
                          percent: Double(metrics.ramUsedBytes) / Double(max(metrics.ramTotalBytes, 1)) * 100,
                          note: "of \(bytesText(metrics.ramTotalBytes))")
                    ForEach(metrics.gpus, id: \.index) { gpu in
                        Meter(label: metrics.gpus.count > 1 ? "GPU \(gpu.index)" : "GPU",
                              value: "\(Int(gpu.utilPercent.rounded())) %", percent: gpu.utilPercent,
                              note: "\(bytesText(gpu.vramUsedBytes)) of \(bytesText(gpu.vramTotalBytes))"
                                + (gpu.tempC.map { String(format: " · %.0f °C", $0) } ?? ""))
                    }
                }
                Text("Updated \(agoText(metrics.at)).").font(Theme.ui(12)).foregroundStyle(Theme.text3)
            }
            VStack(alignment: .leading, spacing: 0) {
                Overline("Hardware").padding(.bottom, 4)
                if let cpu = machine?.cpu { FactRow(key: "CPU") { Text(cpu) } }
                if let ram = machine?.ramBytes { FactRow(key: "Memory") { Text(bytesText(ram)) } }
                ForEach(machine?.gpus ?? [], id: \.name) { gpu in
                    FactRow(key: "GPU") { Text([gpu.name, gpu.vramBytes.map(bytesText)].compactMap { $0 }.joined(separator: " · ")) }
                }
                if let os = machine?.os { FactRow(key: "System") { Text(osName(os)) } }
            }
            VStack(alignment: .leading, spacing: 0) {
                Overline("Daemon").padding(.bottom, 4)
                if let details {
                    FactRow(key: "Host name") { Text(details.hostname).font(Theme.mono(12.5)) }
                    if let os = details.osVersion { FactRow(key: "OS") { Text(os) } }
                    if let kernel = details.kernelVersion { FactRow(key: "Kernel") { Text(kernel).font(Theme.mono(12.5)) } }
                    FactRow(key: "Sentinal") { Text(details.daemonVersion).font(Theme.mono(12.5)) }
                    FactRow(key: "Address") { Text(details.bind).font(Theme.mono(12.5)) }
                    FactRow(key: "Running since") { Text("\(clockText(details.startedAt)) · \(agoText(details.startedAt))") }
                } else if let error {
                    Text(error).font(Theme.ui(13)).foregroundStyle(Theme.color(SessionState.failed)).padding(.vertical, 10)
                } else {
                    ProgressView().controlSize(.small).padding(.vertical, 10)
                }
            }
        }
        .task {
            do {
                if case .machineDetails(let found) = try await model.request(.getMachineDetails) { details = found }
            } catch {
                self.error = error.localizedDescription
            }
        }
    }
}

/// "MACOS" → "macOS".
private func osName(_ raw: String) -> String {
    switch raw {
    case "MACOS": return "macOS"
    case "LINUX": return "Linux"
    case "WINDOWS": return "Windows"
    default: return raw.capitalized
    }
}

/// One resource: a mono label, the value, a bar and a note.
private struct Meter: View {
    let label: String
    let value: String
    let percent: Double
    let note: String

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Overline(label)
            Text(value).font(Theme.ui(26)).foregroundStyle(Theme.text1)
            Bar(percent: Int(percent.rounded()), color: percent >= 90 ? Theme.color(.waiting) : Theme.accent, height: 3)
            Text(note).font(Theme.ui(11.5)).foregroundStyle(Theme.text3).lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassPanel(radius: 14, padding: 14)
    }
}
