import Foundation

/// One way to connect to a machine.
struct SSHLogin: Identifiable, Equatable {
    enum Source: Equatable {
        case saved(SSHProfile)
        case config(SSHConfigHost)
    }

    let source: Source
    /// What sets this login apart from the machine's others, such as `user` for `web1user` on `web1`.
    fileprivate(set) var label = ""

    var id: String {
        switch source {
        case .saved(let profile): "saved \(profile.id)"
        case .config(let host): "config \(host.alias)"
        }
    }

    var connection: SSHConnection {
        switch source {
        case .saved(let profile): profile.connection
        case .config(let host): host.connection
        }
    }

    var address: String {
        switch source {
        case .saved(let profile): profile.address
        case .config(let host): host.address
        }
    }

    fileprivate var name: String { connection.name }

    fileprivate var user: String {
        switch source {
        case .saved(let profile): profile.user
        case .config(let host): host.user ?? ""
        }
    }

    fileprivate var server: String {
        switch source {
        case .saved(let profile): SSHMachine.id(host: profile.host, port: profile.port)
        case .config(let host): SSHMachine.id(host: host.server, port: host.port ?? "")
        }
    }

    fileprivate func isAlias(_ host: String) -> Bool {
        if case .config(let configHost) = source { return configHost.alias == host }
        return false
    }
}

/// The logins that share a server address.
struct SSHMachine: Identifiable, Equatable {
    let id: String
    let name: String
    private(set) var logins: [SSHLogin]

    static func id(host: String, port: String) -> String {
        "\(host.lowercased()):\(port.isEmpty ? "22" : port)"
    }

    /// Keeps the order in which each machine first appears.
    static func group(_ logins: [SSHLogin]) -> [SSHMachine] {
        var order: [String] = []
        var groups: [String: [SSHLogin]] = [:]
        for login in logins {
            if groups[login.server] == nil { order.append(login.server) }
            groups[login.server, default: []].append(login)
        }
        return order.map { SSHMachine(id: $0, logins: groups[$0]!) }
    }

    private init(id: String, logins: [SSHLogin]) {
        let aliases = logins.filter { if case .config = $0.source { true } else { false } }
        let name = (aliases.isEmpty ? logins : aliases).map(\.name).min { $0.count < $1.count }!
        let labels = logins.map { Self.label($0, on: name) }
        self.id = id
        self.name = name
        self.logins = zip(logins, labels).map { login, label in
            var login = login
            login.label = labels.filter { $0 == label }.count > 1 ? login.name : label
            return login
        }
    }

    /// The part of the login's name that was added to the machine's name, or the whole name if it is not built that way.
    private static func label(_ login: SSHLogin, on machine: String) -> String {
        if login.name == machine { return login.user.isEmpty ? "ssh" : login.user }
        let start = login.name.commonPrefix(with: machine).count
        let end = zip(login.name.dropFirst(start).reversed(), machine.dropFirst(start).reversed())
            .prefix { $0 == $1 }.count
        guard start + end == machine.count else { return login.name }
        let added = login.name.dropFirst(start).dropLast(end).trimmingCharacters(in: ["-", "_", ".", " "])
        return added.isEmpty ? login.name : added
    }

    func keeping(_ isIncluded: (SSHLogin) -> Bool) -> SSHMachine {
        var machine = self
        machine.logins = logins.filter(isIncluded)
        return machine
    }

    func matches(_ target: SSHTarget) -> Bool {
        logins.contains { $0.isAlias(target.host) } || id == Self.id(host: target.host, port: target.port)
    }

    /// Nil when the command names a user that none of the logins use.
    func login(for target: SSHTarget) -> SSHLogin? {
        if let login = logins.first(where: { $0.isAlias(target.host) }) {
            return target.user.isEmpty || target.user == login.user ? login : nil
        }
        guard matches(target) else { return nil }
        return logins.first { $0.user == target.user }
    }
}
