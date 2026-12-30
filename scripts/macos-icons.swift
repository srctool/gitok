// Run from the repository root with swift scripts/macos-icons.swift <output directory>.
// Compile both macOS icon families from the original cross-platform PNGs.
import CoreGraphics
import Foundation
import ImageIO

guard CommandLine.arguments.count == 2 else {
    fatalError("Usage: swift scripts/macos-icons.swift <output directory>")
}
let output = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let files = FileManager.default
try files.createDirectory(at: output, withIntermediateDirectories: true)
let stage = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
try files.createDirectory(at: stage, withIntermediateDirectories: false)
defer { try? files.removeItem(at: stage) }

// Match the optical bounds of built-in Mac icons. Align each edge to a pixel.
// At 16 px the inset rounds to 2 px, at 32 px to 3 px, at 256 px to 25 px.
func render(_ source: CGImage, size: Int, ink: Bool, to url: URL) {
    let inset = (size * 100 + 512) / 1024
    let context = CGContext(data: nil, width: size, height: size, bitsPerComponent: 8,
                            bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.interpolationQuality = .high
    let face = CGRect(x: inset, y: inset, width: size - 2 * inset, height: size - 2 * inset)
    if ink {
        // In the production PNG the dark outlines are transparent cutouts.
        // Composite them over black inside the tile, leaving the exterior clear.
        let radius = face.width / 4
        context.addPath(CGPath(roundedRect: face, cornerWidth: radius, cornerHeight: radius, transform: nil))
        context.setFillColor(gray: 0, alpha: 1)
        context.fillPath()
    }
    context.draw(source, in: face)
    let png = CGImageDestinationCreateWithURL(url as CFURL, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(png, context.makeImage()!, nil)
    precondition(CGImageDestinationFinalize(png), "Cannot write \(url.path)")
}

for name in ["icon", "icon-dev"] {
    let input = URL(fileURLWithPath: "assets/\(name).png")
    guard let data = CGImageSourceCreateWithURL(input as CFURL, nil),
          let original = CGImageSourceCreateImageAtIndex(data, 0, nil),
          original.width == 1024, original.height == 1024 else {
        fatalError("Expected a 1024 × 1024 PNG at \(input.path)")
    }
    // Production has 29 transparent pixels on both sides. Fit the visible
    // tile to the same square as Dev so Finder does not add a second plate.
    let bounds = name == "icon" ? CGRect(x: 29, y: 0, width: 966, height: 1024)
                                : CGRect(x: 0, y: 0, width: 1024, height: 1024)
    let tile = original.cropping(to: bounds)!
    let set = stage.appendingPathComponent("\(name).iconset")
    try files.createDirectory(at: set, withIntermediateDirectories: false)
    for points in [16, 32, 128, 256, 512] {
        for scale in [1, 2] {
            let suffix = scale == 2 ? "@2x" : ""
            let file = "icon_\(points)x\(points)\(suffix).png"
            render(tile, size: points * scale, ink: name == "icon", to: set.appendingPathComponent(file))
        }
    }
    let compiler = Process()
    compiler.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
    compiler.arguments = ["-c", "icns", "-o", output.appendingPathComponent("\(name).icns").path, set.path]
    try compiler.run()
    compiler.waitUntilExit()
    if compiler.terminationStatus != 0 { exit(compiler.terminationStatus) }
}
