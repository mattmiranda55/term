import AppKit
import SwiftUI

/// The row at the top of the overlay: its tabs, a button for a new one, and one that turns a tab into a window.
struct OverlayStripView: View {
    static let height: CGFloat = 34

    let sessions: SessionList
    let select: (Tab) -> Void
    let close: (Tab) -> Void
    let add: () -> Void
    let popOut: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            ForEach(sessions.items) { item in
                OverlayTabPill(
                    item: item, isSelected: item.id == sessions.focused,
                    select: { select(item.pane.tab!) }, close: { close(item.pane.tab!) })
            }
            StripButton(title: "New Tab", systemImage: "plus", action: add)
            StripButton(title: "Open as a Window", systemImage: "macwindow.on.rectangle", action: popOut)
        }
        .padding(.horizontal, 10)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct OverlayTabPill: View {
    let item: SessionItem
    let isSelected: Bool
    let select: () -> Void
    let close: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: select) {
            HStack(spacing: 6) {
                marker.frame(width: 10, height: 10)
                Text(item.name)
                    .font(.system(size: 12))
                    .lineLimit(1)
                    .truncationMode(.middle)
                    .foregroundStyle(Color(nsColor: textColor))
                if let status = item.status, status.isNews {
                    Text(status.label)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Color(nsColor: status.color))
                        .fixedSize()
                }
            }
            .padding(.leading, 8)
            .padding(.trailing, 11)
            .frame(height: 24)
            .background(background, in: .rect(cornerRadius: 7))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .overlay(alignment: .leading) {
            if isHovered {
                Button(action: close) {
                    Image(systemName: "xmark")
                        .font(.system(size: 8, weight: .semibold))
                        .foregroundStyle(Color(nsColor: Theme.text))
                        .frame(width: 18, height: 24)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .padding(.leading, 4)
                .accessibilityLabel("Close \(item.name)")
            }
        }
        .onHover { isHovered = $0 }
        .help(item.status?.message ?? item.location)
        .accessibilityLabel(item.accessibilityName)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    /// The close button takes the marker's place under the pointer, so the tab keeps its width.
    private var marker: some View {
        Circle()
            .fill(Color(nsColor: item.color))
            .frame(width: 6, height: 6)
            .opacity(isHovered ? 0 : 1)
    }

    private var textColor: NSColor {
        if item.state == .remote { return Theme.connectedText }
        return isSelected ? Theme.text : Theme.secondaryText
    }

    private var background: Color {
        if isSelected { return Color(nsColor: Theme.raised) }
        return isHovered ? Color(nsColor: Theme.rowHover).opacity(0.7) : .clear
    }
}

private struct StripButton: View {
    let title: String
    let systemImage: String
    let action: () -> Void
    @State private var isHovered = false

    var body: some View {
        Button(action: action) {
            Image(systemName: systemImage)
                .font(.system(size: 11, weight: .medium))
                .foregroundStyle(Color(nsColor: isHovered ? Theme.text : Theme.secondaryText))
                .frame(width: 26, height: 24)
                .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { isHovered = $0 }
        .accessibilityLabel(title)
        .help(title)
    }
}

/// Clicking a tab must not take the keyboard away from the terminal, and must work when another app has it.
final class OverlayStripHostingView: NSHostingView<OverlayStripView> {
    override var acceptsFirstResponder: Bool { false }
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
}
