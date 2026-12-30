import Foundation
import TerminalInterface
import UserNotifications

/// Mac notifications for terminals that need the user. Clicking one goes to its terminal.
@MainActor
final class Alerts: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Alerts()

    /// Called with the terminal's id.
    var onClick: ((UUID) -> Void)?
    private let center = UNUserNotificationCenter.current()
    /// The terminals with an alert, so that nothing is sent to macOS for the others.
    private var shown: Set<UUID> = []
    private var hasAsked = false

    override private init() {
        super.init()
        center.delegate = self
    }

    /// macOS shows this once, and remembers the answer. Call it while the user is starting a program, not when they are away.
    func askForPermission() {
        guard !hasAsked, Preferences.alertsWhenNeeded || Preferences.alertsWhenDone else { return }
        hasAsked = true
        // When the user says no, the settings tell them how to change it.
        center.requestAuthorization(options: [.alert, .sound]) { _, _ in }
    }

    /// Does nothing for a status that the user did not ask to hear about.
    func show(_ status: ProgramStatus, for item: SessionItem) {
        let content = UNMutableNotificationContent()
        switch status.state {
        case .blocked where Preferences.alertsWhenNeeded: content.title = "\(status.appName) needs you"
        case .error where Preferences.alertsWhenNeeded: content.title = "\(status.appName) stopped with an error"
        case .done where Preferences.alertsWhenDone: content.title = "\(status.appName) is done"
        default: return
        }
        content.subtitle = item.target.map { "\(item.name) on \($0.host)" } ?? item.name
        content.body = status.message.map { $0.prefix(1).uppercased() + $0.dropFirst() } ?? ""
        content.sound = .default
        let id = item.pane.id
        shown.insert(id)
        center.add(UNNotificationRequest(identifier: id.uuidString, content: content, trigger: nil))
    }

    func remove(_ id: UUID) {
        guard shown.remove(id) != nil else { return }
        center.removePendingNotificationRequests(withIdentifiers: [id.uuidString])
        center.removeDeliveredNotifications(withIdentifiers: [id.uuidString])
    }

    func removeAll() { center.removeAllDeliveredNotifications() }

    /// macOS would otherwise show nothing while Term is the active app.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification
    ) async -> UNNotificationPresentationOptions {
        [.banner, .list, .sound]
    }

    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse
    ) async {
        guard let id = UUID(uuidString: response.notification.request.identifier) else { return }
        await MainActor.run { onClick?(id) }
    }
}
