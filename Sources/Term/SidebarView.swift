import SwiftUI

/// The floating panel of SSH machines on the left of a window.
struct SidebarView: View {
    static let width: CGFloat = 236

    enum Placement {
        case tab, split
    }

    let profiles: SSHProfiles
    let activity: SSHActivity
    let connect: (SSHConnection, Placement) -> Void

    @State private var editing: SSHProfile?
    @State private var deleting: SSHProfile?
    @State private var showsHidden = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private enum Item: Identifiable {
        case local
        /// Connected to, but not one of the machines.
        case unlisted(SSHTarget)
        case machine(SSHMachine)

        var id: String {
            switch self {
            case .local: "local"
            case .unlisted: "unlisted"
            case .machine(let machine): machine.id
            }
        }
    }

    /// One flat list with the current place first, so that a machine slides between the card and its row.
    private var items: [Item] {
        let machines = profiles.machines
        let current: Item
        if let target = activity.focused {
            if let machine = machines.first(where: { $0.matches(target) }) {
                let login = machine.login(for: target)
                current = .machine(machine.keeping { isShown($0) || $0 == login })
            } else {
                current = .unlisted(target)
            }
        } else {
            current = .local
        }
        let others = machines.filter { $0.id != current.id }.map { $0.keeping(isShown) }
        return [current] + others.filter { !$0.logins.isEmpty }.map(Item.machine)
    }

    private func isShown(_ login: SSHLogin) -> Bool { showsHidden || !profiles.isHidden(login) }

    var body: some View {
        let items = items
        VStack(alignment: .leading, spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(items) { row($0, isCurrent: $0.id == items[0].id) }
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
                    }
                }
                .animation(reduceMotion ? nil : .smooth(duration: 0.25), value: items.map(\.id))
            }
            .scrollIndicators(.never)
            PanelButton(title: "Add machine", systemImage: "plus") { editing = SSHProfile() }
                .padding(.top, 4)
        }
        .padding(8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Color(nsColor: Theme.panel), in: .rect(cornerRadius: 12))
        .padding([.leading, .bottom], 12)
        .sheet(item: $editing) { SSHProfileEditor(profile: $0, save: profiles.save) }
        .alert("Delete \(deleting?.name ?? "")?", isPresented: isDeleting, presenting: deleting) { profile in
            Button("Delete", role: .destructive) { profiles.delete(profile) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("This removes the profile from Term. Open connections stay open.")
        }
    }

    private var isDeleting: Binding<Bool> {
        Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } })
    }

    private func row(_ item: Item, isCurrent: Bool) -> some View {
        Group {
            switch item {
            case .local:
                MachineRow(name: "This Mac", isCurrent: isCurrent, isRemote: false) { CardNote(text: "Local shell") }
            case .unlisted(let target):
                MachineRow(name: target.host, isCurrent: isCurrent) { CardNote(text: target.address) }
            case .machine(let machine):
                MachineRow(
                    name: machine.name, isCurrent: isCurrent, isOpen: activity.open.contains(where: machine.matches)
                ) {
                    logins(of: machine, current: isCurrent ? activity.focused : nil)
                }
                .contextMenu {
                    ForEach(machine.logins) { login in
                        if machine.logins.count == 1 { menuItems(login) } else { Menu(login.label) { menuItems(login) } }
                    }
                }
            }
        }
        .padding(.bottom, isCurrent ? 6 : 0)
        .background(isCurrent ? Color(nsColor: Theme.panel) : .clear)
        // Keeps the card in view while the list scrolls under it.
        .visualEffect { content, proxy in
            content.offset(y: isCurrent ? max(0, -proxy.frame(in: .scrollView).minY) : 0)
        }
        .zIndex(isCurrent ? 1 : 0)
    }

    @ViewBuilder
    private func logins(of machine: SSHMachine, current target: SSHTarget?) -> some View {
        let current = target.flatMap(machine.login)
        HStack(spacing: 4) {
            if let target, current == nil {
                CardNote(text: target.user.isEmpty ? "other login" : target.user)
            }
            if machine.logins.count > 3 {
                if let current { CardNote(text: current.label) }
                Menu("\(machine.logins.count) logins") {
                    ForEach(machine.logins) { login in Menu(login.label) { menuItems(login) } }
                }
                .controlSize(.small)
                .fixedSize()
            } else {
                ForEach(machine.logins) { login in
                    LoginButton(login: login, isCurrent: login == current, isDimmed: profiles.isHidden(login)) {
                        connect(login.connection, .tab)
                    }
                    .contextMenu { menuItems(login) }
                }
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

/// A machine in the list, or the card at the top when it is the current one.
private struct MachineRow<Detail: View>: View {
    let name: String
    let isCurrent: Bool
    var isRemote = true
    var isOpen = false
    @ViewBuilder let detail: Detail
    @State private var isHovered = false

    var body: some View {
        // Swapping the layout keeps the name and buttons, so they move instead of being redrawn.
        let layout = isCurrent
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout(spacing: 6))
        layout {
            Text(name)
                .font(.system(size: isCurrent ? 16 : 12, weight: isCurrent ? .medium : .regular))
                .foregroundStyle(Color(nsColor: isCurrent && isRemote ? Theme.connectedText : Theme.text))
                .lineLimit(1)
                .truncationMode(.middle)
                .frame(minWidth: 50, maxWidth: .infinity, alignment: .leading)
                .help(name)
            detail
        }
        .padding(.leading, isCurrent ? 11 : 19)
        .padding(.trailing, isCurrent ? 11 : 5)
        .padding(.vertical, isCurrent ? 9 : 0)
        .frame(minHeight: isCurrent ? 62 : 33)
        .overlay(alignment: .leading) {
            Circle()
                .fill(Color(nsColor: Theme.open))
                .frame(width: 6, height: 6)
                .padding(.leading, 7)
                .opacity(isOpen && !isCurrent ? 1 : 0)
        }
        .background(background, in: .rect(cornerRadius: 8))
        .contentShape(.rect)
        .onHover { isHovered = $0 }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(isCurrent ? "\(name), current" : isOpen ? "\(name), open in this window" : name)
    }

    private var background: Color {
        if isCurrent { return Color(nsColor: isRemote ? Theme.connected : Theme.raised) }
        return isHovered ? Color(nsColor: Theme.rowHover) : .clear
    }
}

private struct CardNote: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 11))
            .foregroundStyle(Color(nsColor: Theme.text))
            .lineLimit(1)
            .truncationMode(.middle)
            .frame(height: 19)
            .help(text)
    }
}

private struct LoginButton: View {
    let login: SSHLogin
    let isCurrent: Bool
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
                .overlay {
                    RoundedRectangle(cornerRadius: 6)
                        .strokeBorder(Color(nsColor: Theme.connectedText), lineWidth: isCurrent ? 1.5 : 0)
                }
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .opacity(isDimmed ? 0.5 : 1)
        .onHover { isHovered = $0 }
        .accessibilityValue(isCurrent ? "Current" : "")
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
