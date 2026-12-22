// A captured picture to what NVENC reads, on the GPU: scaled (and, from an
// HDR screen's float picture, tone mapped to sRGB) into an RGBA picture, then
// its luma and chroma written into the two planes of an NV12 texture. The
// constants come from curve.rs.

cbuffer Params : register(b0) {
    // Source pixels an output pixel covers, and the source's size.
    float2 scale;
    float2 source;
    // Bilinear taps a side.
    int2 taps;
    // What the screen calls white, in scRGB's units; 0 for an SDR picture.
    float white;
    float knee;
    // The brightest the screen shows, SDR white being 1.
    float peak;
    float3 unused;
    float4 y_row;
    float4 u_row;
    float4 v_row;
};

Texture2D<float4> picture : register(t0);
SamplerState smooth : register(s0);

// One triangle over the whole viewport.
float4 vs_main(uint id : SV_VertexID) : SV_Position {
    float2 corner = float2((id << 1) & 2, id & 2);
    return float4(corner * float2(2, -2) + float2(-1, 1), 0, 1);
}

float3 srgb_encode(float3 light) {
    float3 low = light * 12.92;
    float3 high = 1.055 * pow(light, 1.0 / 2.4) - 0.055;
    return lerp(high, low, step(light, 0.0031308));
}

// The curve of the Linux share's tonemap.wgsl (curve.rs tests it): the
// brightest channel rolls off above the knee, and the others with it, so the
// hue stays; the slope is 1 at the knee, and the peak lands on white.
float3 tone(float3 colour) {
    float3 light = max(colour / max(white, 0.001), 0.0);
    float brightest = max(light.r, max(light.g, light.b));
    if (brightest > knee) {
        float above = (brightest - knee) / (1.0 - knee);
        float top = max((peak - knee) / (1.0 - knee), 1.0);
        float mapped = knee + (1.0 - knee) * above * (1.0 + above / (top * top)) / (1.0 + above);
        light *= min(mapped, 1.0) / brightest;
    }
    return srgb_encode(light);
}

float4 ps_scale(float4 position : SV_Position) : SV_Target {
    float2 centre = position.xy * scale;
    float3 sum = 0;
    [loop] for (int down = 0; down < taps.y; down++) {
        [loop] for (int across = 0; across < taps.x; across++) {
            float2 offset = ((float2(across, down) + 0.5) / float2(taps) - 0.5) * scale;
            sum += picture.SampleLevel(smooth, (centre + offset) / source, 0).rgb;
        }
    }
    float3 colour = sum / (taps.x * taps.y);
    if (white > 0.0)
        colour = tone(colour);
    return float4(colour, 1);
}

float ps_luma(float4 position : SV_Position) : SV_Target {
    float3 colour = picture.Load(int3(position.xy, 0)).rgb;
    return dot(colour, y_row.rgb) + y_row.a;
}

float2 ps_chroma(float4 position : SV_Position) : SV_Target {
    // Each chroma pixel is the average of its two by two.
    int2 corner = int2(position.xy) * 2;
    float3 colour = picture.Load(int3(corner, 0)).rgb
        + picture.Load(int3(corner + int2(1, 0), 0)).rgb
        + picture.Load(int3(corner + int2(0, 1), 0)).rgb
        + picture.Load(int3(corner + int2(1, 1), 0)).rgb;
    colour *= 0.25;
    return float2(dot(colour, u_row.rgb) + u_row.a, dot(colour, v_row.rgb) + v_row.a);
}
