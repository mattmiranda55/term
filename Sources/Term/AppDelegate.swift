import AppKit
import Carbon
import GhosttyBackend
import SwiftUI
import TerminalInterface

@main
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    private static let shared = AppDelegate()

    static func main() {
        NSApplication.shared.delegate = shared
        NSApplication.shared.run()
    }

    private var settings = TerminalSettings.tokyoNight
    private var engine: (any TerminalEngine)!
    private var overlay: Overlay!
    private var hotKey: HotKey!
    private var statusItem: NSStatusItem!
    private var settingsWindow: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        Preferences.registerDefaults()
        settings.backgroundOpacity = Preferences.opacity
        NSApp.mainMenu = makeMainMenu()

        do {
            engine = try GhosttyEngine(settings: settings)
            overlay = Overlay()
            try startSession()
            hotKey = try HotKey(keyCode: kVK_ANSI_Grave, modifiers: cmdKey) { [overlay] in overlay!.toggle() }
        } catch {
            fatalError("Term could not start: \(error)")
        }

        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem.button!.image = NSImage(systemSymbolName: "terminal", accessibilityDescription: "Term")
        statusItem.menu = makeStatusMenu()
        overlay.open()
    }

    private func startSession() throws {
        let session = try engine.makeSession()
        session.onExit = { [self] in
            overlay.close()
            do {
                try startSession()
            } catch {
                fatalError("Term could not start a new shell: \(error)")
            }
        }
        overlay.session = session
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let program = overlay.session.runningProgram else { return .terminateNow }
        let alert = NSAlert()
        alert.messageText = "Quit Term while \(program) is running?"
        alert.informativeText = "Quitting ends \(program) and closes the shell."
        alert.addButton(withTitle: "Quit")
        alert.addButton(withTitle: "Cancel")
        NSApp.activate()
        return alert.runModal() == .alertFirstButtonReturn ? .terminateNow : .terminateCancel
    }

    // MARK: Settings

    @objc private func showSettings() {
        if settingsWindow == nil {
            let view = SettingsView { [self] in setOpacity($0) }
            let window = NSPanel(contentViewController: NSHostingController(rootView: view))
            window.title = "Term Settings"
            // Like the overlay, this takes the keyboard without making Term the active app.
            window.styleMask = [.titled, .closable, .nonactivatingPanel]
            window.level = .floating
            window.hidesOnDeactivate = false
            window.isReleasedWhenClosed = false
            window.center()
            settingsWindow = window
        }
        settingsWindow!.orderFrontRegardless()
        settingsWindow!.makeKey()
    }

    private func setOpacity(_ opacity: Double) {
        Preferences.opacity = opacity
        settings.backgroundOpacity = opacity
        do {
            try engine.apply(settings)
        } catch {
            fatalError("Term could not apply the opacity: \(error)")
        }
    }

    // MARK: Menus

    @objc private func toggleOverlay() {
        overlay.toggle()
    }

    /// Cmd+W hides the overlay so that it cannot end the shell by accident.
    @objc private func closeFrontWindow() {
        if let settingsWindow, settingsWindow.isKeyWindow {
            settingsWindow.close()
        } else {
            overlay.close()
        }
    }

    private func makeStatusMenu() -> NSMenu {
        let menu = NSMenu()
        menu.addItem(withTitle: "Show or Hide Terminal", action: #selector(toggleOverlay), keyEquivalent: "")
        menu.addItem(withTitle: "Settings...", action: #selector(showSettings), keyEquivalent: "")
        menu.addItem(.separator())
        menu.addItem(withTitle: "Quit Term", action: #selector(NSApplication.terminate), keyEquivalent: "")
        return menu
    }

    private func makeMainMenu() -> NSMenu {
        let app = NSMenu()
        app.addItem(withTitle: "Settings...", action: #selector(showSettings), keyEquivalent: ",")
        app.addItem(withTitle: "Close", action: #selector(closeFrontWindow), keyEquivalent: "w")
        app.addItem(withTitle: "Quit Term", action: #selector(NSApplication.terminate), keyEquivalent: "q")

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")

        let main = NSMenu()
        for submenu in [app, edit] {
            let item = NSMenuItem()
            item.submenu = submenu
            main.addItem(item)
        }
        return main
    }
}
