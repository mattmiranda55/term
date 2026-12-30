import Foundation

/// Saved between launches.
enum Preferences {
    private static let store = UserDefaults.standard

    static func registerDefaults() {
        store.register(defaults: ["opacity": 0.8, "overlayWidth": 650.0, "overlayHeight": 240.0, "showsSidebar": true])
    }

    static var opacity: Double {
        get { store.double(forKey: "opacity") }
        set { store.set(newValue, forKey: "opacity") }
    }

    /// Whether new windows open with the sidebar.
    static var showsSidebar: Bool {
        get { store.bool(forKey: "showsSidebar") }
        set { store.set(newValue, forKey: "showsSidebar") }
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
