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

    private var connectedProfile: SSHProfile? { current.value.flatMap(profiles.savedProfile) }

    private var connectedHost: SSHConfigHost? {
        connectedProfile == nil ? current.value.flatMap(profiles.configHost) : nil
    }

    /// The connected host is left out, because it is shown at the top instead.
    private var configHosts: [SSHConfigHost] {
        profiles.visibleConfigHosts(includingHidden: showsHidden).filter { $0 != connectedHost }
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

            if let target = current.value {
                VStack(alignment: .leading, spacing: 2) {
                    caption("Connected")
                    connectedRow(target)
                }
                .padding(.horizontal, 4)
                .padding(.bottom, 8)
                Divider()
            }

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 1) {
                    ForEach(profiles.saved.filter { $0 != connectedProfile }) { savedRow($0) }
                    if !configHosts.isEmpty {
                        caption("From SSH config").padding(.top, 8)
                    }
                    ForEach(configHosts) { configRow($0) }
                    if let error = profiles.configError {
                        Text(error).font(.caption).foregroundStyle(.red).padding(8)
                    }
                    if profiles.saved.isEmpty, configHosts.isEmpty, current.value == nil {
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

    private func caption(_ text: String) -> some View {
        Text(text).font(.caption).foregroundStyle(.secondary).padding(.horizontal, 8)
    }

    @ViewBuilder
    private func connectedRow(_ target: SSHTarget) -> some View {
        if let connectedProfile {
            savedRow(connectedProfile, isConnected: true)
        } else if let connectedHost {
            configRow(connectedHost, isConnected: true)
        } else {
            SidebarRow(name: target.host, address: target.address, isConnected: true, action: nil)
        }
    }

    private func savedRow(_ profile: SSHProfile, isConnected: Bool = false) -> some View {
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

    private func configRow(_ host: SSHConfigHost, isConnected: Bool = false) -> some View {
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
