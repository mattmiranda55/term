import AppKit
import GhosttyKit
import TerminalInterface

final class GhosttySurfaceView: NSView, TerminalSession, TerminalCommands {
    var view: NSView { self }
    var onTitleChange: ((String) -> Void)?
    var onExit: (() -> Void)?
    var onStatusChange: ((ProgramStatus?) -> Void)?

    /// Nil once closed. AppKit and SwiftUI can hold on to the view for longer.
    private var surface: ghostty_surface_t?
    private var isFirstResponder = false
    private var hasFocus = false
    private var cursor = NSCursor.iBeam
    private var cellSize = NSSize.zero

    var markedText = ""
    /// Non-nil only while `keyDown` runs, to collect what the input method inserts.
    var insertedText: [String]?

    init(app: ghostty_app_t, input: String?) throws {
        super.init(frame: NSRect(x: 0, y: 0, width: 800, height: 500))

        let pointer = Unmanaged.passUnretained(self).toOpaque()
        var config = ghostty_surface_config_new()
        config.platform_tag = GHOSTTY_PLATFORM_MACOS
        config.platform.macos.nsview = pointer
        config.userdata = pointer
        config.scale_factor = NSScreen.main!.backingScaleFactor
        let surface = if let input {
            input.withCString {
                config.initial_input = $0
                return ghostty_surface_new(app, &config)
            }
        } else {
            ghostty_surface_new(app, &config)
        }
        guard let surface else { throw GhosttyError.surfaceCreationFailed }
        self.surface = surface

        addTrackingArea(NSTrackingArea(
            rect: .zero,
            options: [.mouseEnteredAndExited, .mouseMoved, .inVisibleRect, .activeAlways],
            owner: self))
        updateFocus()
        updateSize()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    isolated deinit {
        close()
    }

    func close() {
        guard let surface else { return }
        NotificationCenter.default.removeObserver(self)
        onTitleChange = nil
        onExit = nil
        onStatusChange = nil
        self.surface = nil
        let processes = processes(of: surface)
        ghostty_surface_free(surface)
        // libghostty only ends the shell, which can leave its background jobs running. This has to come second, because
        // libghostty does not clean up after a shell that is already gone.
        for pid in processes { kill(pid, SIGHUP) }
    }

    /// Every process on this terminal, including background jobs.
    private func processes(of surface: ghostty_surface_t) -> [pid_t] {
        let name = ghostty_surface_tty_name(surface)
        defer { ghostty_string_free(name) }
        var info = stat()
        guard let path = name.ptr, stat(path, &info) == 0 else { return [] }
        let type = UInt32(PROC_TTY_ONLY), device = UInt32(bitPattern: info.st_rdev)
        let size = proc_listpids(type, device, nil, 0)
        var pids = [pid_t](repeating: 0, count: Int(size) / MemoryLayout<pid_t>.size)
        let used = proc_listpids(type, device, &pids, size)
        return pids.prefix(Int(used) / MemoryLayout<pid_t>.size).filter { $0 > 0 }
    }

    var runningProgram: String? {
        guard let surface else { return nil }
        let foreground = processInfo(pid_t(ghostty_surface_foreground_pid(surface)))
        // libghostty starts `login`, which starts the shell. Anything deeper was started from the shell.
        let isShell = processInfo(pid_t(foreground.pbsi_ppid)).pbsi_ppid == UInt32(getpid())
        if isShell { return nil }
        return withUnsafeBytes(of: foreground.pbsi_comm) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
    }

    var runningCommand: [String]? {
        guard let surface, runningProgram != nil else { return nil }
        return processArguments(pid_t(ghostty_surface_foreground_pid(surface)))
    }

    var workingDirectory: String? {
        guard let surface else { return nil }
        var info = proc_vnodepathinfo()
        let size = Int32(MemoryLayout<proc_vnodepathinfo>.size)
        let pid = pid_t(ghostty_surface_foreground_pid(surface))
        guard proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &info, size) == size else { return nil }
        let path = withUnsafeBytes(of: info.pvi_cdir.vip_path) {
            String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self)
        }
        return path.isEmpty ? nil : path
    }

    private func processInfo(_ pid: pid_t) -> proc_bsdshortinfo {
        var info = proc_bsdshortinfo()
        proc_pidinfo(pid, PROC_PIDT_SHORTBSDINFO, 0, &info, Int32(MemoryLayout<proc_bsdshortinfo>.size))
        return info
    }

    func apply(_ settings: TerminalSettings) throws {
        guard let surface else { return }
        let config = try makeGhosttyConfig(settings)
        defer { ghostty_config_free(config) }
        ghostty_surface_update_config(surface, config)
    }

    func sizeFittingCells(_ size: NSSize) -> NSSize {
        guard let surface else { return size }
        let current = ghostty_surface_size(surface)
        let cell = convertFromBacking(
            NSSize(width: Int(current.cell_width_px), height: Int(current.cell_height_px)))
        // Rounding up to a whole point keeps the last column and row from being cut off.
        func fit(_ length: CGFloat, _ cell: CGFloat, _ padding: CGFloat) -> CGFloat {
            let count = max(1, ((length - 2 * padding) / cell).rounded())
            return (count * cell + 2 * padding).rounded(.up)
        }
        return NSSize(
            width: fit(size.width, cell.width, terminalPadding.width),
            height: fit(size.height, cell.height, terminalPadding.height))
    }

    // MARK: Window state

    override var acceptsFirstResponder: Bool { true }

    override func becomeFirstResponder() -> Bool {
        isFirstResponder = true
        updateFocus()
        return true
    }

    override func resignFirstResponder() -> Bool {
        isFirstResponder = false
        updateFocus()
        return true
    }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        guard let surface else { return }
        let center = NotificationCenter.default
        center.removeObserver(self)
        guard let window else {
            ghostty_surface_set_occlusion(surface, false)
            return
        }
        for name in [NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification] {
            center.addObserver(self, selector: #selector(updateFocus), name: name, object: window)
        }
        center.addObserver(
            self, selector: #selector(updateVisibility),
            name: NSWindow.didChangeOcclusionStateNotification, object: window)
        center.addObserver(
            self, selector: #selector(updateDisplay),
            name: NSWindow.didChangeScreenNotification, object: window)
        updateFocus()
        updateVisibility()
        updateDisplay()
        viewDidChangeBackingProperties()
    }

    override func viewDidHide() {
        super.viewDidHide()
        if window != nil { updateVisibility() }
    }

    override func viewDidUnhide() {
        super.viewDidUnhide()
        if window != nil { updateVisibility() }
    }

    @objc private func updateFocus() {
        guard let surface else { return }
        hasFocus = isFirstResponder && window?.isKeyWindow == true
        ghostty_surface_set_focus(surface, hasFocus)
    }

    @objc private func updateVisibility() {
        guard let surface else { return }
        let isVisible = window!.occlusionState.contains(.visible) && !isHiddenOrHasHiddenAncestor
        ghostty_surface_set_occlusion(surface, isVisible)
    }

    @objc private func updateDisplay() {
        // A window that is off every screen has no display to sync to.
        guard let surface, let screen = window!.screen else { return }
        let key = NSDeviceDescriptionKey("NSScreenNumber")
        ghostty_surface_set_display_id(surface, screen.deviceDescription[key] as! UInt32)
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        updateSize()
    }

    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        guard let surface, let window else { return }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        layer!.contentsScale = window.backingScaleFactor
        CATransaction.commit()
        ghostty_surface_set_content_scale(surface, window.backingScaleFactor, window.backingScaleFactor)
        updateSize()
    }

    private func updateSize() {
        // AppKit resizes the view during super.init, before the surface exists.
        guard let surface else { return }
        let size = convertToBacking(bounds.size)
        ghostty_surface_set_size(surface, UInt32(size.width), UInt32(size.height))
    }

    // MARK: Actions from libghostty

    func perform(_ action: ghostty_action_s) -> Bool {
        switch action.tag {
        case GHOSTTY_ACTION_SET_TITLE:
            onTitleChange?(String(cString: action.action.set_title.title))
        case GHOSTTY_ACTION_CELL_SIZE:
            let size = action.action.cell_size
            cellSize = convertFromBacking(NSSize(width: Int(size.width), height: Int(size.height)))
        case GHOSTTY_ACTION_MOUSE_SHAPE:
            setCursor(for: action.action.mouse_shape)
        case GHOSTTY_ACTION_MOUSE_VISIBILITY:
            NSCursor.setHiddenUntilMouseMoves(action.action.mouse_visibility == GHOSTTY_MOUSE_HIDDEN)
        case GHOSTTY_ACTION_RING_BELL:
            NSSound.beep()
        case GHOSTTY_ACTION_PROGRAM_STATUS:
            statusReported(String(cString: action.action.program_status.report))
        case GHOSTTY_ACTION_OPEN_URL:
            openLink(action.action.open_url)
        default:
            return false
        }
        return true
    }

    /// `report` looks like `state=blocked:app=claude-code:msg=...`, with the message in base64. libghostty checked it.
    private func statusReported(_ report: String) {
        var values: [Substring: String] = [:]
        for pair in report.split(separator: ":") {
            let parts = pair.split(separator: "=", maxSplits: 1)
            if parts.count == 2 { values[parts[0]] = String(parts[1]) }
        }
        // A report with an id is about one of several things the program is doing, not the program itself.
        guard values["id"] == nil else { return }
        // The only other state is `clear`.
        onStatusChange?(ProgramStatus.State(rawValue: values["state"]!).map {
            let message = values["msg"].flatMap { Data(base64Encoded: $0) }.map { String(decoding: $0, as: UTF8.self) }
            return ProgramStatus(state: $0, app: values["app"], message: message)
        })
    }

    private func setCursor(for shape: ghostty_action_mouse_shape_e) {
        switch shape {
        case GHOSTTY_MOUSE_SHAPE_TEXT: cursor = .iBeam
        case GHOSTTY_MOUSE_SHAPE_POINTER: cursor = .pointingHand
        default: cursor = .arrow
        }
        window?.invalidateCursorRects(for: self)
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: cursor)
    }

    /// Terminal output controls these links, so only web and mail links open.
    private func openLink(_ link: ghostty_action_open_url_s) {
        let bytes = UnsafeRawBufferPointer(start: link.url, count: Int(link.len))
        guard let url = URL(string: String(decoding: bytes, as: UTF8.self)),
              let scheme = url.scheme?.lowercased(),
              ["http", "https", "mailto"].contains(scheme)
        else {
            NSSound.beep()
            return
        }
        NSWorkspace.shared.open(url)
    }

    // MARK: Clipboard

    @objc func copy(_ sender: Any?) { runBinding("copy_to_clipboard") }
    @objc func paste(_ sender: Any?) { runBinding("paste_from_clipboard") }
    @objc func clearScreen(_ sender: Any?) { runBinding("clear_screen") }
    override func selectAll(_ sender: Any?) { runBinding("select_all") }

    private func runBinding(_ action: String) {
        guard let surface else { return }
        _ = ghostty_surface_binding_action(surface, action, UInt(action.utf8.count))
    }

    func completePaste(_ text: String, request: UnsafeMutableRawPointer?, confirmed: Bool) {
        guard let surface else { return }
        "text/plain".withCString { mime in
            text.withCString { data in
                var content = ghostty_clipboard_content_s(mime: mime, data: data, len: text.utf8.count)
                withUnsafePointer(to: &content) { contents in
                    var completion = ghostty_clipboard_complete_s(
                        contents: contents, contents_len: 1,
                        available: nil, available_len: 0,
                        confirmed: confirmed, remember: false)
                    ghostty_surface_complete_clipboard_request(surface, &completion, request)
                }
            }
        }
    }

    func denyClipboardRequest(_ request: UnsafeMutableRawPointer?) {
        guard let surface else { return }
        ghostty_surface_deny_clipboard_request(surface, request)
    }

    func confirmPaste(_ text: String, request: UnsafeMutableRawPointer?) {
        let alert = NSAlert()
        alert.messageText = "Paste text that may run commands?"
        alert.informativeText = String(text.prefix(500))
        alert.addButton(withTitle: "Paste")
        alert.addButton(withTitle: "Cancel")
        alert.beginSheetModal(for: window!) { response in
            if response == .alertFirstButtonReturn {
                self.completePaste(text, request: request, confirmed: true)
            } else {
                self.denyClipboardRequest(request)
            }
        }
    }

    // MARK: Mouse

    override func mouseDown(with event: NSEvent) { sendButton(event, GHOSTTY_MOUSE_PRESS, GHOSTTY_MOUSE_LEFT) }
    override func mouseUp(with event: NSEvent) { sendButton(event, GHOSTTY_MOUSE_RELEASE, GHOSTTY_MOUSE_LEFT) }
    override func rightMouseDown(with event: NSEvent) { sendButton(event, GHOSTTY_MOUSE_PRESS, GHOSTTY_MOUSE_RIGHT) }
    override func rightMouseUp(with event: NSEvent) { sendButton(event, GHOSTTY_MOUSE_RELEASE, GHOSTTY_MOUSE_RIGHT) }

    override func otherMouseDown(with event: NSEvent) {
        if event.buttonNumber == 2 { sendButton(event, GHOSTTY_MOUSE_PRESS, GHOSTTY_MOUSE_MIDDLE) }
    }

    override func otherMouseUp(with event: NSEvent) {
        if event.buttonNumber == 2 { sendButton(event, GHOSTTY_MOUSE_RELEASE, GHOSTTY_MOUSE_MIDDLE) }
    }

    override func mouseEntered(with event: NSEvent) { sendPosition(event) }
    override func mouseMoved(with event: NSEvent) { sendPosition(event) }
    override func mouseDragged(with event: NSEvent) { sendPosition(event) }
    override func rightMouseDragged(with event: NSEvent) { sendPosition(event) }
    override func otherMouseDragged(with event: NSEvent) { sendPosition(event) }

    override func mouseExited(with event: NSEvent) {
        // A drag keeps reporting positions from outside the view.
        guard let surface, NSEvent.pressedMouseButtons == 0 else { return }
        ghostty_surface_mouse_pos(surface, -1, -1, ghosttyMods(event.modifierFlags))
    }

    override func scrollWheel(with event: NSEvent) {
        guard let surface else { return }
        let precise = event.hasPreciseScrollingDeltas
        let speed = precise ? 2.0 : 1.0
        let mods = (precise ? 1 : 0) | (momentum(event.momentumPhase).rawValue << 1)
        ghostty_surface_mouse_scroll(
            surface, event.scrollingDeltaX * speed, event.scrollingDeltaY * speed,
            ghostty_input_scroll_mods_t(mods))
    }

    private func momentum(_ phase: NSEvent.Phase) -> ghostty_input_mouse_momentum_e {
        switch phase {
        case .began: GHOSTTY_MOUSE_MOMENTUM_BEGAN
        case .stationary: GHOSTTY_MOUSE_MOMENTUM_STATIONARY
        case .changed: GHOSTTY_MOUSE_MOMENTUM_CHANGED
        case .ended: GHOSTTY_MOUSE_MOMENTUM_ENDED
        case .cancelled: GHOSTTY_MOUSE_MOMENTUM_CANCELLED
        case .mayBegin: GHOSTTY_MOUSE_MOMENTUM_MAY_BEGIN
        default: GHOSTTY_MOUSE_MOMENTUM_NONE
        }
    }

    private func sendButton(
        _ event: NSEvent, _ state: ghostty_input_mouse_state_e, _ button: ghostty_input_mouse_button_e
    ) {
        guard let surface else { return }
        _ = ghostty_surface_mouse_button(surface, state, button, ghosttyMods(event.modifierFlags))
    }

    private func sendPosition(_ event: NSEvent) {
        guard let surface else { return }
        let point = convert(event.locationInWindow, from: nil)
        ghostty_surface_mouse_pos(surface, point.x, bounds.height - point.y, ghosttyMods(event.modifierFlags))
    }

    // MARK: Keyboard

    override func keyDown(with event: NSEvent) {
        let translated = translatedEvent(event)
        let action = event.isARepeat ? GHOSTTY_ACTION_REPEAT : GHOSTTY_ACTION_PRESS
        let wasComposing = !markedText.isEmpty

        insertedText = []
        interpretKeyEvents([translated])
        let inserted = insertedText!
        insertedText = nil
        syncMarkedText()

        let composing = !markedText.isEmpty || wasComposing
        if inserted.isEmpty {
            sendKey(event, action, translated: translated, text: keyText(translated), composing: composing)
        } else if wasComposing {
            inserted.forEach(sendCommittedText)
        } else {
            inserted.forEach { sendKey(event, action, translated: translated, text: $0) }
        }
    }

    override func keyUp(with event: NSEvent) {
        sendKey(event, GHOSTTY_ACTION_RELEASE, translated: event, text: nil)
    }

    override func flagsChanged(with event: NSEvent) {
        guard markedText.isEmpty else { return }
        let deviceFlag: Int32
        switch event.keyCode {
        case 0x38: deviceFlag = NX_DEVICELSHIFTKEYMASK
        case 0x3C: deviceFlag = NX_DEVICERSHIFTKEYMASK
        case 0x3B: deviceFlag = NX_DEVICELCTLKEYMASK
        case 0x3E: deviceFlag = NX_DEVICERCTLKEYMASK
        case 0x3A: deviceFlag = NX_DEVICELALTKEYMASK
        case 0x3D: deviceFlag = NX_DEVICERALTKEYMASK
        case 0x37: deviceFlag = NX_DEVICELCMDKEYMASK
        case 0x36: deviceFlag = NX_DEVICERCMDKEYMASK
        default: return
        }
        let isPressed = event.modifierFlags.rawValue & UInt(deviceFlag) != 0
        sendKey(
            event, isPressed ? GHOSTTY_ACTION_PRESS : GHOSTTY_ACTION_RELEASE,
            translated: event, text: nil)
    }

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard event.type == .keyDown, hasFocus else { return false }
        if NSApp.mainMenu!.performKeyEquivalent(with: event) { return true }

        // Without this, AppKit takes keys such as Ctrl+Return and Ctrl+/ before keyDown.
        let isControlKey = event.modifierFlags.contains(.control) && !event.modifierFlags.contains(.command)
        guard isControlKey || isBinding(event) else { return false }
        keyDown(with: event)
        return true
    }

    private func isBinding(_ event: NSEvent) -> Bool {
        guard let surface else { return false }
        var key = keyInput(event, GHOSTTY_ACTION_PRESS, translated: event)
        var flags = ghostty_binding_flags_e(0)
        return event.characters!.withCString {
            key.text = $0
            return ghostty_surface_key_is_binding(surface, key, &flags)
        }
    }

    /// Applies libghostty's modifier rules, such as treating Option as Alt.
    private func translatedEvent(_ event: NSEvent) -> NSEvent {
        guard let surface else { return event }
        let allowed = ghostty_surface_key_translation_mods(surface, ghosttyMods(event.modifierFlags)).rawValue
        var flags = event.modifierFlags
        for (flag, mod) in modifierPairs {
            if allowed & mod.rawValue != 0 { flags.insert(flag) } else { flags.remove(flag) }
        }
        // Korean input breaks if an unchanged event is replaced with a copy.
        if flags == event.modifierFlags { return event }
        return NSEvent.keyEvent(
            with: event.type,
            location: event.locationInWindow,
            modifierFlags: flags,
            timestamp: event.timestamp,
            windowNumber: event.windowNumber,
            context: nil,
            characters: event.characters(byApplyingModifiers: flags)!,
            charactersIgnoringModifiers: event.charactersIgnoringModifiers!,
            isARepeat: event.isARepeat,
            keyCode: event.keyCode)!
    }

    private func keyInput(
        _ event: NSEvent, _ action: ghostty_input_action_e, translated: NSEvent
    ) -> ghostty_input_key_s {
        var key = ghostty_input_key_s()
        key.action = action
        key.keycode = UInt32(event.keyCode)
        key.mods = ghosttyMods(event.modifierFlags)
        key.consumed_mods = ghosttyMods(translated.modifierFlags.subtracting([.control, .command]))
        if event.type != .flagsChanged,
           let scalar = event.characters(byApplyingModifiers: [])?.unicodeScalars.first {
            key.unshifted_codepoint = scalar.value
        }
        return key
    }

    private func sendKey(
        _ event: NSEvent, _ action: ghostty_input_action_e,
        translated: NSEvent, text: String?, composing: Bool = false
    ) {
        guard let surface else { return }
        var key = keyInput(event, action, translated: translated)
        key.composing = composing
        guard let text, !isControlCharacter(text) else {
            _ = ghostty_surface_key(surface, key)
            return
        }
        text.withCString {
            key.text = $0
            _ = ghostty_surface_key(surface, key)
        }
    }

    /// Sends text that no single key produced, such as input method or dictation results.
    func sendCommittedText(_ text: String) {
        guard let surface, !isControlCharacter(text) else { return }
        var key = ghostty_input_key_s()
        key.action = GHOSTTY_ACTION_PRESS
        text.withCString {
            key.text = $0
            _ = ghostty_surface_key(surface, key)
        }
    }

    /// libghostty encodes control and function keys itself, so they get no text here.
    private func keyText(_ event: NSEvent) -> String? {
        guard let characters = event.characters, let scalar = characters.unicodeScalars.first else { return nil }
        guard characters.unicodeScalars.count == 1 else { return characters }
        if scalar.value < 0x20 {
            return event.characters(byApplyingModifiers: event.modifierFlags.subtracting(.control))
        }
        if (0xF700...0xF8FF).contains(scalar.value) { return nil }
        return characters
    }

    private func isControlCharacter(_ text: String) -> Bool {
        guard let scalar = text.unicodeScalars.first else { return true }
        return scalar.value < 0x20
    }

    func syncMarkedText() {
        guard let surface else { return }
        markedText.withCString {
            ghostty_surface_preedit(surface, $0, UInt(markedText.utf8.count))
        }
    }

    /// Where the input method should show its candidate window, in screen coordinates.
    func inputRect() -> NSRect {
        guard let surface else { return .zero }
        var x = 0.0, y = 0.0, width = 0.0, height = 0.0
        ghostty_surface_ime_point(surface, &x, &y, &width, &height)
        let rect = NSRect(x: x, y: bounds.height - y, width: width, height: max(height, cellSize.height))
        return window!.convertToScreen(convert(rect, to: nil))
    }
}

