import SwiftUI

struct SettingsView: View {
    @State private var opacity = Preferences.opacity
    let onOpacityChange: (Double) -> Void

    var body: some View {
        Form {
            Slider(value: $opacity, in: 0...1) {
                Text("Background opacity")
            } minimumValueLabel: {
                Text("Clear")
            } maximumValueLabel: {
                Text("Solid")
            }
            .onChange(of: opacity) { onOpacityChange(opacity) }
        }
        .formStyle(.grouped)
        .frame(width: 420, height: 100)
    }
}
