import AppKit
import Carbon
import GhosttyBackend
import SwiftUI
import TerminalInterface

@main
@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSMenuItemValidation {
    private static let shared = AppDelegate()

    static func main() {
        NSApplication.shared.delegate = shared
        NSApplication.shared.run()
    }

    private var settings = TerminalSettings.tokyoNight
    private var engine: (any TerminalEngine)!
    private var session: (any TerminalSession)!
    private var overlay: Overlay!
    private var window: TerminalWindow!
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
            window = TerminalWindow()
            try startSession()
            hotKey = try HotKey(keyCode: kVK_ANSI_Grave, modifiers: cmdKey) { [self] in place.toggle() }
        } catch {
            fatalError("Term could not start: \(error)")
        }

        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem.button!.image = NSImage(systemSymbolName: "terminal", accessibilityDescription: "Term")
        statusItem.menu = makeStatusMenu()
        place.open()
    }

    /// Clicking the Dock icon, or opening Term again, shows the terminal.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        place.open()
        return false
    }

    /// Where the terminal is now.
    private var place: any TerminalPlace {
        switch Preferences.mode {
        case .overlay: overlay
        case .window: window
        }
    }

    private func startSession() throws {
        session = try engine.makeSession()
        session.onTitleChange = { [self] in window.title = $0 }
        session.onExit = { [self] in
            place.close()
            do {
                try startSession()
            } catch {
                fatalError("Term could not start a new shell: \(error)")
            }
        }
        place.terminal = session.view
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard let program = session.runningProgram else { return .terminateNow }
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

    @objc private func toggleTerminal() {
        place.toggle()
    }

    /// Moves the running shell between the overlay and the window.
    @objc private func switchMode() {
        place.terminal = nil
        Preferences.mode = Preferences.mode == .overlay ? .window : .overlay
        place.terminal = session.view
        place.open()
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        if item.action == #selector(switchMode) {
            item.title = Preferences.mode == .overlay ? "Move to Window" : "Move to Overlay"
        }
        return true
    }

    /// Cmd+W hides the terminal so that it cannot end the shell by accident.
    @objc private func closeFrontWindow() {
        if let settingsWindow, settingsWindow.isKeyWindow {
            settingsWindow.close()
        } else {
            place.close()
        }
    }

    private func makeStatusMenu() -> NSMenu {
        let menu = NSMenu()
        menu.addItem(withTitle: "Show or Hide Terminal", action: #selector(toggleTerminal), keyEquivalent: "")
        menu.addItem(withTitle: "Move to Window", action: #selector(switchMode), keyEquivalent: "")
        menu.addItem(withTitle: "Settings...", action: #selector(showSettings), keyEquivalent: "")
        menu.addItem(.separator())
        menu.addItem(withTitle: "Quit Term", action: #selector(NSApplication.terminate), keyEquivalent: "")
        return menu
    }

    private func makeMainMenu() -> NSMenu {
        let app = NSMenu()
        app.addItem(withTitle: "Settings...", action: #selector(showSettings), keyEquivalent: ",")
        app.addItem(withTitle: "Move to Window", action: #selector(switchMode), keyEquivalent: "O")
        app.addItem(withTitle: "Close", action: #selector(closeFrontWindow), keyEquivalent: "w")
        app.addItem(withTitle: "Quit Term", action: #selector(NSApplication.terminate), keyEquivalent: "q")

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")

        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize), keyEquivalent: "m")

        let main = NSMenu()
        for submenu in [app, edit, window] {
            let item = NSMenuItem()
            item.submenu = submenu
            main.addItem(item)
        }
        return main
    }
}
