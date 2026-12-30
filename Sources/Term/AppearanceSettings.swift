import AppKit
import SwiftUI
import TerminalInterface

/// Themes, colors, font and cursor. Every change shows right away in the open terminals.
struct AppearanceSettings: View {
    @Bindable private var look = Look.shared
    @State private var fonts = Self.fixedWidthFonts()

    private var theme: ColorTheme { ColorTheme.named(look.options.theme) }

    var body: some View {
        Form {
            Section("Theme") {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 12), count: 4), spacing: 12) {
                    ForEach(ColorTheme.all) { theme in
                        ThemeCard(theme: theme, isSelected: theme.id == look.options.theme) { pick(theme) }
                    }
                }
                .padding(.vertical, 4)
            }
            Section("Your own colors") {
                ColorPicker("Background", selection: color(\.background, look.options.backgroundInUse), supportsOpacity: false)
                ColorPicker("Text", selection: color(\.text, look.options.textInUse), supportsOpacity: false)
                ColorPicker("Cursor", selection: color(\.cursor, look.options.cursorInUse), supportsOpacity: false)
                if look.options.hasCustomColors {
                    Button("Use the theme's colors") { pick(theme) }
                }
            }
            Section("Text and cursor") {
                Picker("Font", selection: $look.options.fontFamily) {
                    ForEach(fonts, id: \.self) { Text($0).tag($0) }
                }
                Stepper(value: $look.options.fontSize, in: Look.fontSizes) {
                    LabeledContent("Size") { Text("\(look.options.fontSize) pt").monospacedDigit() }
                }
                Picker("Cursor shape", selection: $look.options.cursorShape) {
                    Text("Block").tag(TerminalSettings.CursorShape.block)
                    Text("Bar").tag(TerminalSettings.CursorShape.bar)
                    Text("Underline").tag(TerminalSettings.CursorShape.underline)
                }
                .pickerStyle(.segmented)
            }
        }
        .formStyle(.grouped)
    }

    /// Also drops custom colors, so that a theme always looks like its card.
    private func pick(_ theme: ColorTheme) {
        var options = look.options
        options.theme = theme.id
        options.background = nil
        options.text = nil
        options.cursor = nil
        look.options = options
    }

    private func color(_ path: WritableKeyPath<LookOptions, String?>, _ inUse: String) -> Binding<Color> {
        Binding {
            Color(nsColor: NSColor(hex: inUse))
        } set: {
            look.options[keyPath: path] = NSColor($0).hex
        }
    }

    /// Includes the current font even when it is not installed, so the picker is never blank.
    private static func fixedWidthFonts() -> [String] {
        let manager = NSFontManager.shared
        let names = manager.availableFontNames(with: .fixedPitchFontMask) ?? []
        let families = Set(names.compactMap { NSFont(name: $0, size: 12)?.familyName }).filter { !$0.hasPrefix(".") }
        return families.union([Look.shared.options.fontFamily]).sorted()
    }
}

/// A small terminal in the theme's colors.
private struct ThemeCard: View {
    let theme: ColorTheme
    let isSelected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 5) {
                VStack(alignment: .leading, spacing: 7) {
                    HStack(spacing: 4) {
                        Text("~").foregroundStyle(color(theme.palette[4]))
                        Text("ls").foregroundStyle(color(theme.text))
                        Rectangle().fill(color(theme.cursor)).frame(width: 5, height: 11)
                    }
                    .font(.system(size: 11, design: .monospaced))
                    HStack(spacing: 4) {
                        ForEach(1..<7) { Circle().fill(color(theme.palette[$0])).frame(width: 7, height: 7) }
                    }
                }
                .padding(9)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(color(theme.background), in: .rect(cornerRadius: 8))
                .overlay {
                    RoundedRectangle(cornerRadius: 8)
                        .strokeBorder(isSelected ? Color.accentColor : .primary.opacity(0.15), lineWidth: isSelected ? 2.5 : 1)
                }
                Text(theme.name)
                    .font(.system(size: 11, weight: isSelected ? .medium : .regular))
                    .foregroundStyle(isSelected ? .primary : .secondary)
                    .lineLimit(1)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(theme.name)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    private func color(_ hex: String) -> Color { Color(nsColor: NSColor(hex: hex)) }
}
