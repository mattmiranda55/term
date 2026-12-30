import SwiftUI

/// Every session in the window, grouped by the machine it is on.
struct SidebarView: View {
    static let width: CGFloat = 212

    enum Placement {
        case tab, split
    }

    let profiles: SSHProfiles
    let sessions: SessionList
    let show: (PaneView) -> Void
    let close: (PaneView) -> Void
    let newTab: () -> Void
    let connect: (SSHConnection, Placement) -> Void

    @State private var editing: SSHProfile?
    @State private var deleting: SSHProfile?
    @State private var showsHidden = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private struct Group: Identifiable {
        let id: String
        let name: String
        /// Nil for this Mac, and for a host that is not one of the machines.
        var machine: SSHMachine?
        let items: [SessionItem]
    }

    /// This Mac, the machines in their own order, then hosts that are not one of them. Nothing moves when you connect.
    private var groups: [Group] {
        var remote = sessions.items.filter { $0.target != nil }
        var groups = [Group(id: "local", name: "This Mac", items: sessions.items.filter { $0.target == nil })]
        for machine in profiles.machines {
            let items = remote.filter { machine.matches($0.target!) }
            remote.removeAll { machine.matches($0.target!) }
            let shown = machine.keeping { showsHidden || !profiles.isHidden($0) }
            if items.isEmpty && shown.logins.isEmpty { continue }
            groups.append(Group(id: machine.id, name: machine.name, machine: shown, items: items))
        }
        for item in remote where !groups.contains(where: { $0.id == "host \(item.target!.host)" }) {
            let host = item.target!.host
            groups.append(Group(id: "host \(host)", name: host, items: remote.filter { $0.target!.host == host }))
        }
        return groups
    }

    var body: some View {
        let groups = groups
        VStack(alignment: .leading, spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(groups) { group in
                        header(group)
                            .padding(.top, group.id == "local" ? 0 : 8)
                        ForEach(group.items) { item in
                            SessionRow(
                                item: item, name: item.name == group.name ? "~" : item.name, detail: detail(item),
                                isSelected: item.id == sessions.focused,
                                show: { show(item.pane) }, close: { close(item.pane) })
                        }
                    }
                    if let error = profiles.configError {
                        Text(error).font(.caption).foregroundStyle(.red).padding(8)
                    }
                    if profiles.machines.isEmpty {
                        Text("No machines yet. Add one below, or add hosts to ~/.ssh/config.")
                            .font(.caption)
                            .foregroundStyle(Color(nsColor: Theme.secondaryText))
                            .padding(8)
                    }
                    if !profiles.hidden.isEmpty {
                        PanelButton(title: showsHidden ? "Leave out hidden logins" : "Show hidden logins") {
                            showsHidden.toggle()
                        }
                        .padding(.top, 8)
                    }
                }
                .animation(reduceMotion ? nil : .smooth(duration: 0.2), value: groups.map { $0.items.map(\.id) })
            }
            .scrollIndicators(.never)
            PanelButton(title: "Add machine", systemImage: "plus") { editing = SSHProfile() }
                .padding(.top, 4)
        }
        .padding(8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .sheet(item: $editing) { SSHProfileEditor(profile: $0, save: profiles.save) }
        .alert("Delete \(deleting?.name ?? "")?", isPresented: isDeleting, presenting: deleting) { profile in
            Button("Delete", role: .destructive) { profiles.delete(profile) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("This removes the profile from Term. Open connections stay open.")
        }
    }

    /// The login for a session on another machine, or what a local one is doing.
    private func detail(_ item: SessionItem) -> String {
        guard let target = item.target, item.status == nil else { return item.detail }
        if !target.user.isEmpty { return target.user }
        return profiles.machines.lazy.compactMap { $0.login(for: target)?.label }.first ?? ""
    }

    private var isDeleting: Binding<Bool> {
        Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } })
    }

    @ViewBuilder
    private func header(_ group: Group) -> some View {
        if let machine = group.machine {
            let only = machine.logins.count == 1 ? machine.logins[0] : nil
            GroupHeader(name: group.name, isRemote: true, isOpen: !group.items.isEmpty, action: {
                if let item = group.items.first { show(item.pane) } else if let only { connect(only.connection, .tab) }
            }) {
                if let only {
                    AddButton(help: "Connect to \(only.connection.name) in a new tab (\(only.address))") {
                        connect(only.connection, .tab)
                    }
                } else if machine.logins.count > 3 {
                    Menu("\(machine.logins.count) logins") {
                        ForEach(machine.logins) { login in Menu(login.label) { menuItems(login) } }
                    }
                    .controlSize(.small)
                    .fixedSize()
                } else {
                    ForEach(machine.logins) { login in
                        LoginButton(login: login, isDimmed: profiles.isHidden(login)) { connect(login.connection, .tab) }
                            .contextMenu { menuItems(login) }
                    }
                }
            }
            .contextMenu {
                ForEach(machine.logins) { login in
                    if only != nil { menuItems(login) } else { Menu(login.label) { menuItems(login) } }
                }
            }
        } else {
            GroupHeader(name: group.name, isRemote: group.id != "local", isOpen: !group.items.isEmpty, action: {
                if let item = group.items.first { show(item.pane) } else { newTab() }
            }) {
                if group.id == "local" { AddButton(help: "New tab on this Mac", action: newTab) }
            }
        }
    }

    @ViewBuilder
    private func menuItems(_ login: SSHLogin) -> some View {
        Button("Connect in New Tab") { connect(login.connection, .tab) }
        Button("Connect in Split") { connect(login.connection, .split) }
        Divider()
        switch login.source {
        case .saved(let profile):
            Button("Edit...") { editing = profile }
            Button("Delete...") { deleting = profile }
        case .config(let host):
            let isHidden = profiles.isHidden(login)
            Button(isHidden ? "Show in Sidebar" : "Hide from Sidebar") {
                profiles.setHidden(!isHidden, alias: host.alias)
            }
        }
    }
}

