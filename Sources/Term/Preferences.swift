import Foundation

/// Saved between launches.
enum Preferences {
    private static let store = UserDefaults.standard

    static func registerDefaults() {
        store.register(defaults: [
            "opacity": 0.8, "overlayWidth": 650.0, "overlayHeight": 240.0, "sideWidth": 480.0, "overlayEdge": "top", "makesRoom": false, "roomGap": 8.0,
        ])
    }

    static var opacity: Double {
        get { store.double(forKey: "opacity") }
        set { store.set(newValue, forKey: "opacity") }
    }

    static var overlayEdge: OverlayEdge {
        get { OverlayEdge(rawValue: store.string(forKey: "overlayEdge")!)! }
        set { store.set(newValue.rawValue, forKey: "overlayEdge") }
    }

    static var makesRoom: Bool {
        get { store.bool(forKey: "makesRoom") }
        set { store.set(newValue, forKey: "makesRoom") }
    }

    /// The space that make room leaves between the overlay and the other window.
    static var roomGap: Double {
        get { store.double(forKey: "roomGap") }
        set { store.set(newValue, forKey: "roomGap") }
    }

    /// The overlay's width when it opens from the left or right.
    static var sideWidth: Double {
        get { store.double(forKey: "sideWidth") }
        set { store.set(newValue, forKey: "sideWidth") }
    }

    /// Windows that are out of place right now.
    static var roomChanges: [SavedRoomChange] {
        get {
            guard let data = store.data(forKey: "roomChanges") else { return [] }
            return try! JSONDecoder().decode([SavedRoomChange].self, from: data)
        }
        set { store.set(try! JSONEncoder().encode(newValue), forKey: "roomChanges") }
    }

    static var sshProfiles: [SSHProfile] {
        get {
            guard let data = store.data(forKey: "sshProfiles") else { return [] }
            return try! JSONDecoder().decode([SSHProfile].self, from: data)
        }
        set { store.set(try! JSONEncoder().encode(newValue), forKey: "sshProfiles") }
    }

    static var hiddenSSHHosts: Set<String> {
        get { Set(store.stringArray(forKey: "hiddenSSHHosts") ?? []) }
        set { store.set(newValue.sorted(), forKey: "hiddenSSHHosts") }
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
