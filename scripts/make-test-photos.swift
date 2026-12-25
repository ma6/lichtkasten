// Writes test photos for measuring large folders (#87): small JPEGs, each a
// different colour, with a capture date and, for most, a place in the EXIF
// data, so the timeline, the map and the search have something to do.
//
//   swift scripts/make-test-photos.swift <folder> [count=60]
//
// Dates spread over ten years, places over a few European cities. Used by
// scripts/make-big-folder.sh, which clones them into a folder of 50,000.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let args = CommandLine.arguments
let folder = URL(fileURLWithPath: args[1], isDirectory: true)
let count = args.count > 2 ? Int(args[2]) ?? 60 : 60
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

/// Lisbon, Cologne, Rostock, Paris, Rome, Vienna, Copenhagen.
let places: [(Double, Double)] = [
  (38.7223, -9.1393), (50.9375, 6.9603), (54.0924, 12.0991), (48.8566, 2.3522),
  (41.9028, 12.4964), (48.2082, 16.3738), (55.6761, 12.5683),
]
let width = 640
let height = 480
let space = CGColorSpace(name: CGColorSpace.sRGB)!

for i in 0..<count {
  let context = CGContext(
    data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
  let hue = Double(i) / Double(count)
  context.setFillColor(red: hue, green: 1 - hue, blue: 0.5, alpha: 1)
  context.fill(CGRect(x: 0, y: 0, width: width, height: height))
  context.setFillColor(red: 1, green: 1, blue: 1, alpha: 1)
  context.fillEllipse(in: CGRect(x: 40 + (i * 37) % 400, y: 60 + (i * 53) % 260, width: 160, height: 160))
  let image = context.makeImage()!

  let year = 2015 + i % 10
  let month = 1 + (i * 7) % 12
  let day = 1 + (i * 11) % 28
  let date = String(format: "%04d:%02d:%02d %02d:%02d:00", year, month, day, 8 + i % 12, (i * 13) % 60)
  var properties: [CFString: Any] = [
    kCGImagePropertyExifDictionary: [
      kCGImagePropertyExifDateTimeOriginal: date,
      kCGImagePropertyExifDateTimeDigitized: date,
    ],
    kCGImageDestinationLossyCompressionQuality: 0.7,
  ]
  if i % 4 != 0 {
    let (lat, lon) = places[i % places.count]
    properties[kCGImagePropertyGPSDictionary] = [
      kCGImagePropertyGPSLatitude: abs(lat), kCGImagePropertyGPSLatitudeRef: lat < 0 ? "S" : "N",
      kCGImagePropertyGPSLongitude: abs(lon), kCGImagePropertyGPSLongitudeRef: lon < 0 ? "W" : "E",
    ]
  }
  let url = folder.appendingPathComponent(String(format: "source_%03d.jpg", i))
  let destination = CGImageDestinationCreateWithURL(url as CFURL, UTType.jpeg.identifier as CFString, 1, nil)!
  CGImageDestinationAddImage(destination, image, properties as CFDictionary)
  guard CGImageDestinationFinalize(destination) else { fatalError("could not write \(url.path)") }
}
