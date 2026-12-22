// An SDR picture is shown as it is. Built into the convert pass; an HDR
// one is built with `tonemap.wgsl` instead.

fn shown(code: vec3<f32>) -> vec3<f32> {
    return code;
}
