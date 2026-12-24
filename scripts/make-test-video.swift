// Writes a 4-second H.264 test video, 320×240 at 30 fps, a key frame every
// half second. A white square crosses a dark background, so the motion is
// plain to see: `swift scripts/make-test-video.swift out.mov`.
// Used by the trim test in src-tauri/src/video_trim.rs (#81).
import AVFoundation
import CoreVideo

let out = URL(fileURLWithPath: CommandLine.arguments[1])
let writer = try AVAssetWriter(outputURL: out, fileType: .mov)
let input = AVAssetWriterInput(mediaType: .video, outputSettings: [
  AVVideoCodecKey: AVVideoCodecType.h264,
  AVVideoWidthKey: 320,
  AVVideoHeightKey: 240,
  AVVideoCompressionPropertiesKey: [AVVideoMaxKeyFrameIntervalKey: 15],
])
let adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: [
  kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA,
  kCVPixelBufferWidthKey as String: 320,
  kCVPixelBufferHeightKey as String: 240,
])
writer.add(input)
writer.startWriting()
writer.startSession(atSourceTime: .zero)
for frame in 0..<120 {
  while !input.isReadyForMoreMediaData { usleep(1000) }
  var buffer: CVPixelBuffer?
  CVPixelBufferPoolCreatePixelBuffer(nil, adaptor.pixelBufferPool!, &buffer)
  CVPixelBufferLockBaseAddress(buffer!, [])
  let base = CVPixelBufferGetBaseAddress(buffer!)!.assumingMemoryBound(to: UInt8.self)
  let row = CVPixelBufferGetBytesPerRow(buffer!)
  memset(base, 40, CVPixelBufferGetDataSize(buffer!))
  let left = frame * (320 - 60) / 119
  for y in 90..<150 { memset(base + y * row + left * 4, 255, 60 * 4) }
  CVPixelBufferUnlockBaseAddress(buffer!, [])
  adaptor.append(buffer!, withPresentationTime: CMTime(value: CMTimeValue(frame), timescale: 30))
}
input.markAsFinished()
let done = DispatchSemaphore(value: 0)
writer.finishWriting { done.signal() }
done.wait()
if writer.status != .completed { print(writer.error!); exit(1) }
