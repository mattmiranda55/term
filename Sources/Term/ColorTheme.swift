import Foundation

/// A named set of terminal colors. The colors around the terminal are worked out from these.
struct ColorTheme: Identifiable, Equatable {
    /// Saved in the settings, so it must not change.
    let id: String
    let name: String
    let background: String
    let text: String
    let cursor: String
    let selection: String
    let selectedText: String
    /// The color of names and labels, when that should not be the terminal's text color.
    var labels: String?
    /// The 8 normal colors, then the 8 bright ones: black, red, green, yellow, blue, magenta, cyan, white.
    let palette: [String]

    static func named(_ id: String) -> ColorTheme { all.first { $0.id == id } ?? plain }

    static let all = [plain, light, tokyoNight, dracula, nord, catppuccin, gruvbox, rosePine]

    static let plain = ColorTheme(
        id: "default", name: "Default",
        background: "#242424", text: "#ffffff", cursor: "#d0d0d0",
        selection: "#3f638b", selectedText: "#ffffff",
        palette: [
            "#4a4a4a", "#f2665c", "#5cc46b", "#dcb544", "#5f9ff2", "#c586e8", "#5fbfd6", "#cccccc",
            "#808080", "#ff8a80", "#7fe08c", "#f5d06a", "#8dbcff", "#dda8f7", "#8fdcee", "#ffffff",
        ])

    static let light = ColorTheme(
        id: "light", name: "Light",
        background: "#ffffff", text: "#1f2328", cursor: "#4a4f57",
        selection: "#b6d7ff", selectedText: "#1f2328",
        palette: [
            "#24292f", "#cf222e", "#116329", "#7d5a00", "#0969da", "#8250df", "#1b7c83", "#6e7781",
            "#57606a", "#a40e26", "#1a7f37", "#8f6700", "#218bff", "#a475f9", "#3192aa", "#8c959f",
        ])

    /// Tokyo Night with purple text and a pink cursor.
    static let tokyoNight = ColorTheme(
        id: "tokyo-night", name: "Tokyo Night",
        background: "#24283b", text: "#bb9af7", cursor: "#ff4785",
        selection: "#7aa2f7", selectedText: "#24283b", labels: "#c0caf5",
        palette: [
            "#414868", "#f7768e", "#73daca", "#e0af68", "#7aa2f7", "#bb9af7", "#7dcfff", "#c0caf5",
            "#6a7799", "#ff99a8", "#b8e986", "#f4cc70", "#9cc1ff", "#d6b3ff", "#a3e6ff", "#e0e6ff",
        ])

    // The rest use the colors that ship with Ghostty.

    static let dracula = ColorTheme(
        id: "dracula", name: "Dracula",
        background: "#282a36", text: "#f8f8f2", cursor: "#f8f8f2",
        selection: "#44475a", selectedText: "#ffffff",
        palette: [
            "#21222c", "#ff5555", "#50fa7b", "#f1fa8c", "#bd93f9", "#ff79c6", "#8be9fd", "#f8f8f2",
            "#6272a4", "#ff6e6e", "#69ff94", "#ffffa5", "#d6acff", "#ff92df", "#a4ffff", "#ffffff",
        ])

    static let nord = ColorTheme(
        id: "nord", name: "Nord",
        background: "#2e3440", text: "#d8dee9", cursor: "#eceff4",
        selection: "#eceff4", selectedText: "#4c566a",
        palette: [
            "#3b4252", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#88c0d0", "#e5e9f0",
            "#596377", "#bf616a", "#a3be8c", "#ebcb8b", "#81a1c1", "#b48ead", "#8fbcbb", "#eceff4",
        ])

    static let catppuccin = ColorTheme(
        id: "catppuccin", name: "Catppuccin",
        background: "#1e1e2e", text: "#cdd6f4", cursor: "#f5e0dc",
        selection: "#f5e0dc", selectedText: "#1e1e2e",
        palette: [
            "#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de",
            "#585b70", "#f7aec2", "#c2ecbf", "#fcd682", "#aeccfc", "#f398da", "#b1eae1", "#a6adc8",
        ])

    static let gruvbox = ColorTheme(
        id: "gruvbox", name: "Gruvbox",
        background: "#282828", text: "#ebdbb2", cursor: "#ebdbb2",
        selection: "#665c54", selectedText: "#ebdbb2",
        palette: [
            "#282828", "#cc241d", "#98971a", "#d79921", "#458588", "#b16286", "#689d6a", "#a89984",
            "#928374", "#fb4934", "#b8bb26", "#fabd2f", "#83a598", "#d3869b", "#8ec07c", "#ebdbb2",
        ])

    static let rosePine = ColorTheme(
        id: "rose-pine", name: "Rosé Pine",
        background: "#191724", text: "#e0def4", cursor: "#e0def4",
        selection: "#403d52", selectedText: "#e0def4",
        palette: [
            "#26233a", "#eb6f92", "#31748f", "#f6c177", "#9ccfd8", "#c4a7e7", "#ebbcba", "#e0def4",
            "#6e6a86", "#eb6f92", "#31748f", "#f6c177", "#9ccfd8", "#c4a7e7", "#ebbcba", "#e0def4",
        ])
}
