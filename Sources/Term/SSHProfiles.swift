import Foundation
import Observation

/// Something the sidebar can connect to.
struct SSHConnection {
    let name: String
    /// Typed into a new shell, so that a failed or closed connection leaves you at a local prompt.
    let command: String
    let target: SSHTarget
}

/// A profile added in Term. Passwords are not stored. ssh asks for them in the terminal.
struct SSHProfile: Codable, Identifiable, Equatable {
    var id = UUID()
    var name = ""
    var host = ""
    var user = ""
    var port = ""

    var address: String { user.isEmpty ? host : "\(user)@\(host)" }

    var connection: SSHConnection {
        let options = port.isEmpty ? "" : "-p \(port) "
        return SSHConnection(
            name: name, command: "ssh \(options)\(address)",
            target: SSHTarget(host: host, user: user, port: port))
    }

    /// These go into a shell command, so anything outside this set is refused.
    var problem: String? {
        if name.trimmingCharacters(in: .whitespaces).isEmpty { return "Enter a name." }
        if host.wholeMatch(of: #/[A-Za-z0-9_:][A-Za-z0-9._:%-]*/#) == nil { return "Enter a host name or IP address." }
        if !user.isEmpty, user.wholeMatch(of: #/[A-Za-z0-9_][A-Za-z0-9._-]*/#) == nil {
            return "The user name can only have letters, numbers, dots, dashes and underscores."
        }
        if !port.isEmpty, port.wholeMatch(of: #/[0-9]{1,5}/#) == nil || !(1...65535).contains(Int(port)!) {
            return "Enter a port from 1 to 65535."
        }
        return nil
    }
}

/// A host from ~/.ssh/config.
struct SSHConfigHost: Identifiable, Equatable {
    private static let gitHosts = ["github.com", "ssh.github.com", "gitlab.com", "bitbucket.org"]

    let alias: String
    var hostName: String?
    var user: String?
    var port: String?

    var id: String { alias }

    /// ssh replaces %h with the alias.
    var server: String { hostName?.replacingOccurrences(of: "%h", with: alias) ?? alias }

    var address: String { user.map { "\($0)@\(server)" } ?? server }

    /// These accept git commands but do not give you a shell.
    var isGitOnly: Bool {
        user == "git" || Self.gitHosts.contains(server)
    }

    var connection: SSHConnection {
        let quoted = "'" + alias.replacingOccurrences(of: "'", with: "'\\''") + "'"
        let isPlain = alias.wholeMatch(of: #/[A-Za-z0-9_][A-Za-z0-9._-]*/#) != nil
        return SSHConnection(
            name: alias, command: isPlain ? "ssh \(alias)" : "ssh -- \(quoted)",
            target: SSHTarget(host: alias, user: "", port: ""))
    }

    /// Reads Host, HostName, User and Port. Skips patterns such as `*`, and does not follow Include.
    static func parse(_ config: String) -> [SSHConfigHost] {
        var hosts: [SSHConfigHost] = []
        var block: Range<Int> = 0..<0
        for line in config.split(whereSeparator: \.isNewline) {
            let words = line.split { $0.isWhitespace || $0 == "=" }.map { $0.trimmingCharacters(in: ["\""]) }
            guard let keyword = words.first?.lowercased(), !keyword.hasPrefix("#"), words.count > 1 else { continue }
            switch keyword {
            case "host":
                let aliases = words.dropFirst().filter { $0.rangeOfCharacter(from: ["*", "?", "!"]) == nil }
                block = hosts.count..<(hosts.count + aliases.count)
                hosts += aliases.map { SSHConfigHost(alias: $0) }
            case "match":
                block = hosts.count..<hosts.count
            case "hostname":
                for index in block where hosts[index].hostName == nil { hosts[index].hostName = words[1] }
            case "user":
                for index in block where hosts[index].user == nil { hosts[index].user = words[1] }
            case "port":
                for index in block where hosts[index].port == nil { hosts[index].port = words[1] }
            default:
                continue
            }
        }
        var seen: Set<String> = []
        return hosts.filter { seen.insert($0.alias).inserted }
    }
}

/// Everything the sidebar lists. Shared by every window.
@MainActor
@Observable
final class SSHProfiles {
    private static let configFile = FileManager.default.homeDirectoryForCurrentUser.appending(path: ".ssh/config")

    private(set) var saved = Preferences.sshProfiles
    private(set) var hidden = Preferences.hiddenSSHHosts
    private(set) var configError: String?
    private var configHosts: [SSHConfigHost] = []

    /// Includes hidden logins, so that hiding one does not rename the rest.
    var machines: [SSHMachine] {
        let hosts = configHosts.filter { !$0.isGitOnly }
        return SSHMachine.group(
            saved.map { SSHLogin(source: .saved($0)) } + hosts.map { SSHLogin(source: .config($0)) })
    }

    /// The machine's name in the sidebar, or the host when it is not one of them.
    func machineName(for target: SSHTarget) -> String {
        machines.first { $0.matches(target) }?.name ?? target.host
    }

    func isHidden(_ login: SSHLogin) -> Bool {
        if case .config(let host) = login.source { return hidden.contains(host.alias) }
        return false
    }

    /// Picks up edits to ~/.ssh/config. Term never writes to that file.
    func reloadConfig() {
        var hosts: [SSHConfigHost] = []
        var problem: String?
        if FileManager.default.fileExists(atPath: Self.configFile.path) {
            do {
                hosts = SSHConfigHost.parse(try String(contentsOf: Self.configFile, encoding: .utf8))
            } catch {
                problem = "Could not read ~/.ssh/config: \(error.localizedDescription)"
            }
        }
        if hosts != configHosts { configHosts = hosts }
        if problem != configError { configError = problem }
    }

    /// Adds the profile, or replaces the one with the same ID.
    func save(_ profile: SSHProfile) {
        if let index = saved.firstIndex(where: { $0.id == profile.id }) {
            saved[index] = profile
        } else {
            saved.append(profile)
        }
        Preferences.sshProfiles = saved
    }

    func delete(_ profile: SSHProfile) {
        saved.removeAll { $0.id == profile.id }
        Preferences.sshProfiles = saved
    }

    func setHidden(_ isHidden: Bool, alias: String) {
        if isHidden { hidden.insert(alias) } else { hidden.remove(alias) }
        Preferences.hiddenSSHHosts = hidden
    }
}