/// A machine's name. Clicking it goes to its first session, or connects when there is none.
private struct GroupHeader<Buttons: View>: View {
    let name: String
    let isRemote: Bool
    let isOpen: Bool
    let action: () -> Void
    @ViewBuilder let buttons: Buttons

    var body: some View {
        HStack(spacing: 4) {
            Button(action: action) {
                Text(name)
                    .font(.system(size: 12, weight: isOpen ? .medium : .regular))
                    .foregroundStyle(Color(nsColor: isRemote && isOpen ? Theme.connectedText : Theme.secondaryText))
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .frame(height: 26)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .help(name)
            buttons
        }
        .padding(.leading, 8)
        .padding(.trailing, 4)
    }
}

private struct AddButton: View {
    let help: String
    let action: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: "plus")
                .font(.system(size: 10, weight: .medium))
                .foregroundStyle(Color(nsColor: isHovered ? Theme.text : Theme.secondaryText))
                .frame(width: 20, height: 20)
                .background(isHovered ? Color(nsColor: Theme.panel) : .clear, in: .rect(cornerRadius: 5))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .accessibilityLabel(help)
        .help(help)
    }
}

private struct SessionRow: View {
    let item: SessionItem
    let name: String
    let detail: String
    let isSelected: Bool
    let show: () -> Void
    let close: () -> Void
    @State private var isHovered = false

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 8) {
                Circle()
                    .fill(Color(nsColor: item.color))
                    .frame(width: 6, height: 6)
                Text(name)
                    .font(.system(size: 12))
                    .foregroundStyle(Color(nsColor: item.state == .remote ? Theme.connectedText : Theme.text))
                    .layoutPriority(1)
                Spacer(minLength: 4)
                Text(detail)
                    .font(.system(size: 11, weight: item.status?.isNews == true ? .medium : .regular))
                    .foregroundStyle(Color(nsColor: item.status?.isNews == true ? item.color : Theme.secondaryText))
                    .opacity(isHovered ? 0 : 1)
            }
            .truncationMode(.middle)
            if let request {
                Text(request)
                    .font(.system(size: 11))
                    .foregroundStyle(Color(nsColor: Theme.secondaryText))
                    .truncationMode(.tail)
                    .padding(.leading, 14)
            }
        }
        .lineLimit(1)
        .padding(.horizontal, 9)
        .frame(height: request == nil ? 28 : 44)
        .background(background, in: .rect(cornerRadius: 7))
        .overlay { SessionMouseArea(pane: item.pane, click: show) }
        .overlay(alignment: .trailing) {
            if isHovered {
                Button(action: close) {
                    Image(systemName: "xmark")
                        .font(.system(size: 9, weight: .medium))
                        .foregroundStyle(Color(nsColor: Theme.text))
                        .frame(width: 28, height: 28)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Close \(name)")
            }
        }
        .onHover { isHovered = $0 }
        .help(request ?? item.location)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(item.accessibilityName)
        .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction(.default, show)
    }

    /// What the program is waiting for.
    private var request: String? { item.status?.state == .blocked ? item.status?.message : nil }

    private var background: Color {
        if isSelected { return Color(nsColor: Theme.raised) }
        return isHovered ? Color(nsColor: Theme.panel) : .clear
    }
}

