// Compare decoded ICNS representations without launching any application.
// Run from the repository root. Optional arguments are the two bundle icon paths.
import CoreGraphics
import Foundation
import ImageIO

func fail(_ reason: String) -> Never {
    FileHandle.standardError.write(Data(("Icon check failed: " + reason + "\n").utf8))
    exit(1)
}

// Exclude faint shadows around system icons. Keep the original pixel grid.
func margins(of image: CGImage) -> [Int] {
    let size = image.width
    var pixels = [UInt8](repeating: 0, count: size * size * 4)
    pixels.withUnsafeMutableBytes { buffer in
        guard let context = CGContext(
            data: buffer.baseAddress, width: size, height: size, bitsPerComponent: 8,
            bytesPerRow: size * 4, space: CGColorSpaceCreateDeviceRGB(),
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { fail("cannot decode \(size) px") }
        context.draw(image, in: CGRect(x: 0, y: 0, width: size, height: size))
    }
    var left = size, right = size, top = size, bottom = size
    for i in 0..<(size * size) where pixels[i * 4 + 3] >= 128 {
        let x = i % size, y = i / size
        left = min(left, x)
        right = min(right, size - 1 - x)
        top = min(top, y)
        bottom = min(bottom, size - 1 - y)
    }
    return [left, top, right, bottom]
}

let sizes = [16, 32, 32, 64, 128, 256, 256, 512, 512, 1024]

func check(_ path: String, dev: Bool) {
    let url = URL(fileURLWithPath: path)
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else {
        fail("cannot read \(path)")
    }
    var found: [Int] = []
    for i in 0..<CGImageSourceGetCount(source) {
        guard let image = CGImageSourceCreateImageAtIndex(source, i, nil),
              image.width == image.height, sizes.contains(image.width)
        else { fail("unexpected representation \(i) in \(path)") }
        let size = image.width
        found.append(size)
        let edges = margins(of: image)
        let inset = Int((Double(size) * 100 / 1024).rounded())
        // Dev has a small transparent strip above and below the tile.
        let tolerance = dev ? max(1, size / 256) : 0
        guard edges[0] == inset, edges[2] == inset,
              (inset...(inset + tolerance)).contains(edges[1]),
              (inset...(inset + tolerance)).contains(edges[3]),
              abs(edges[1] - edges[3]) <= 1
        else { fail("\(path) \(size) px has margins \(edges), expected inset \(inset)") }
        print("\(dev ? "Dev" : "Production") \(size) px: \(edges)")
    }
    guard found.sorted() == sizes else { fail("\(path) has sizes \(found.sorted())") }
}

let args = Array(CommandLine.arguments.dropFirst())
guard args.isEmpty || args.count == 2 else {
    fail("expected no arguments or paths to production and Dev ICNS files")
}
let paths = args.isEmpty ? ["assets/icon.icns", "assets/icon-dev.icns"] : args
check(paths[0], dev: false)
check(paths[1], dev: true)
if FileManager.default.contentsEqual(atPath: paths[0], andPath: paths[1]) {
    fail("production and Dev must have distinct icons")
}
