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

    private var engine: (any TerminalEngine)!
    private var overlay: Overlay!
    private var windows: [TerminalWindow] = []
    private var hotKey: HotKey!
    private var statusItem: NSStatusItem!
    private var settingsWindow: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        Preferences.registerDefaults()
        NSApp.mainMenu = makeMainMenu()

        do {
            engine = try GhosttyEngine(settings: .tokyoNight)
            overlay = Overlay()
            hotKey = try HotKey(keyCode: kVK_ANSI_Grave, modifiers: cmdKey) { [self] in toggleOverlay() }
        } catch {
            fatalError("Term could not start: \(error)")
        }

        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem.button!.image = NSImage(systemSymbolName: "terminal", accessibilityDescription: "Term")
        statusItem.menu = makeStatusMenu()
        if !startedAtLogin { newWindow() }
    }

    /// Only valid while the app is launching.
    private var startedAtLogin: Bool {
        let event = NSAppleEventManager.shared().currentAppleEvent
        return event?.paramDescriptor(forKeyword: keyAEPropData)?.enumCodeValue == keyAELaunchedAsLogInItem
    }

    /// Clicking the Dock icon opens a window when there are none. Otherwise macOS brings back the existing ones.
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows: Bool) -> Bool {
        if windows.isEmpty { newWindow() }
        return !windows.isEmpty
    }

    /// Term keeps running so that the overlay shortcut still works.
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let sessions = windows.flatMap(\.sessions) + [overlay.session].compactMap { $0 }
        let programs = sessions.compactMap(\.runningProgram)
        if programs.isEmpty { return .terminateNow }
        let names = programs.formatted()
        let alert = NSAlert()
        alert.messageText = "Quit Term while \(names) \(programs.count == 1 ? "is" : "are") running?"
        alert.informativeText = "Quitting ends \(names) and closes every shell."
        alert.addButton(withTitle: "Quit")
        alert.addButton(withTitle: "Cancel")
        NSApp.activate()
        return alert.runModal() == .alertFirstButtonReturn ? .terminateNow : .terminateCancel
    }

    // MARK: Shells

    @objc private func newWindow() {
        makeWindow()?.open()
    }

    /// AppKit looks for this method name to show the + button in the tab bar.
    @objc func newWindowForTab(_ sender: Any?) {
        guard let current = NSApp.mainWindow else {
            newWindow()
            return
        }
        makeWindow()?.openAsTab(in: current)
    }

    @objc private func selectTab(_ item: NSMenuItem) {
        guard let tabs = NSApp.mainWindow?.tabGroup?.windows, item.tag <= tabs.count else { return }
        tabs[item.tag - 1].makeKeyAndOrderFront(nil)
    }

    private var frontWindow: TerminalWindow? {
        windows.first { $0.window.isMainWindow }
    }

    @objc private func splitRight() { split(sideBySide: true) }
    @objc private func splitDown() { split(sideBySide: false) }

    private func split(sideBySide: Bool) {
        guard let window = frontWindow else { return }
        guard window.canSplit(sideBySide: sideBySide) else {
            NSSound.beep()
            return
        }
        guard let session = makeSession() else { return }
        window.split(sideBySide: sideBySide, with: session)
    }

    @objc private func moveFocus(_ item: NSMenuItem) {
        frontWindow?.moveFocus(Direction(rawValue: item.tag)!)
    }

    private func makeWindow() -> TerminalWindow? {
        guard let session = makeSession() else { return nil }
        let window = TerminalWindow(session: session, previous: windows.last) { [self] closed in
            windows.removeAll { $0 === closed }
        }
        windows.append(window)
        return window
    }

    @objc private func toggleOverlay() {
        if overlay.session == nil {
            guard let session = makeSession() else { return }
            overlay.session = session
            applyOverlayOpacity()
        }
        overlay.toggle()
    }

    /// Shows an alert and returns nil on failure, because other shells may still be running.
    private func makeSession() -> (any TerminalSession)? {
        do {
            return try engine.makeSession()
        } catch {
            let alert = NSAlert()
            alert.messageText = "Term could not open a new shell"
            alert.informativeText = "\(error)"
            NSApp.activate()
            alert.runModal()
            return nil
        }
    }

    // MARK: Settings

    @objc private func showSettings() {
        if settingsWindow == nil {
            let window = NSPanel(contentViewController: makeSettingsView())
            window.title = "Term Settings"
            // Like the overlay, this takes the keyboard without making Term the active app.
            window.styleMask = [.titled, .closable, .nonactivatingPanel]
            window.level = .floating
            window.hidesOnDeactivate = false
            window.isReleasedWhenClosed = false
            window.center()
            settingsWindow = window
        } else if !settingsWindow!.isVisible {
            // Start at login can also be changed in System Settings, so read it again.
            settingsWindow!.contentViewController = makeSettingsView()
        }
        settingsWindow!.orderFrontRegardless()
        settingsWindow!.makeKey()
    }

    private func makeSettingsView() -> NSViewController {
        NSHostingController(rootView: SettingsView { [self] in setOpacity($0) })
    }

    private func setOpacity(_ opacity: Double) {
        Preferences.opacity = opacity
        applyOverlayOpacity()
    }

    private func applyOverlayOpacity() {
        var settings = TerminalSettings.tokyoNight
        settings.backgroundOpacity = Preferences.opacity
        do {
            try overlay.session?.apply(settings)
        } catch {
            fatalError("Term could not apply the opacity: \(error)")
        }
    }

    // MARK: Menus

    /// The overlay has no tabs or splits, so these keys must not change a window behind it.
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        let windowActions = [
            #selector(newWindowForTab), #selector(selectTab),
            #selector(splitRight), #selector(splitDown), #selector(moveFocus),
        ]
        return !(overlay.isFocused && windowActions.contains(item.action!))
    }

    /// In the overlay, Cmd+W only hides it. Its shell keeps running.
    @objc private func closeFrontWindow() {
        if overlay.isFocused {
            overlay.close()
        } else if let window = windows.first(where: { $0.window.isKeyWindow }) {
            window.closeFocusedPane()
        } else {
            NSApp.keyWindow?.performClose(nil)
        }
    }

    private func makeStatusMenu() -> NSMenu {
        let menu = NSMenu()
        menu.addItem(withTitle: "New Window", action: #selector(newWindow), keyEquivalent: "")
        menu.addItem(withTitle: "Show or Hide Overlay", action: #selector(toggleOverlay), keyEquivalent: "")
        menu.addItem(withTitle: "Settings...", action: #selector(showSettings), keyEquivalent: "")
        menu.addItem(.separator())
        menu.addItem(withTitle: "Quit Term", action: #selector(NSApplication.terminate), keyEquivalent: "")
        return menu
    }

    private func makeMainMenu() -> NSMenu {
        let app = NSMenu()
        app.addItem(withTitle: "Settings...", action: #selector(showSettings), keyEquivalent: ",")
        app.addItem(withTitle: "Hide Term", action: #selector(NSApplication.hide), keyEquivalent: "h")
        app.addItem(withTitle: "Quit Term", action: #selector(NSApplication.terminate), keyEquivalent: "q")

        let shell = NSMenu(title: "Shell")
        shell.addItem(withTitle: "New Window", action: #selector(newWindow), keyEquivalent: "n")
        shell.addItem(withTitle: "New Tab", action: #selector(newWindowForTab), keyEquivalent: "t")
        shell.addItem(withTitle: "Split Right", action: #selector(splitRight), keyEquivalent: "d")
        shell.addItem(withTitle: "Split Down", action: #selector(splitDown), keyEquivalent: "D")
        shell.addItem(withTitle: "Close", action: #selector(closeFrontWindow), keyEquivalent: "w")

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")

        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize), keyEquivalent: "m")
        window.addItem(withTitle: "Show Previous Tab", action: #selector(NSWindow.selectPreviousTab), keyEquivalent: "{")
        window.addItem(withTitle: "Show Next Tab", action: #selector(NSWindow.selectNextTab), keyEquivalent: "}")
        let arrows: [(String, Direction, Int)] = [
            ("Left", .left, NSLeftArrowFunctionKey), ("Right", .right, NSRightArrowFunctionKey),
            ("Up", .up, NSUpArrowFunctionKey), ("Down", .down, NSDownArrowFunctionKey),
        ]
        for (name, direction, key) in arrows {
            let item = window.addItem(
                withTitle: "Focus Split \(name)", action: #selector(moveFocus),
                keyEquivalent: String(UnicodeScalar(key)!))
            item.keyEquivalentModifierMask = [.command, .option]
            item.tag = direction.rawValue
        }
        for number in 1...9 {
            let item = window.addItem(withTitle: "Show Tab \(number)", action: #selector(selectTab), keyEquivalent: "\(number)")
            item.tag = number
            item.isHidden = true
            item.allowsKeyEquivalentWhenHidden = true
        }

        let main = NSMenu()
        for submenu in [app, shell, edit, window] {
            let item = NSMenuItem()
            item.submenu = submenu
            main.addItem(item)
        }
        return main
    }
}
