// swift-tools-version: 6.2

import PackageDescription

let package = Package(
    name: "Term",
    platforms: [.macOS(.v26)],
    targets: [
        .binaryTarget(name: "GhosttyKit", path: "vendor/GhosttyKit.xcframework"),
        .target(name: "TerminalInterface"),
        .target(
            name: "GhosttyBackend",
            dependencies: ["TerminalInterface", "GhosttyKit"],
            linkerSettings: [
                .linkedLibrary("c++"),
                .linkedFramework("AppKit"),
                .linkedFramework("Carbon"),
                .linkedFramework("CoreText"),
                .linkedFramework("CoreVideo"),
                .linkedFramework("IOSurface"),
                .linkedFramework("Metal"),
                .linkedFramework("QuartzCore"),
                .linkedFramework("UniformTypeIdentifiers"),
            ]
        ),
        .executableTarget(name: "Term", dependencies: ["TerminalInterface", "GhosttyBackend"]),
    ],
    swiftLanguageModes: [.v5]
)
