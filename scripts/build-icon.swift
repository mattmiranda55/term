#!/usr/bin/env swift
// Turns icon/icon.svg into icon/AppIcon.icns, and into icon/AppIcon.ico for Windows. Run it from the repository root after changing the drawing.
import AppKit

let image = NSImage(contentsOfFile: "icon/icon.svg")!
let folder = FileManager.default.temporaryDirectory.appendingPathComponent("AppIcon.iconset")
try? FileManager.default.removeItem(at: folder)
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

func draw(_ pixels: Int) -> NSBitmapImageRep {
    let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    )!.retagging(with: .sRGB)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    image.draw(in: NSRect(x: 0, y: 0, width: pixels, height: pixels))
    return bitmap
}

// macOS puts a gray frame around versions smaller than 128 pixels, so it gets to shrink the larger ones.
for points in [128, 256, 512] {
    for scale in [1, 2] {
        let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
        let png = draw(points * scale).representation(using: .png, properties: [:])!
        try png.write(to: folder.appendingPathComponent(name))
    }
}

func bytes(_ value: Int, _ count: Int) -> Data {
    Data((0..<count).map { UInt8(value >> (8 * $0) & 255) })
}

/// The oldest format, because not everything on Windows reads small PNG pictures in an icon.
func plain(_ bitmap: NSBitmapImageRep) -> Data {
    let size = bitmap.pixelsWide
    var data = bytes(40, 4) + bytes(size, 4) + bytes(2 * size, 4) + bytes(1, 2) + bytes(32, 2) + Data(count: 24)
    for y in (0..<size).reversed() {
        for x in 0..<size {
            let color = bitmap.colorAt(x: x, y: y)!
            let parts = [color.blueComponent, color.greenComponent, color.redComponent, color.alphaComponent]
            data += Data(parts.map { UInt8(($0 * 255).rounded()) })
        }
    }
    // The mask that Windows uses without transparency.
    return data + Data(count: (size + 31) / 32 * 4 * size)
}

let sizes = [16, 24, 32, 48, 64, 128, 256]
let pictures = sizes.map { size in
    size == 256 ? draw(size).representation(using: .png, properties: [:])! : plain(draw(size))
}
var ico = bytes(0, 2) + bytes(1, 2) + bytes(sizes.count, 2)
var start = ico.count + 16 * sizes.count
for (size, picture) in zip(sizes, pictures) {
    ico += bytes(size % 256, 1) + bytes(size % 256, 1) + bytes(0, 2) + bytes(1, 2) + bytes(32, 2)
    ico += bytes(picture.count, 4) + bytes(start, 4)
    start += picture.count
}
try pictures.reduce(ico, +).write(to: URL(fileURLWithPath: "icon/AppIcon.ico"))

let iconutil = try Process.run(
    URL(fileURLWithPath: "/usr/bin/iconutil"),
    arguments: ["--convert", "icns", "--output", "icon/AppIcon.icns", folder.path]
)
iconutil.waitUntilExit()
exit(iconutil.terminationStatus)
