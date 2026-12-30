import ServiceManagement
import SwiftUI

struct SettingsView: View {
    private static let permissionChanged = Notification.Name("com.apple.accessibility.api")
    private static let accessibilitySettings = URL(
        string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!

    @State private var opacity = Preferences.opacity
    @State private var edge = Preferences.overlayEdge
    @State private var makesRoom = Preferences.makesRoom
    @State private var gap = Preferences.roomGap
    @State private var canMoveWindows = OtherWindow.isAllowed
    @State private var loginStatus = SMAppService.mainApp.status
    @State private var loginError: String?
    let onOpacityChange: (Double) -> Void
    let onPlacementChange: () -> Void
    let onGapChange: () -> Void

    var body: some View {
        Form {
            Slider(value: $opacity, in: 0...1) {
                Text("Overlay opacity")
            } minimumValueLabel: {
                Text("Clear")
            } maximumValueLabel: {
                Text("Solid")
            }
            .onChange(of: opacity) { onOpacityChange(opacity) }

            Picker("Open from", selection: $edge) {
                Text("Top").tag(OverlayEdge.top)
                Text("Bottom").tag(OverlayEdge.bottom)
                Text("Left").tag(OverlayEdge.left)
                Text("Right").tag(OverlayEdge.right)
            }
            .onChange(of: edge) {
                Preferences.overlayEdge = edge
                onPlacementChange()
            }

            Toggle(isOn: $makesRoom) {
                Text("Make room")
                Text("Shrinks the window you are using while the overlay is open, then puts it back.")
            }
            .onChange(of: makesRoom) {
                Preferences.makesRoom = makesRoom
                if makesRoom, !canMoveWindows { OtherWindow.askForPermission() }
                onPlacementChange()
            }
            if makesRoom {
                LabeledContent("Gap between windows") {
                    Slider(value: Binding(get: { gap }, set: { gap = $0.rounded() }), in: 0...32)
                    Text("\(Int(gap)) pt").monospacedDigit().frame(width: 40, alignment: .trailing)
                }
                .onChange(of: gap) {
                    Preferences.roomGap = gap
                    onGapChange()
                }
            }
            if makesRoom, !canMoveWindows {
                LabeledContent("Make room needs permission. Allow Term under Accessibility.") {
                    Button("Open System Settings") { NSWorkspace.shared.open(Self.accessibilitySettings) }
                }
            }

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
        .frame(width: 460, height: 440)
        .onReceive(DistributedNotificationCenter.default().publisher(for: Self.permissionChanged)) { _ in
            // macOS sends this just before the new value can be read.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { canMoveWindows = OtherWindow.isAllowed }
        }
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