private let modifierPairs: [(NSEvent.ModifierFlags, ghostty_input_mods_e)] = [
    (.shift, GHOSTTY_MODS_SHIFT),
    (.control, GHOSTTY_MODS_CTRL),
    (.option, GHOSTTY_MODS_ALT),
    (.command, GHOSTTY_MODS_SUPER),
]

private func ghosttyMods(_ flags: NSEvent.ModifierFlags) -> ghostty_input_mods_e {
    var mods = GHOSTTY_MODS_NONE.rawValue
    for (flag, mod) in modifierPairs where flags.contains(flag) { mods |= mod.rawValue }
    if flags.contains(.capsLock) { mods |= GHOSTTY_MODS_CAPS.rawValue }

    let rightSide: [(Int32, ghostty_input_mods_e)] = [
        (NX_DEVICERSHIFTKEYMASK, GHOSTTY_MODS_SHIFT_RIGHT),
        (NX_DEVICERCTLKEYMASK, GHOSTTY_MODS_CTRL_RIGHT),
        (NX_DEVICERALTKEYMASK, GHOSTTY_MODS_ALT_RIGHT),
        (NX_DEVICERCMDKEYMASK, GHOSTTY_MODS_SUPER_RIGHT),
    ]
    for (deviceFlag, mod) in rightSide where flags.rawValue & UInt(deviceFlag) != 0 { mods |= mod.rawValue }
    return ghostty_input_mods_e(mods)
}
