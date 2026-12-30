import Carbon

enum HotKeyError: Error {
    case unavailable(OSStatus)
}

/// A shortcut that works in every app and needs no permission.
@MainActor
final class HotKey {
    private var reference: EventHotKeyRef?
    fileprivate let action: () -> Void

    /// `modifiers` uses Carbon flags, such as `cmdKey`.
    init(keyCode: Int, modifiers: Int, action: @escaping () -> Void) throws {
        self.action = action

        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        var status = InstallEventHandler(
            GetApplicationEventTarget(), hotKeyPressed, 1, &eventType,
            Unmanaged.passUnretained(self).toOpaque(), nil)
        guard status == noErr else { throw HotKeyError.unavailable(status) }

        let id = EventHotKeyID(signature: OSType(0x5445_524D), id: 1)
        status = RegisterEventHotKey(
            UInt32(keyCode), UInt32(modifiers), id, GetApplicationEventTarget(), 0, &reference)
        guard status == noErr else { throw HotKeyError.unavailable(status) }
    }
}

private func hotKeyPressed(
    _ handler: EventHandlerCallRef?, _ event: EventRef?, _ userdata: UnsafeMutableRawPointer?
) -> OSStatus {
    MainActor.assumeIsolated {
        Unmanaged<HotKey>.fromOpaque(userdata!).takeUnretainedValue().action()
    }
    return noErr
}
