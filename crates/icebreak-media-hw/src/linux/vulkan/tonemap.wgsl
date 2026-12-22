// An HDR screen's picture as an SDR one: PQ codes to light, BT.2020's
// primaries to BT.709's, a soft shoulder over what is brighter than SDR
// white, then sRGB, which the rest of the pass takes like any screen's.
// Built into the convert pass in place of `sdr.wgsl`.

// What SDR white is on an HDR screen, in cd/m² (ITU-R BT.2408).
const SDR_WHITE: f32 = 203.0;
// Below this share of SDR white the light is shown as it is.
const KNEE: f32 = 0.9;

// SMPTE ST 2084's curve back to light, 1.0 being SDR white.
fn light(code: vec3<f32>) -> vec3<f32> {
    let m1 = 0.1593017578125;
    let m2 = 78.84375;
    let c1 = 0.8359375;
    let c2 = 18.8515625;
    let c3 = 18.6875;
    let p = pow(clamp(code, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / m2));
    let over = max(p - vec3<f32>(c1), vec3<f32>(0.0)) / (vec3<f32>(c2) - c3 * p);
    return pow(over, vec3<f32>(1.0 / m1)) * (10000.0 / SDR_WHITE);
}

fn to_bt709(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        1.660491 * c.r - 0.587641 * c.g - 0.072850 * c.b,
        -0.124550 * c.r + 1.132900 * c.g - 0.008349 * c.b,
        -0.018151 * c.r - 0.100579 * c.g + 1.118730 * c.b,
    );
}

// Rolls the brightest channel off above the knee, and the others with it, so
// the hue stays: the slope is 1 at the knee, and the content's peak lands on
// white.
fn shoulder(c: vec3<f32>) -> vec3<f32> {
    let brightest = max(c.r, max(c.g, c.b));
    if (brightest <= KNEE) {
        return c;
    }
    let above = (brightest - KNEE) / (1.0 - KNEE);
    let top = max((sizes.peak - KNEE) / (1.0 - KNEE), 1.0);
    let mapped = KNEE + (1.0 - KNEE) * above * (1.0 + above / (top * top)) / (1.0 + above);
    return c * (min(mapped, 1.0) / brightest);
}

fn srgb(c: vec3<f32>) -> vec3<f32> {
    let low = c * 12.92;
    let high = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, c <= vec3<f32>(0.0031308));
}

fn shown(code: vec3<f32>) -> vec3<f32> {
    var c = light(code);
    if (sizes.wide != 0u) {
        c = to_bt709(c);
    }
    return srgb(shoulder(max(c, vec3<f32>(0.0))));
}
