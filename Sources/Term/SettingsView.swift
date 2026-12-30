import ServiceManagement
import SwiftUI
import UserNotifications

struct SettingsView: View {
    private static let permissionChanged = Notification.Name("com.apple.accessibility.api")
    private static let accessibilitySettings = URL(
        string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")!

    private static let notificationSettings = URL(
        string: "x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=\(Bundle.main.bundleIdentifier!)")!

    @State private var opacity = Preferences.opacity
    @State private var blurs = Preferences.overlayBlur
    @State private var edge = Preferences.overlayEdge
    @State private var makesRoom = Preferences.makesRoom
    @State private var gap = Preferences.roomGap
    @State private var canMoveWindows = OtherWindow.isAllowed
    @State private var loginStatus = SMAppService.mainApp.status
    @State private var loginError: String?
    @State private var alertsWhenNeeded = Preferences.alertsWhenNeeded
    @State private var alertsWhenDone = Preferences.alertsWhenDone
    @State private var alertsAreBlocked = false
    let onOpacityChange: (Double) -> Void
    let onBlurChange: () -> Void
    let onPlacementChange: () -> Void
    let onGapChange: () -> Void

    var body: some View {
        TabView {
            SwiftUI.Tab("Appearance", systemImage: "paintpalette") { AppearanceSettings() }
            SwiftUI.Tab("Overlay", systemImage: "rectangle.topthird.inset.filled") { overlaySettings }
            SwiftUI.Tab("General", systemImage: "gearshape") { generalSettings }
        }
        .padding(.top, 8)
        .frame(width: 520, height: 640)
        .onReceive(DistributedNotificationCenter.default().publisher(for: Self.permissionChanged)) { _ in
            // macOS sends this just before the new value can be read.
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) { canMoveWindows = OtherWindow.isAllowed }
        }
    }

    private var overlaySettings: some View {
        Form {
            Slider(value: $opacity, in: 0...1) {
                Text("Opacity")
            } minimumValueLabel: {
                Text("Clear")
            } maximumValueLabel: {
                Text("Solid")
            }
            .onChange(of: opacity) { onOpacityChange(opacity) }

            Toggle(isOn: $blurs) {
                Text("Blur behind the overlay")
                Text("Keeps text readable over a busy window. Turn it off if a game slows down.")
            }
            .onChange(of: blurs) {
                Preferences.overlayBlur = blurs
                onBlurChange()
            }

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

        }
        .formStyle(.grouped)
    }

    private var generalSettings: some View {
        Form {
            Section("Alerts from Claude Code") {
                Toggle(isOn: $alertsWhenNeeded) {
                    Text("When it needs you")
                    Text("For example, to approve a command. You get no alert for a terminal you are looking at.")
                }
                .onChange(of: alertsWhenNeeded) { Preferences.alertsWhenNeeded = alertsWhenNeeded }
                Toggle("When it finishes", isOn: $alertsWhenDone)
                    .onChange(of: alertsWhenDone) { Preferences.alertsWhenDone = alertsWhenDone }
                if alertsAreBlocked, alertsWhenNeeded || alertsWhenDone {
                    LabeledContent("macOS is blocking these. Allow Term under Notifications.") {
                        Button("Open System Settings") { NSWorkspace.shared.open(Self.notificationSettings) }
                    }
                }
            }
            .task {
                let settings = await UNUserNotificationCenter.current().notificationSettings()
                alertsAreBlocked = settings.authorizationStatus == .denied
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
