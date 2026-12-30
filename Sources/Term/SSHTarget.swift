import Observation

/// Where a running ssh command is connected.
struct SSHTarget: Equatable {
    private static let optionsWithValue = Set("BbcDEeFIiJLlmOoPpQRSWw")

    let host: String
    private(set) var user = ""
    private(set) var port = ""

    var address: String { user.isEmpty ? host : "\(user)@\(host)" }

    init(host: String, user: String, port: String) {
        self.host = host
        self.user = user
        self.port = port
    }

    /// Nil when the command is not ssh, or has no destination.
    init?(command: [String]) {
        guard let program = command.first, program.split(separator: "/").last == "ssh" else { return nil }
        var destination: String?
        var words = command.dropFirst()
        while destination == nil, let word = words.popFirst() {
            if word == "--" {
                destination = words.popFirst()
                break
            }
            guard word.hasPrefix("-") else {
                destination = word
                break
            }
            // Flags can be joined, as in -Cp2222.
            guard let index = word.dropFirst().firstIndex(where: Self.optionsWithValue.contains) else { continue }
            let joined = String(word[word.index(after: index)...])
            let value = joined.isEmpty ? words.popFirst() : joined
            if word[index] == "p" { port = value ?? "" }
            if word[index] == "l" { user = value ?? "" }
        }
        guard let destination else { return nil }
        if let at = destination.lastIndex(of: "@") {
            user = String(destination[..<at])
            host = String(destination[destination.index(after: at)...])
        } else {
            host = destination
        }
    }

    func matches(_ profile: SSHProfile) -> Bool {
        host == profile.host && user == profile.user && port == profile.port
    }

    func matches(_ configHost: SSHConfigHost) -> Bool {
        host == configHost.alias || (host == configHost.hostName && user == configHost.user)
    }
}

/// The host that the focused terminal in one window is on.
@MainActor
@Observable
final class CurrentSSHTarget {
    private(set) var value: SSHTarget?

    /// Assigning an equal value would redraw the sidebar for nothing.
    func update(_ target: SSHTarget?) {
        if target != value { value = target }
    }
}
