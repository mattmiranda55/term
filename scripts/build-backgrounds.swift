#!/usr/bin/env swift
// Draws the backgrounds of the two installers: installer/dmg-background.tiff for the Mac's disk image, and
// installer/background.png for Windows, with installer/last-page.png beside the text of its last page. Run it from the
// repository root after changing them or the icon.
import AppKit

func bitmap(_ width: Int, _ height: Int) -> NSBitmapImageRep {
    NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height, bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    )!.retagging(with: .sRGB)!
}

/// `light` is how far down the lavender goes before it turns to plum. `art` is where the icon's windows are, and how
/// large, in points from the top left.
func draw(width: Int, height: Int, scale: Int, light: Double, art: NSRect) -> NSBitmapImageRep {
    let drawing = """
        <svg xmlns="http://www.w3.org/2000/svg" width="\(width)" height="\(height)" viewBox="0 0 \(width) \(height)">
          <linearGradient id="back" x1="0" y1="0" x2="0" y2="1">
            <stop offset="\(light)" stop-color="#DCC6FF"/>
            <stop offset="1" stop-color="#7A3E7E"/>
          </linearGradient>
          <rect width="\(width)" height="\(height)" fill="url(#back)"/>
          <g transform="translate(\(art.minX) \(art.minY)) scale(\(art.width / 58))">
            <rect x="0" y="16" width="44" height="34" rx="7" fill="#7A3E7E" fill-opacity="0.55"/>
            <rect x="14" y="0" width="44" height="34" rx="7" fill="#DCC6FF" fill-opacity="0.35"/>
          </g>
        </svg>
        """
    let bitmap = bitmap(width * scale, height * scale)
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
    NSImage(data: Data(drawing.utf8))!.draw(in: NSRect(x: 0, y: 0, width: width * scale, height: height * scale))
    // Finder shows a picture with twice the pixels at the same size on a sharp screen.
    bitmap.size = NSSize(width: width, height: height)
    return bitmap
}

// The size of the window that scripts/build-dmg.sh makes, with the windows below the names of the icons.
let art = NSRect(x: 386, y: 268, width: 140, height: 121)
let image = NSImage(size: NSSize(width: 560, height: 420))
for scale in [1, 2] {
    image.addRepresentation(draw(width: 560, height: 420, scale: scale, light: 0.5, art: art))
}
try image.tiffRepresentation(using: .lzw, factor: 0)!.write(to: URL(fileURLWithPath: "installer/dmg-background.tiff"))

// The proportions of Inno Setup's window, large enough for the sharpest screens.
let windows = draw(width: 497, height: 360, scale: 3, light: 0.3, art: NSRect(x: 340, y: 165, width: 140, height: 121))
try windows.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "installer/background.png"))

// Inno Setup stretches this to 164 by 314, so the icon has empty space above and below it.
let page = bitmap(492, 942)
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: page)
NSImage(contentsOfFile: "icon/icon.svg")!.draw(in: NSRect(x: 36, y: 261, width: 420, height: 420))
try page.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: "installer/last-page.png"))
