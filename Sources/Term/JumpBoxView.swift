import AppKit
import SwiftUI

/// A session to go to, or a machine to connect to.
struct JumpEntry: Identifiable {
    let id = UUID()
    let name: String
    let detail: String
    let place: String
    /// Nil for a machine.
    let color: NSColor?
    let action: () -> Void

    func matches(_ words: [Substring]) -> Bool {
        words.allSatisfy { "\(name) \(detail) \(place)".localizedCaseInsensitiveContains($0) }
    }
}

/// The search box over the terminal. Type to filter, then use the arrow keys and Return.
struct JumpBoxView: View {
    let entries: [JumpEntry]
    /// Closes the box and gives the keyboard back to the terminal.
    let cancel: () -> Void

    @State private var query = ""
    @State private var index = 0

    private var matches: [JumpEntry] {
        let words = query.split(separator: " ")
        return entries.filter { $0.matches(words) }
    }

    var body: some View {
        let matches = matches
        ZStack(alignment: .top) {
            Color.clear.contentShape(.rect).onTapGesture(perform: cancel)
            VStack(spacing: 6) {
                TextField("", text: $query, prompt: Text("Jump to a session or machine"))
                    .textFieldStyle(.plain)
                    .font(.system(size: 14))
                    .foregroundStyle(Color(nsColor: Theme.text))
                    .padding(.horizontal, 10)
                    .frame(height: 32)
                    .onSubmit { if matches.indices.contains(index) { choose(matches[index]) } }
                    .onKeyPress(.downArrow) { move(1, matches.count) }
                    .onKeyPress(.upArrow) { move(-1, matches.count) }
                    .onExitCommand(perform: cancel)
                if matches.isEmpty {
                    Text("Nothing matches")
                        .font(.system(size: 12))
                        .foregroundStyle(Color(nsColor: Theme.secondaryText))
                        .frame(height: 30)
                } else {
                    list(matches)
                }
            }
            .padding(8)
            .frame(maxWidth: 420)
            .background(Color(nsColor: Theme.panel), in: .rect(cornerRadius: 12))
            .overlay { RoundedRectangle(cornerRadius: 12).strokeBorder(Color(nsColor: Theme.buttonHover), lineWidth: 0.5) }
            .shadow(color: .black.opacity(0.35), radius: 18, y: 8)
            .padding(16)
        }
        .onChange(of: query) { index = 0 }
    }

    private func list(_ matches: [JumpEntry]) -> some View {
        ScrollViewReader { proxy in
            ScrollView {
                VStack(spacing: 0) {
                    ForEach(Array(matches.enumerated()), id: \.element.id) { offset, entry in
                        JumpRow(entry: entry, isSelected: offset == index) { choose(entry) }
                            .onHover { if $0 { index = offset } }
                    }
                }
            }
            .scrollIndicators(.never)
            .frame(height: min(CGFloat(matches.count) * JumpRow.height, 8 * JumpRow.height))
            .onChange(of: index) { if matches.indices.contains(index) { proxy.scrollTo(matches[index].id) } }
        }
    }

    private func move(_ offset: Int, _ count: Int) -> KeyPress.Result {
        if count > 0 { index = (index + offset + count) % count }
        return .handled
    }

    private func choose(_ entry: JumpEntry) {
        cancel()
        entry.action()
    }
}

private struct JumpRow: View {
    static let height: CGFloat = 32

    let entry: JumpEntry
    let isSelected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if let color = entry.color {
                    Circle().fill(Color(nsColor: color)).frame(width: 6, height: 6).frame(width: 12)
                } else {
                    Image(systemName: "arrow.up.right").font(.system(size: 9, weight: .medium)).frame(width: 12)
                }
                Text(entry.name).font(.system(size: 13)).foregroundStyle(Color(nsColor: Theme.text))
                Text(entry.detail).font(.system(size: 11))
                Spacer(minLength: 8)
                Text(entry.place).font(.system(size: 11))
            }
            .foregroundStyle(Color(nsColor: Theme.secondaryText))
            .lineLimit(1)
            .truncationMode(.middle)
            .padding(.horizontal, 8)
            .frame(height: Self.height)
            .background(isSelected ? Color(nsColor: Theme.raised) : .clear, in: .rect(cornerRadius: 7))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

final class JumpBoxHostingView: NSHostingView<JumpBoxView> {
    /// SwiftUI ignores a request for focus made while the view is being added, so this finds the field itself.
    func takeKeyboard() {
        layoutSubtreeIfNeeded()
        if let field = Self.textField(in: self) { window?.makeFirstResponder(field) }
    }

    private static func textField(in view: NSView) -> NSTextField? {
        for subview in view.subviews {
            if let field = subview as? NSTextField, field.isEditable { return field }
            if let field = textField(in: subview) { return field }
        }
        return nil
    }
}
