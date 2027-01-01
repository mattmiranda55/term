#!/usr/bin/env swift
// Turns icon/icon.svg into icon/AppIcon.icns, into icon/AppIcon.ico for Windows, and into the green icon/DevIcon.icns
// for Term Dev. Run it from the repository root after changing the drawing.
import AppKit

let drawing = try String(contentsOfFile: "icon/icon.svg", encoding: .utf8)
let green = ["#2A1B3D": "#0B3B2C", "#7A3E7E": "#1F8A5F", "#DCC6FF": "#B9F6D3"].reduce(drawing) { drawing, colors in
    drawing.replacingOccurrences(of: colors.key, with: colors.value)
}
let image = NSImage(data: Data(drawing.utf8))!

func draw(_ image: NSImage, _ pixels: Int) -> NSBitmapImageRep {
    let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    )!.retagging(with: .sRGB)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    image.draw(in: NSRect(x: 0, y: 0, width: pixels, height: pixels))
    return bitmap
}

func writeIcns(_ image: NSImage, to file: String) throws {
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent("AppIcon.iconset")
    try? FileManager.default.removeItem(at: folder)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    // macOS puts a gray frame around versions smaller than 128 pixels, so it gets to shrink the larger ones.
    for points in [128, 256, 512] {
        for scale in [1, 2] {
            let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
            let png = draw(image, points * scale).representation(using: .png, properties: [:])!
            try png.write(to: folder.appendingPathComponent(name))
        }
    }
    let iconutil = try Process.run(
        URL(fileURLWithPath: "/usr/bin/iconutil"), arguments: ["--convert", "icns", "--output", file, folder.path]
    )
    iconutil.waitUntilExit()
    guard iconutil.terminationStatus == 0 else { exit(iconutil.terminationStatus) }
}

try writeIcns(image, to: "icon/AppIcon.icns")
try writeIcns(NSImage(data: Data(green.utf8))!, to: "icon/DevIcon.icns")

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
    size == 256 ? draw(image, size).representation(using: .png, properties: [:])! : plain(draw(image, size))
}
var ico = bytes(0, 2) + bytes(1, 2) + bytes(sizes.count, 2)
var start = ico.count + 16 * sizes.count
for (size, picture) in zip(sizes, pictures) {
    ico += bytes(size % 256, 1) + bytes(size % 256, 1) + bytes(0, 2) + bytes(1, 2) + bytes(32, 2)
    ico += bytes(picture.count, 4) + bytes(start, 4)
    start += picture.count
}
try pictures.reduce(ico, +).write(to: URL(fileURLWithPath: "icon/AppIcon.ico"))
