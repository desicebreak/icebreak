// A captured picture (RGB from a screen, YUY2 or NV12 from a camera),
// sampled to the stream's size, as the NV12 a video encoder takes
// (BT.601, limited range, as VA-API's VideoProc makes it and viewers
// assume of a stream that doesn't say), or as RGBA for Discord's preview.
// Built with `sdr.wgsl`, which shows an RGB picture as it is, or with
// `tonemap.wgsl`, which brings an HDR one to SDR: `shown` is theirs.
// The output is a buffer of 32-bit words, four bytes to a word: NV12's
// luma rows, then its interleaved chroma rows, each `coded.x` bytes.

struct Sizes {
    // The stream's size; the picture is scaled to it.
    visible: vec2<u32>,
    // The size the encoder codes, a whole number of its blocks; rows and
    // columns past `visible` repeat its edge.
    coded: vec2<u32>,
    // What `source` holds: 0 RGB; 1 YUY2 as two bytes a pixel, luma in red
    // and U or V in green by column; 2 NV12's luma, with `halves` its
    // half-size U and V; 3 I420's luma, with `halves` its U and `thirds`
    // its V.
    kind: u32,
    // For `tonemap.wgsl`: the picture's peak, SDR white being 1, and whether
    // its primaries are BT.2020's.
    peak: f32,
    wide: u32,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var filtered: sampler;
@group(0) @binding(2) var<storage, read_write> out: array<u32>;
@group(0) @binding(3) var halves: texture_2d<f32>;
@group(0) @binding(4) var thirds: texture_2d<f32>;
var<immediate> sizes: Sizes;

// The source's colour at the stream's pixel (x, y), clamped to its edge.
fn rgb(x: u32, y: u32) -> vec3<f32> {
    let pixel = min(vec2<u32>(x, y), sizes.visible - vec2<u32>(1u, 1u));
    let at = (vec2<f32>(pixel) + vec2<f32>(0.5, 0.5)) / vec2<f32>(sizes.visible);
    if (sizes.kind == 0u) {
        return shown(textureSampleLevel(source, filtered, at, 0.0).rgb);
    }
    let bright = textureSampleLevel(source, filtered, at, 0.0).r;
    var uv: vec2<f32>;
    if (sizes.kind == 1u) {
        // The pair of columns sharing U and V; nearest, not filtered.
        let size = textureDimensions(source);
        let texel = min(vec2<u32>(at * vec2<f32>(size)), size - vec2<u32>(1u, 1u));
        let even = vec2<u32>(texel.x & ~1u, texel.y);
        uv = vec2<f32>(textureLoad(source, even, 0).g, textureLoad(source, even + vec2<u32>(1u, 0u), 0).g);
    } else if (sizes.kind == 2u) {
        uv = textureSampleLevel(halves, filtered, at, 0.0).rg;
    } else {
        uv = vec2<f32>(
            textureSampleLevel(halves, filtered, at, 0.0).r,
            textureSampleLevel(thirds, filtered, at, 0.0).r,
        );
    }
    return from_yuv(bright, uv);
}

// BT.601 limited range, as cameras film, back to RGB; the inverse of the
// functions below, so YUV in comes out as it went in.
fn from_yuv(y: f32, uv: vec2<f32>) -> vec3<f32> {
    let l = (y * 255.0 - 16.0) / 219.0;
    let b = (uv.x * 255.0 - 128.0) / 224.0;
    let r = (uv.y * 255.0 - 128.0) / 224.0;
    return vec3<f32>(l + 1.402 * r, l - 0.344136 * b - 0.714136 * r, l + 1.772 * b);
}

fn byte(value: f32) -> u32 {
    return u32(clamp(value + 0.5, 0.0, 255.0));
}

fn luma(c: vec3<f32>) -> u32 {
    return byte(16.0 + 65.481 * c.r + 128.553 * c.g + 24.966 * c.b);
}

fn blue_difference(c: vec3<f32>) -> u32 {
    return byte(128.0 - 37.797 * c.r - 74.203 * c.g + 112.0 * c.b);
}

fn red_difference(c: vec3<f32>) -> u32 {
    return byte(128.0 + 112.0 * c.r - 93.786 * c.g - 18.214 * c.b);
}

// Each invocation makes four pixels across two rows: two words of luma and
// one of chroma, two pairs from the averages of their 2x2 blocks.
@compute @workgroup_size(8, 8)
fn nv12(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = id.x * 4u;
    let y = id.y * 2u;
    if (x >= sizes.coded.x || y >= sizes.coded.y) {
        return;
    }
    var top = 0u;
    var bottom = 0u;
    var left = vec3<f32>(0.0, 0.0, 0.0);
    var right = vec3<f32>(0.0, 0.0, 0.0);
    for (var i = 0u; i < 4u; i = i + 1u) {
        let upper = rgb(x + i, y);
        let lower = rgb(x + i, y + 1u);
        top = top | (luma(upper) << (8u * i));
        bottom = bottom | (luma(lower) << (8u * i));
        if (i < 2u) {
            left = left + upper + lower;
        } else {
            right = right + upper + lower;
        }
    }
    let width = sizes.coded.x;
    out[(y * width + x) / 4u] = top;
    out[((y + 1u) * width + x) / 4u] = bottom;
    left = left * 0.25;
    right = right * 0.25;
    let chroma = blue_difference(left) | (red_difference(left) << 8u)
        | (blue_difference(right) << 16u) | (red_difference(right) << 24u);
    out[(width * sizes.coded.y + (y / 2u) * width + x) / 4u] = chroma;
}

// One RGBA pixel of the stream's size, for the preview.
@compute @workgroup_size(8, 8)
fn rgba(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= sizes.visible.x || id.y >= sizes.visible.y) {
        return;
    }
    let c = rgb(id.x, id.y) * 255.0;
    out[id.y * sizes.visible.x + id.x] = byte(c.r) | (byte(c.g) << 8u) | (byte(c.b) << 16u) | (255u << 24u);
}