/// Clicks, and drags that AppKit's drop targets understand, which a SwiftUI drag would not be.
private struct SessionMouseArea: NSViewRepresentable {
    let pane: PaneView
    let click: () -> Void

    func makeNSView(context: Context) -> MouseView { MouseView() }

    func updateNSView(_ view: MouseView, context: Context) {
        view.pane = pane
        view.click = click
    }

    final class MouseView: NSView {
        weak var pane: PaneView?
        var click: (() -> Void)?
        private var mouseDownPoint = NSPoint.zero

        override func mouseDown(with event: NSEvent) { mouseDownPoint = event.locationInWindow }

        override func mouseDragged(with event: NSEvent) {
            guard TabDrag.isFar(event, from: mouseDownPoint), let pane, let tab = pane.tab else { return }
            TabDrag.begin(tab, pane: pane, from: self, event: event)
        }

        /// Selecting here, not on mouse down, keeps the current terminals in view as drop targets.
        override func mouseUp(with event: NSEvent) { click?() }
    }
}

private struct LoginButton: View {
    let login: SSHLogin
    let isDimmed: Bool
    let action: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Text(login.label)
                .font(.system(size: 11))
                .foregroundStyle(Color(nsColor: Theme.text))
                .lineLimit(1)
                .padding(.horizontal, 6)
                .frame(height: 19)
                .background(Color(nsColor: isHovered ? Theme.buttonHover : Theme.button), in: .rect(cornerRadius: 6))
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .opacity(isDimmed ? 0.5 : 1)
        .onHover { isHovered = $0 }
        .help("Open \(login.connection.name) in a new tab (\(login.address))")
    }
}

private struct PanelButton: View {
    let title: String
    var systemImage: String?
    let action: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            HStack(spacing: 5) {
                if let systemImage { Image(systemName: systemImage) }
                Text(title)
            }
            .font(.system(size: 12))
            .foregroundStyle(Color(nsColor: isHovered ? Theme.text : Theme.secondaryText))
            .padding(.horizontal, 7)
            .padding(.vertical, 4)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
    }
}

private struct SSHProfileEditor: View {
    @State var profile: SSHProfile
    let save: (SSHProfile) -> Void
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .trailing, spacing: 0) {
            Form {
                TextField("Name", text: $profile.name)
                TextField("Host", text: $profile.host)
                TextField("User", text: $profile.user, prompt: Text("Optional"))
                TextField("Port", text: $profile.port, prompt: Text("22"))
                Text(profile.problem ?? "Term does not store passwords. ssh asks for one in the terminal if it needs it.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            .formStyle(.grouped)
            HStack {
                Button("Cancel", role: .cancel) { dismiss() }
                    .keyboardShortcut(.cancelAction)
                Button("Save Profile") {
                    save(profile)
                    dismiss()
                }
                .keyboardShortcut(.defaultAction)
                .disabled(profile.problem != nil)
            }
            .padding([.horizontal, .bottom], 20)
        }
        .frame(width: 380, height: 300)
    }
}

/// Clicking the sidebar must not take the keyboard away from the terminal.
final class SidebarHostingView: NSHostingView<SidebarView> {
    override var acceptsFirstResponder: Bool { false }
}
