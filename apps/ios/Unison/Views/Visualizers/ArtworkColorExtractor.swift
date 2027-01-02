import UIKit

/// Extracts a vibrant dominant RGB accent color from album artwork HTTPS URLs
/// using the exact macOS 24-hue-bucket HSL algorithm (`apps/desktop/src/lib/artworkColor.ts`)
/// so even dark or muted thumbnails drive a rich bottom ambient glow and player bar spectrum.
enum ArtworkColorExtractor {
    private static var cache: [String: (Double, Double, Double)] = [:]

    static func extractDominantColor(from urlString: String) async -> (Double, Double, Double)? {
        if let cached = cache[urlString] { return cached }
        guard let url = URL(string: urlString), urlString.hasPrefix("https://"),
              let (data, _) = try? await URLSession.shared.data(from: url),
              let image = UIImage(data: data),
              let cg = image.cgImage else { return nil }

        let size = 32
        var pixels = [UInt8](repeating: 0, count: size * size * 4)
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: &pixels,
            width: size,
            height: size,
            bitsPerComponent: 8,
            bytesPerRow: size * 4,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else { return nil }
        ctx.draw(cg, in: CGRect(x: 0, y: 0, width: size, height: size))

        // 24 hue buckets (15° each) so saturated dominant tones win cleanly
        let buckets = 24
        var weights = [Double](repeating: 0, count: buckets)
        var sumR = [Double](repeating: 0, count: buckets)
        var sumG = [Double](repeating: 0, count: buckets)
        var sumB = [Double](repeating: 0, count: buckets)

        var fallbackW = 0.0
        var fbR = 0.0, fbG = 0.0, fbB = 0.0

        for i in stride(from: 0, to: pixels.count, by: 4) {
            let a = pixels[i + 3]
            if a < 180 { continue }
            let r = Double(pixels[i])
            let g = Double(pixels[i + 1])
            let b = Double(pixels[i + 2])
            let (h, s, l) = rgbToHsl(r, g, b)

            if l < 0.08 || l > 0.94 { continue }
            let fw = 0.25 + l
            fallbackW += fw
            fbR += r * fw; fbG += g * fw; fbB += b * fw

            if s < 0.14 { continue }
            let lumWeight = 1.0 - abs(l - 0.52) * 1.4
            let w = (0.2 + s * s * 2.2) * max(0.15, lumWeight)
            let idx = min(buckets - 1, Int(h / (360.0 / Double(buckets))))
            weights[idx] += w
            sumR[idx] += r * w
            sumG[idx] += g * w
            sumB[idx] += b * w
        }

        var bestIdx = -1
        var bestW = 0.0
        for i in 0..<buckets where weights[i] > bestW {
            bestW = weights[i]
            bestIdx = i
        }

        var r = 34.0, g = 229.0, b = 139.0
        if bestIdx >= 0 && bestW > 0 {
            r = sumR[bestIdx] / bestW
            g = sumG[bestIdx] / bestW
            b = sumB[bestIdx] / bestW
        } else if fallbackW > 0 {
            r = fbR / fallbackW
            g = fbG / fallbackW
            b = fbB / fallbackW
        }

        // Lift saturation & lightness gently so dark or neutral covers still produce a vivid glow
        let (h, s, l) = rgbToHsl(r, g, b)
        let boostedS = s < 0.08 ? 0.55 : max(0.62, min(0.95, s * 1.25))
        let boostedL = max(0.50, min(0.64, l))
        let result = hslToRgb(h, boostedS, boostedL)
        if cache.count > 48 { cache.removeAll() }
        cache[urlString] = result
        return result
    }

    private static func rgbToHsl(_ r: Double, _ g: Double, _ b: Double) -> (Double, Double, Double) {
        let rn = r / 255.0, gn = g / 255.0, bn = b / 255.0
        let maxC = max(rn, gn, bn), minC = min(rn, gn, bn)
        let l = (maxC + minC) * 0.5
        if maxC == minC { return (0, 0, l) }
        let d = maxC - minC
        let s = l > 0.5 ? d / (2.0 - maxC - minC) : d / (maxC + minC)
        let h: Double
        if maxC == rn { h = (gn - bn) / d + (gn < bn ? 6.0 : 0.0) }
        else if maxC == gn { h = (bn - rn) / d + 2.0 }
        else { h = (rn - gn) / d + 4.0 }
        return (h * 60.0, s, l)
    }

    private static func hslToRgb(_ h: Double, _ s: Double, _ l: Double) -> (Double, Double, Double) {
        let c = (1.0 - abs(2.0 * l - 1.0)) * s
        let hp = ((h.truncatingRemainder(dividingBy: 360.0)) + 360.0).truncatingRemainder(dividingBy: 360.0) / 60.0
        let x = c * (1.0 - abs(hp.truncatingRemainder(dividingBy: 2.0) - 1.0))
        let (r1, g1, b1): (Double, Double, Double)
        if hp < 1 { (r1, g1, b1) = (c, x, 0) }
        else if hp < 2 { (r1, g1, b1) = (x, c, 0) }
        else if hp < 3 { (r1, g1, b1) = (0, c, x) }
        else if hp < 4 { (r1, g1, b1) = (0, x, c) }
        else if hp < 5 { (r1, g1, b1) = (x, 0, c) }
        else { (r1, g1, b1) = (c, 0, x) }
        let m = l - c * 0.5
        return (
            ((r1 + m) * 255.0).rounded(),
            ((g1 + m) * 255.0).rounded(),
            ((b1 + m) * 255.0).rounded()
        )
    }
}
