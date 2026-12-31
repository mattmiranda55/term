import AppKit
import Observation
import TerminalInterface

/// One terminal, as the sidebar, the strips of tabs and the jump box show it.
@MainActor
struct SessionItem: Identifiable, Equatable {
    enum State {
        case ready, running, remote

        @MainActor var color: NSColor {
            switch self {
            case .ready: Theme.open
            case .running: Theme.running
            case .remote: Theme.connectedText
            }
        }
    }

    let pane: PaneView
    /// The folder, or the machine when its folder is not known.
    let name: String
    /// The running program or the git branch. Empty when there is neither.
    let detail: String
    /// The whole path or address.
    let location: String
    let state: State
    let status: ProgramStatus?
    let target: SSHTarget?
    fileprivate let remoteFolder: String?

    nonisolated var id: ObjectIdentifier { ObjectIdentifier(pane) }

    nonisolated static func == (a: SessionItem, b: SessionItem) -> Bool {
        a.pane === b.pane && a.name == b.name && a.detail == b.detail && a.location == b.location
            && a.state == b.state && a.status == b.status && a.target == b.target && a.remoteFolder == b.remoteFolder
    }

    /// What the program says it is doing counts for more than that it is running.
    var color: NSColor { status?.color ?? state.color }

    var accessibilityName: String {
        if let status { return "\(name), \(status.appName) \(status.label)" }
        return switch state {
        case .ready: name
        case .running: "\(name), running \(detail)"
        case .remote: "\(name), connected"
        }
    }
}

@MainActor
extension ProgramStatus {
    var color: NSColor {
        switch state {
        case .idle, .done: Theme.open
        case .working: Theme.running
        case .blocked: Theme.attention
        case .error: Theme.failed
        }
    }

    var label: String {
        switch state {
        case .idle: "ready"
        case .working: "working"
        case .done: "done"
        case .blocked: "needs you"
        case .error: "stopped"
        }
    }

    /// An idle program is only named, because there is nothing to say about it.
    var detail: String { state == .idle ? appName : label }

    /// The user has something to do or to look at.
    var isNews: Bool { state.urgency >= State.done.urgency }

    var appName: String { app == "claude-code" ? "Claude" : app ?? "Program" }
}

extension ProgramStatus.State {
    var urgency: Int {
        switch self {
        case .idle: 0
        case .working: 1
        case .done: 2
        case .error: 3
        case .blocked: 4
        }
    }
}

extension [SessionItem] {
    /// The sessions with something for the user, in the order to visit them: the most urgent first, then the one that
    /// has waited longest. Starts after the one the user is in, so going to the first one again and again visits all.
    @MainActor var waiting: [SessionItem] {
        let sorted = filter { $0.status?.isNews == true }.sorted {
            let (a, b) = ($0.status!.state.urgency, $1.status!.state.urgency)
            return a == b ? $0.pane.statusSince < $1.pane.statusSince : a > b
        }
        guard let current = sorted.firstIndex(where: \.pane.hasKeyboard) else { return sorted }
        return Array(sorted[(current + 1)...] + sorted[...current])
    }
}

/// The terminals in one window or in the overlay.
@MainActor
@Observable
final class SessionList {
    private(set) var items: [SessionItem] = []
    private(set) var focused: ObjectIdentifier?
    @ObservationIgnored private let machineName: (SSHTarget) -> String

    init(machineName: @escaping (SSHTarget) -> String) {
        self.machineName = machineName
    }

    /// Assigning equal values would redraw everything for nothing.
    func update(_ panes: [PaneView], focused pane: PaneView?) {
        let new = panes.map(item)
        if new != items { items = new }
        let id = pane.map(ObjectIdentifier.init)
        if id != focused { focused = id }
    }

    func item(for pane: PaneView) -> SessionItem? { items.first { $0.pane === pane } }

    private func item(_ pane: PaneView) -> SessionItem {
        let old = items.first { $0.pane === pane }
        let program = pane.session.runningProgram
        pane.refreshStatus(runningProgram: program)
        let status = pane.status
        if let target = pane.sshTarget() {
            // Only the title tells where a shell on another machine is, and a running command replaces it.
            let folder = (program == "ssh" ? Self.remoteFolder(in: pane.title) : nil)
                ?? (old?.target == target ? old?.remoteFolder : nil)
            let machine = machineName(target)
            let name = folder.map(Self.lastPart) ?? "~"
            return SessionItem(
                pane: pane, name: name == "~" ? machine : name, detail: status?.detail ?? "",
                location: folder.map { "\(target.address):\($0)" } ?? target.address,
                state: .remote, status: status, target: target, remoteFolder: folder)
        }
        // Some programs, such as sudo, do not let their folder be read. The old one stays until they end.
        let path = pane.session.workingDirectory ?? (old?.target == nil ? old?.location : nil)
        return SessionItem(
            pane: pane, name: path.map(Self.folderName) ?? "Shell",
            detail: status?.detail ?? program ?? path.flatMap(Self.gitBranch) ?? "", location: path ?? "",
            state: program == nil ? .ready : .running, status: status, target: nil, remoteFolder: nil)
    }

    private static func folderName(_ path: String) -> String {
        path == NSHomeDirectory() ? "~" : lastPart(path)
    }

    private static func lastPart(_ path: String) -> String { (path as NSString).lastPathComponent }

    /// Most shells put `user@host:folder` in the title.
    private static func remoteFolder(in title: String) -> String? {
        guard let match = title.firstMatch(of: #/[^\s@]+@([^\s:@]+):\s*(\S.*)$/#) else { return nil }
        // A shell that sets no title leaves this Mac's own there.
        let localHost = ProcessInfo.processInfo.hostName.split(separator: ".").first ?? ""
        if match.1.split(separator: ".").first?.lowercased() == localHost.lowercased() { return nil }
        return String(match.2)
    }

    /// Reads the branch from git's files, because starting git every second would be slow.
    private static func gitBranch(_ path: String) -> String? {
        var folder = URL(filePath: path)
        while true {
            let git = folder.appending(path: ".git")
            if let head = try? String(contentsOf: git.appending(path: "HEAD"), encoding: .utf8) { return branch(head) }
            // In a worktree, .git is a file that says where the real folder is.
            if let link = try? String(contentsOf: git, encoding: .utf8), link.hasPrefix("gitdir: ") {
                let target = link.dropFirst(8).trimmingCharacters(in: .whitespacesAndNewlines)
                let real = URL(filePath: target, relativeTo: folder.appending(path: "/"))
                return (try? String(contentsOf: real.appending(path: "HEAD"), encoding: .utf8)).map(branch)
            }
            if folder.path == "/" { return nil }
            folder.deleteLastPathComponent()
        }
    }

    private static func branch(_ head: String) -> String {
        let head = head.trimmingCharacters(in: .whitespacesAndNewlines)
        let prefix = "ref: refs/heads/"
        return head.hasPrefix(prefix) ? String(head.dropFirst(prefix.count)) : String(head.prefix(7))
    }
}
