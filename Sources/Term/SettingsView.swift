import ServiceManagement
import SwiftUI

struct SettingsView: View {
    @State private var opacity = Preferences.opacity
    @State private var loginStatus = SMAppService.mainApp.status
    @State private var loginError: String?
    let onOpacityChange: (Double) -> Void

    var body: some View {
        Form {
            Slider(value: $opacity, in: 0...1) {
                Text("Background opacity")
            } minimumValueLabel: {
                Text("Clear")
            } maximumValueLabel: {
                Text("Solid")
            }
            .onChange(of: opacity) { onOpacityChange(opacity) }

            Toggle(isOn: Binding(get: { startsAtLogin }, set: setStartsAtLogin)) {
                Text("Start at login")
                Text("Term starts in the background, so the overlay shortcut works right away.")
            }
            if loginStatus == .requiresApproval {
                LabeledContent("macOS is blocking this. Allow Term under Login Items.") {
                    Button("Open System Settings") { SMAppService.openSystemSettingsLoginItems() }
                }
            }
            if let loginError {
                Text("Start at login was not changed: \(loginError)").foregroundStyle(.red)
            }
        }
        .formStyle(.grouped)
        .frame(width: 460, height: 230)
    }

    private var startsAtLogin: Bool {
        loginStatus == .enabled || loginStatus == .requiresApproval
    }

    private func setStartsAtLogin(_ enabled: Bool) {
        loginError = nil
        do {
            if enabled {
                try SMAppService.mainApp.register()
            } else {
                try SMAppService.mainApp.unregister()
            }
        } catch {
            loginError = error.localizedDescription
        }
        loginStatus = SMAppService.mainApp.status
    }
}
