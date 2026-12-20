// Offline Vision probe for numeric boxes spanning more than one physical row.
// Reads JSON lines from physical_rows.py. Observations stay in the local pipe.
import Foundation
import Vision

struct Word: Codable {
    let text: String
    let box: [Int]
    let confidence: Int
    let line: Int
}

struct Input: Decodable {
    let path: String
    let words: [Word]
}

struct Result: Encodable {
    let height: Int
    var requests = 0
    var words: [Word] = []
}

struct Token {
    let left, top, right, bottom: Int
    let word: Word

    init(_ word: Word) {
        self.word = word
        left = word.box[0] / 24
        top = word.box[1] / 24
        right = word.box[2] / 24
        bottom = word.box[3] / 24
    }

    func matches(_ pattern: String) -> Bool {
        word.text.range(of: pattern, options: .regularExpression) != nil
    }
}

enum ProbeError: Error { case image }

func probe(_ input: Input) throws -> Result {
    let url = URL(fileURLWithPath: input.path)
    guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
          let info = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
          let w = info[kCGImagePropertyPixelWidth] as? Int,
          let h = info[kCGImagePropertyPixelHeight] as? Int else { throw ProbeError.image }
    let tokens = input.words.map(Token.init)
    let heights = tokens.filter { $0.word.text.count > 2 && $0.bottom > $0.top }
        .map { $0.bottom - $0.top }.sorted()
    guard heights.count >= 5 else { return Result(height: 0) }
    let unit = max(6, heights[heights.count / 3])
    var result = Result(height: unit)

    // Prefer a repeated right edge supported by decimal or grouped numbers.
    let anchors = tokens.filter { $0.right * 100 > 65 * w && $0.matches(#"^[$€]?\d[\d.,:]{2,10}[a-zA-Z]?$"#) }
    var group: [Token] = []
    var best = (0, 0)
    for anchor in anchors {
        let near = anchors.filter { abs($0.right - anchor.right) * 4 <= 5 * unit }
        let score = (near.count + near.filter { $0.matches(#"[.,:]\d"#) }.count, near.map(\.right).max()!)
        if score > best {
            group = near
            best = score
        }
    }
    guard group.count >= 2, let first = group.map(\.top).min(), let last = group.map(\.bottom).max(),
          (last - first) * 5 >= 8 * unit else { return result }
    let edges = group.map(\.right).sorted()
    let edge = (edges[(edges.count - 1) / 2] + edges[edges.count / 2]) / 2
    let x0 = min(edge - 4 * unit, max(0, edge - 9 * unit, group.map(\.left).min()! - unit / 2))
    let x1 = min(w, edge + unit)
    let y0 = max(0, first - 4 * unit), y1 = min(h, last + 4 * unit)
    guard x0 >= 0, x1 > x0, y1 > y0 else { return result }
    let column = tokens.filter { $0.right > x0 && $0.left < x1 && $0.right <= x1 + unit }
    let targets = column.filter { ($0.bottom - $0.top) * 20 >= 29 * unit && $0.matches(#"^[\d,.: ]+$"#) }
    guard !targets.isEmpty else { return result }
    let clean = column.filter {
        $0.word.confidence >= 900 && ($0.bottom - $0.top) * 20 < 31 * unit &&
        $0.matches(#"^\d+(?:[.,]\d{2,3})+[A-Za-z]?$"#)
    }
    guard let image = CGImageSourceCreateImageAtIndex(source, 0, nil),
          let gray = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w,
                               space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0),
          let data = gray.data else { throw ProbeError.image }
    gray.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
    let pixels = data.assumingMemoryBound(to: UInt8.self)
    var bands: [(Int, Int)] = []
    for y in y0..<y1 {
        var ink = 0
        for x in x0..<x1 where pixels[y * w + x] < 130 { ink += 1 }
        if ink < max(2, (x1 - x0) / 25) { continue }
        if let prev = bands.last, y - prev.1 <= 2 { bands[bands.count - 1].1 = y }
        else { bands.append((y, y)) }
    }
    for (a, b) in bands where b - a > unit * 2 / 5 && b - a < unit * 3 {
        let count = min(3, max(1, (b - a + unit / 3) / unit))
        for j in 0..<count {
            let t = a + (b - a + 1) * j / count
            let u = a + (b - a + 1) * (j + 1) / count - 1
            guard targets.contains(where: { 2 * $0.top < t + u && t + u < 2 * $0.bottom }),
                  !clean.contains(where: { abs($0.top + $0.bottom - t - u) < unit }) else { continue }
            let top = max(0, t - unit / 8), bottom = min(h, u + 1 + unit / 8)
            let request = VNRecognizeTextRequest()
            request.usesLanguageCorrection = false
            request.recognitionLanguages = ["es-MX", "en-US"]
            request.regionOfInterest = CGRect(x: Double(x0) / Double(w), y: 1 - Double(bottom) / Double(h),
                                            width: Double(x1 - x0) / Double(w), height: Double(bottom - top) / Double(h))
            try VNImageRequestHandler(url: url).perform([request])
            for observation in request.results ?? [] {
                guard let candidate = observation.topCandidates(1).first else { continue }
                let box = observation.boundingBox
                // Vision coordinates are relative to the region. Emon uses 24 units per pixel.
                func x(_ value: CGFloat) -> Int { x0 * 24 + Int((value * CGFloat((x1 - x0) * 24)).rounded()) }
                func y(_ value: CGFloat) -> Int { top * 24 + Int(((1 - value) * CGFloat((bottom - top) * 24)).rounded()) }
                let bounds = [x(box.minX), y(box.maxY), x(box.maxX), y(box.minY)]
                result.words.append(Word(text: candidate.string, box: bounds,
                                         confidence: Int(candidate.confidence * 1000), line: result.requests))
            }
            result.requests += 1
            if result.requests == 8 { return result }
        }
    }
    return result
}

while let line = readLine() {
    try autoreleasepool {
        let input = try JSONDecoder().decode(Input.self, from: Data(line.utf8))
        let output = try JSONEncoder().encode(probe(input))
        print(String(decoding: output, as: UTF8.self))
        fflush(stdout)
    }
}
