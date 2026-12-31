import Carbon

enum HotKeyError: Error {
    case unavailable(OSStatus)
}

/// A shortcut that works in every app and needs no permission.
@MainActor
final class HotKey {
    private static var count: UInt32 = 0
    private var reference: EventHotKeyRef?
    fileprivate let number: UInt32
    fileprivate let action: () -> Void

    /// `modifiers` uses Carbon flags, such as `cmdKey`.
    init(keyCode: Int, modifiers: Int, action: @escaping () -> Void) throws {
        self.action = action
        Self.count += 1
        number = Self.count

        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        var status = InstallEventHandler(
            GetApplicationEventTarget(), hotKeyPressed, 1, &eventType,
            Unmanaged.passUnretained(self).toOpaque(), nil)
        guard status == noErr else { throw HotKeyError.unavailable(status) }

        let id = EventHotKeyID(signature: OSType(0x5445_524D), id: number)
        status = RegisterEventHotKey(
            UInt32(keyCode), UInt32(modifiers), id, GetApplicationEventTarget(), 0, &reference)
        guard status == noErr else { throw HotKeyError.unavailable(status) }
    }
}

private func hotKeyPressed(
    _ handler: EventHandlerCallRef?, _ event: EventRef?, _ userdata: UnsafeMutableRawPointer?
) -> OSStatus {
    var id = EventHotKeyID()
    GetEventParameter(
        event, EventParamName(kEventParamDirectObject), EventParamType(typeEventHotKeyID), nil,
        MemoryLayout<EventHotKeyID>.size, nil, &id)
    return MainActor.assumeIsolated {
        let hotKey = Unmanaged<HotKey>.fromOpaque(userdata!).takeUnretainedValue()
        // Every shortcut's handler sees every shortcut, so pass on the others.
        guard hotKey.number == id.id else { return OSStatus(eventNotHandledErr) }
        hotKey.action()
        return noErr
    }
}
