import Foundation

enum TerminalMode: String {
    case overlay, window
}

/// Saved between launches.
enum Preferences {
    private static let store = UserDefaults.standard

    static func registerDefaults() {
        store.register(defaults: ["mode": "overlay", "opacity": 0.8, "overlayWidth": 650.0, "overlayHeight": 240.0])
    }

    static var mode: TerminalMode {
        get { TerminalMode(rawValue: store.string(forKey: "mode")!)! }
        set { store.set(newValue.rawValue, forKey: "mode") }
    }

    static var opacity: Double {
        get { store.double(forKey: "opacity") }
        set { store.set(newValue, forKey: "opacity") }
    }

    static var overlaySize: NSSize {
        get {
            NSSize(width: store.double(forKey: "overlayWidth"), height: store.double(forKey: "overlayHeight"))
        }
        set {
            store.set(newValue.width, forKey: "overlayWidth")
            store.set(newValue.height, forKey: "overlayHeight")
        }
    }
}
