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
    private lazy var windows = TerminalWindows { [unowned self] in makeSession(input: $0) }
    private var overlayKey: HotKey!
    private var waitingKey: HotKey!
    private var statusItem: NSStatusItem!
    private var settingsWindow: NSWindow?

    func applicationDidFinishLaunching(_ notification: Notification) {
        Preferences.registerDefaults()
        NSApp.mainMenu = makeMainMenu()

        do {
            engine = try GhosttyEngine(settings: Look.shared.terminalSettings)
            overlay = Overlay(
                machineName: windows.sshProfiles.machineName,
                makeSession: { [unowned self] in makeSession(input: nil) },
                popOut: { [unowned self] in windows.adopt($0) })
            overlayKey = try HotKey(keyCode: kVK_ANSI_Grave, modifiers: cmdKey) { [self] in toggleOverlay() }
            waitingKey = try HotKey(keyCode: kVK_ANSI_Grave, modifiers: cmdKey | shiftKey) { [self] in showWaiting() }
        } catch {
            fatalError("Term could not start: \(error)")
        }

        Alerts.shared.onClick = { [self] id in
            if let pane = overlay.pane(id) ?? windows.pane(id) { show(pane) }
        }
        Look.shared.onChange = { [self] in lookChanged() }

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
        if windows.all.isEmpty { newWindow() }
        return !windows.all.isEmpty
    }

    /// Term keeps running so that the overlay shortcut still works.
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        false
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        let sessions = windows.sessions + overlay.sessions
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

    func applicationWillTerminate(_ notification: Notification) {
        overlay.putWindowsBack()
        for session in windows.sessions + overlay.sessions { session.close() }
        Alerts.shared.removeAll()
    }

    // MARK: Shells

    @objc private func newWindow() { windows.newWindow() }

    @objc private func newTab() {
        if overlay.isFocused {
            overlay.newTab()
        } else if let window = windows.front {
            windows.newTab(in: window)
        } else {
            windows.newWindow()
        }
    }

    @objc private func splitRight() { split(sideBySide: true) }
    @objc private func splitDown() { split(sideBySide: false) }

    private func split(sideBySide: Bool) {
        if let window = windows.front { windows.split(window, sideBySide: sideBySide) }
    }

    @objc private func moveFocus(_ item: NSMenuItem) {
        windows.front?.moveFocus(Direction(rawValue: item.tag)!)
    }

    @objc private func toggleSidebar() { windows.front?.toggleSidebar() }

    @objc private func jump() { windows.front?.toggleJumpBox() }

    @objc private func selectPreviousTab() { stepTab(by: -1) }
    @objc private func selectNextTab() { stepTab(by: 1) }

    private func stepTab(by offset: Int) {
        if overlay.isFocused { overlay.selectTab(offset: offset) } else { windows.front?.selectTab(offset: offset) }
    }

    @objc private func selectTab(_ item: NSMenuItem) {
        if overlay.isFocused {
            overlay.selectTab(at: item.tag - 1)
            return
        }
        guard let window = windows.front, item.tag <= window.tabs.count else { return }
        window.select(window.tabs[item.tag - 1])
    }

    @objc private func toggleOverlay() {
        overlay.toggle()
    }

    private func show(_ pane: PaneView) {
        if pane.tab?.window == nil {
            overlay.show(pane)
        } else {
            windows.show(pane)
            // It stays on top, so it could cover the terminal.
            overlay.close()
        }
    }

    private var waiting: [SessionItem] { (overlay.items + windows.items).waiting }

    /// Goes to the session that most needs the user, or to the next one when already there.
    @objc private func showWaiting() {
        guard let pane = waiting.first?.pane, !pane.hasKeyboard else {
            NSSound.beep()
            return
        }
        show(pane)
    }

    /// Shows an alert and returns nil on failure, because other shells may still be running.
    private func makeSession(input: String?) -> (any TerminalSession)? {
        do {
            return try engine.makeSession(input: input)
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
            // Above the overlay, which would otherwise cover its own settings.
            window.level = NSWindow.Level(NSWindow.Level.floating.rawValue + 1)
            window.hidesOnDeactivate = false
            window.isReleasedWhenClosed = false
            window.center()
            settingsWindow = window
            // macOS would otherwise open the color picker again with Term, and leave it open without the settings.
            NSColorPanel.shared.isRestorable = false
            NotificationCenter.default.addObserver(
                forName: NSWindow.willCloseNotification, object: window, queue: .main
            ) { _ in
                MainActor.assumeIsolated { NSColorPanel.shared.close() }
            }
        } else if !settingsWindow!.isVisible {
            // Start at login can also be changed in System Settings, so read it again.
            settingsWindow!.contentViewController = makeSettingsView()
        }
        settingsWindow!.orderFrontRegardless()
        settingsWindow!.makeKey()
    }

    private func lookChanged() {
        do {
            try engine.apply(Look.shared.terminalSettings)
        } catch {
            fatalError("Term could not apply the terminal settings: \(error)")
        }
        for window in windows.all { window.lookChanged() }
        // After the engine, which makes every background solid.
        overlay.lookChanged()
    }

    private func makeSettingsView() -> NSViewController {
        NSHostingController(rootView: SettingsView(
            onOpacityChange: { [self] in
                Preferences.opacity = $0
                overlay.lookChanged()
            },
            onBlurChange: { [self] in overlay.lookChanged() },
            onPlacementChange: { [self] in overlay.reopen() },
            onGapChange: { [self] in overlay.gapChanged() }))
    }

    // MARK: Menus

    /// The overlay has no splits or sidebar, so these keys must not change a window behind it.
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        if item.action == #selector(showWaiting) { return !waiting.isEmpty }
        let windowActions = [
            #selector(splitRight), #selector(splitDown), #selector(moveFocus), #selector(toggleSidebar),
            #selector(jump),
        ]
        return !(overlay.isFocused && windowActions.contains(item.action!))
    }

    /// In the overlay, Cmd+W closes a tab. The last one is only hidden, and its shell keeps running.
    @objc private func closeFrontWindow() {
        if overlay.isFocused {
            overlay.closeSelectedTab()
        } else if let window = windows.key {
            window.closeFocusedPane()
        } else {
            NSApp.keyWindow?.performClose(nil)
        }
    }

    private func makeStatusMenu() -> NSMenu {
        let menu = NSMenu()
        menu.addItem(withTitle: "New Window", action: #selector(newWindow), keyEquivalent: "")
        menu.addItem(withTitle: "Show or Hide Overlay", action: #selector(toggleOverlay), keyEquivalent: "")
        menu.addItem(withTitle: "Go to Waiting Session", action: #selector(showWaiting), keyEquivalent: "")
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
        shell.addItem(withTitle: "New Tab", action: #selector(newTab), keyEquivalent: "t")
        shell.addItem(withTitle: "Split Right", action: #selector(splitRight), keyEquivalent: "d")
        shell.addItem(withTitle: "Split Down", action: #selector(splitDown), keyEquivalent: "D")
        shell.addItem(withTitle: "Close", action: #selector(closeFrontWindow), keyEquivalent: "w")

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")

        // Cmd+K, the usual key for this, opens the jump box.
        edit.addItem(withTitle: "Clear", action: #selector(TerminalCommands.clearScreen(_:)), keyEquivalent: "K")

        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize), keyEquivalent: "m")
        window.addItem(withTitle: "Jump to...", action: #selector(jump), keyEquivalent: "k")
        // The key only shows here. It works in every app, so it never reaches the menu.
        let waiting = window.addItem(
            withTitle: "Go to Waiting Session", action: #selector(showWaiting), keyEquivalent: "`")
        waiting.keyEquivalentModifierMask = [.command, .shift]
        let sidebar = window.addItem(
            withTitle: "Show or Hide Sidebar", action: #selector(toggleSidebar), keyEquivalent: "s")
        sidebar.keyEquivalentModifierMask = [.command, .control]
        window.addItem(withTitle: "Show Previous Tab", action: #selector(selectPreviousTab), keyEquivalent: "{")
        window.addItem(withTitle: "Show Next Tab", action: #selector(selectNextTab), keyEquivalent: "}")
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
