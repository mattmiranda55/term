import SwiftUI

/// The list of SSH profiles on the left of a window.
struct SidebarView: View {
    static let width: CGFloat = 200

    enum Placement {
        case tab, split
    }

    let profiles: SSHProfiles
    let current: CurrentSSHTarget
    let connect: (SSHConnection, Placement) -> Void

    @State private var editing: SSHProfile?
    @State private var deleting: SSHProfile?
    @State private var showsHidden = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private enum Item: Identifiable, Equatable {
        case saved(SSHProfile)
        case config(SSHConfigHost)
        /// Connected to, but not in either list.
        case unlisted(SSHTarget)
        case configCaption

        var id: String {
            switch self {
            case .saved(let profile): "saved \(profile.id)"
            case .config(let host): "config \(host.alias)"
            case .unlisted: "unlisted"
            case .configCaption: "caption"
            }
        }
    }

    private var connected: Item? {
        guard let target = current.value else { return nil }
        if let profile = profiles.savedProfile(for: target) { return .saved(profile) }
        if let host = profiles.configHost(for: target) { return .config(host) }
        return .unlisted(target)
    }

    /// One flat list with the connected host first, so that a row slides to its new place.
    private var items: [Item] {
        let connected = connected
        let saved = profiles.saved.map(Item.saved).filter { $0 != connected }
        let hosts = profiles.visibleConfigHosts(includingHidden: showsHidden).map(Item.config).filter { $0 != connected }
        return (connected.map { [$0] } ?? []) + saved + (hosts.isEmpty ? [] : [.configCaption] + hosts)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("SSH").font(.headline)
                Spacer()
                Button("Add SSH Profile", systemImage: "plus") { editing = SSHProfile() }
                    .labelStyle(.iconOnly)
                    .buttonStyle(.borderless)
                    .help("Add SSH Profile")
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 8)

            ScrollView {
                VStack(alignment: .leading, spacing: 1) {
                    ForEach(items) { row($0, isConnected: $0 == connected) }
                    if let error = profiles.configError {
                        Text(error).font(.caption).foregroundStyle(.red).padding(8)
                    }
                    if items.isEmpty {
                        Text("No SSH profiles. Press + to add one.")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .padding(8)
                    }
                    if !profiles.hidden.isEmpty {
                        Button(showsHidden ? "Leave out hidden hosts" : "Show hidden hosts") { showsHidden.toggle() }
                            .buttonStyle(.link)
                            .font(.caption)
                            .padding(8)
                    }
                }
                .padding(.horizontal, 4)
                .animation(reduceMotion ? nil : .smooth(duration: 0.25), value: [connected?.id] + items.map(\.id))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(Color(nsColor: .windowBackgroundColor))
        .overlay(alignment: .trailing) { Color(nsColor: .separatorColor).frame(width: 1) }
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

    private func row(_ item: Item, isConnected: Bool) -> some View {
        Group {
            switch item {
            case .saved(let profile): savedRow(profile, isConnected: isConnected)
            case .config(let host): configRow(host, isConnected: isConnected)
            case .unlisted(let target):
                SidebarRow(name: target.host, address: target.address, isConnected: isConnected, action: nil)
            case .configCaption:
                Text("From SSH config")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 8)
                    .padding(.top, 8)
            }
        }
        .background(isConnected ? Color(nsColor: .windowBackgroundColor) : .clear)
        // Keeps the connected host in view while the list scrolls under it.
        .visualEffect { content, proxy in
            content.offset(y: isConnected ? max(0, -proxy.frame(in: .scrollView).minY) : 0)
        }
        .zIndex(isConnected ? 1 : 0)
    }

    private func savedRow(_ profile: SSHProfile, isConnected: Bool) -> some View {
        SidebarRow(name: profile.name, address: profile.address, isConnected: isConnected) {
            connect(profile.connection, .tab)
        }
        .contextMenu {
            connectItems(profile.connection)
            Divider()
            Button("Edit...") { editing = profile }
            Button("Delete...") { deleting = profile }
        }
    }

    private func configRow(_ host: SSHConfigHost, isConnected: Bool) -> some View {
        let isHidden = profiles.hidden.contains(host.alias)
        return SidebarRow(
            name: host.alias, address: host.address, isConnected: isConnected, isDimmed: isHidden && !isConnected
        ) {
            connect(host.connection, .tab)
        }
        .contextMenu {
            connectItems(host.connection)
            Divider()
            Button(isHidden ? "Show in Sidebar" : "Hide from Sidebar") {
                profiles.setHidden(!isHidden, alias: host.alias)
            }
        }
    }

    @ViewBuilder
    private func connectItems(_ connection: SSHConnection) -> some View {
        Button("Connect in New Tab") { connect(connection, .tab) }
        Button("Connect in Split") { connect(connection, .split) }
    }
}

private struct SidebarRow: View {
    let name: String
    let address: String
    var isConnected = false
    var isDimmed = false
    /// Nil for a connected host that has no profile.
    let action: (() -> Void)?
    @State private var isHovered = false

    var body: some View {
        Button { action?() } label: {
            VStack(alignment: .leading, spacing: 1) {
                Text(name).lineLimit(1)
                Text(address).font(.caption).foregroundStyle(isConnected ? .primary : .secondary).lineLimit(1).truncationMode(.middle)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(background, in: .rect(cornerRadius: 6))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .opacity(isDimmed ? 0.5 : 1)
        .onHover { isHovered = $0 }
        .accessibilityValue(isConnected ? "Connected" : "")
        .help(action == nil ? address : "Connect to \(name) in a new tab")
    }

    private var background: Color {
        if isConnected { return .accentColor.opacity(isHovered ? 0.65 : 0.5) }
        return .white.opacity(isHovered ? 0.08 : 0)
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
