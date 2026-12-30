import AppKit
import GhosttyKit
import TerminalInterface

enum GhosttyError: Error {
    case initFailed
    case configInvalid([String])
    case appCreationFailed
    case surfaceCreationFailed
}

@MainActor
public final class GhosttyEngine: TerminalEngine {
    private var app: ghostty_app_t!

    public init(settings: TerminalSettings) throws {
        guard ghostty_init(UInt(CommandLine.argc), CommandLine.unsafeArgv) == GHOSTTY_SUCCESS else {
            throw GhosttyError.initFailed
        }

        let config = try makeGhosttyConfig(settings)
        defer { ghostty_config_free(config) }

        var runtime = ghostty_runtime_config_s(
            userdata: Unmanaged.passUnretained(self).toOpaque(),
            supports_selection_clipboard: false,
            wakeup_cb: wakeup,
            action_cb: performAction,
            read_clipboard_cb: readClipboard,
            confirm_read_clipboard_cb: confirmReadClipboard,
            write_clipboard_cb: writeClipboard,
            close_surface_cb: closeSurface
        )
        guard let app = ghostty_app_new(&runtime, config) else {
            throw GhosttyError.appCreationFailed
        }
        self.app = app
        ghostty_app_set_focus(app, NSApp.isActive)

        let center = NotificationCenter.default
        center.addObserver(
            self, selector: #selector(appBecameActive),
            name: NSApplication.didBecomeActiveNotification, object: nil)
        center.addObserver(
            self, selector: #selector(appResignedActive),
            name: NSApplication.didResignActiveNotification, object: nil)
        center.addObserver(
            self, selector: #selector(keyboardLayoutChanged),
            name: NSTextInputContext.keyboardSelectionDidChangeNotification, object: nil)
    }

    public func makeSession(input: String?) throws -> any TerminalSession {
        try GhosttySurfaceView(app: app, input: input)
    }

    public func apply(_ settings: TerminalSettings) throws {
        let config = try makeGhosttyConfig(settings)
        defer { ghostty_config_free(config) }
        ghostty_app_update_config(app, config)
    }

    fileprivate func tick() {
        ghostty_app_tick(app)
    }

    @objc private func appBecameActive() {
        ghostty_app_set_focus(app, true)
    }

    @objc private func appResignedActive() {
        ghostty_app_set_focus(app, false)
    }

    @objc private func keyboardLayoutChanged() {
        ghostty_app_keyboard_changed(app)
    }
}

// libghostty calls wakeup from any thread. Every other callback arrives on the main thread.
private func wakeup(_ userdata: UnsafeMutableRawPointer?) {
    let engine = Unmanaged<GhosttyEngine>.fromOpaque(userdata!).takeUnretainedValue()
    DispatchQueue.main.async { engine.tick() }
}

private func performAction(
    _ app: ghostty_app_t?,
    _ target: ghostty_target_s,
    _ action: ghostty_action_s
) -> Bool {
    MainActor.assumeIsolated {
        guard target.tag == GHOSTTY_TARGET_SURFACE else { return false }
        return surfaceView(ghostty_surface_userdata(target.target.surface)).perform(action)
    }
}

private func readClipboard(
    _ userdata: UnsafeMutableRawPointer?,
    _ clipboard: ghostty_clipboard_e,
    _ request: UnsafeMutableRawPointer?,
    _ mimes: UnsafePointer<UnsafePointer<CChar>?>?,
    _ mimeCount: Int,
    _ listTypes: Bool
) -> ghostty_clipboard_read_result_e {
    MainActor.assumeIsolated {
        let wantsText = (0..<mimeCount).contains { String(cString: mimes![$0]!) == "text/plain" }
        guard wantsText, let text = NSPasteboard.general.string(forType: .string) else {
            return GHOSTTY_CLIPBOARD_READ_UNAVAILABLE
        }
        surfaceView(userdata).completePaste(text, request: request, confirmed: false)
        return GHOSTTY_CLIPBOARD_READ_STARTED
    }
}

private func confirmReadClipboard(
    _ userdata: UnsafeMutableRawPointer?,
    _ confirm: UnsafePointer<ghostty_clipboard_confirm_s>?,
    _ request: UnsafeMutableRawPointer?,
    _ kind: ghostty_clipboard_request_e
) {
    MainActor.assumeIsolated {
        let view = surfaceView(userdata)
        guard kind == GHOSTTY_CLIPBOARD_REQUEST_PASTE else {
            view.denyClipboardRequest(request)
            return
        }
        view.confirmPaste(string(from: confirm!.pointee.contents[0]), request: request)
    }
}

private func writeClipboard(
    _ userdata: UnsafeMutableRawPointer?,
    _ clipboard: ghostty_clipboard_e,
    _ contents: UnsafePointer<ghostty_clipboard_content_s>?,
    _ count: Int,
    _ needsConfirmation: Bool
) {
    MainActor.assumeIsolated {
        guard !needsConfirmation else { return }
        let text = (0..<count)
            .map { contents![$0] }
            .first { String(cString: $0.mime) == "text/plain" }
        guard let text else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(string(from: text), forType: .string)
    }
}

private func closeSurface(_ userdata: UnsafeMutableRawPointer?, _ processAlive: Bool) {
    MainActor.assumeIsolated {
        let view = surfaceView(userdata)
        // The surface is still in use by libghostty until this callback returns.
        DispatchQueue.main.async { view.onExit?() }
    }
}

@MainActor
private func surfaceView(_ userdata: UnsafeMutableRawPointer?) -> GhosttySurfaceView {
    Unmanaged<GhosttySurfaceView>.fromOpaque(userdata!).takeUnretainedValue()
}

private func string(from content: ghostty_clipboard_content_s) -> String {
    String(decoding: UnsafeRawBufferPointer(start: content.data, count: content.len), as: UTF8.self)
}
