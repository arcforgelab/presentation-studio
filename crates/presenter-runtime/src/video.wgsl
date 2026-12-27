// One viewport draw for both sides of a dissolve. Layout and effects are
// computed independently so a Fit bar or a transparent pixel can fade too.
struct Image {
    matrix: vec4f,       // plane layout, full range, Kr, Kb
    effects: vec4f,      // brightness, contrast, saturation, invert
    rect: vec4f,
    top: vec4f,
    bottom: vec4f,
    fill_top: vec4f,
    fill_bottom: vec4f,
    bounds: vec4f,       // cropped texel centres
    blur: vec4f,         // radius in normalized screen coordinates and kernel size
}
struct Images {
    current: Image,
    previous: Image,
}
@group(0) @binding(0) var<uniform> images: Images;
@group(0) @binding(1) var filter_linear: sampler;
@group(0) @binding(2) var y_plane: texture_2d<f32>;
@group(0) @binding(3) var uv_plane: texture_2d<f32>;
@group(0) @binding(4) var v_plane: texture_2d<f32>;
@group(0) @binding(5) var old_y: texture_2d<f32>;
@group(0) @binding(6) var old_uv: texture_2d<f32>;
@group(0) @binding(7) var old_v: texture_2d<f32>;

struct Varyings {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) opacity: f32,
    @location(2) @interpolate(flat) progress: f32,
    @location(3) @interpolate(flat) below_slide: u32,
}
@vertex fn vertex(@builtin(vertex_index) n: u32, @builtin(instance_index) factors: u32) -> Varyings {
    let xy = vec2f(f32((n << 1u) & 2u), f32(n & 2u));
    return Varyings(vec4f(xy * 2. - 1., 0., 1.), vec2f(xy.x, 1. - xy.y),
        f32(factors & 32767u) / 32767., f32((factors >> 15u) & 32767u) / 32767., factors >> 30u);
}

fn sample_pixel(source: Image, pos: vec2f,
    plane0: texture_2d<f32>, plane1: texture_2d<f32>, plane2: texture_2d<f32>) -> vec4f {
    let uv = clamp(pos, source.bounds.xy, source.bounds.zw);
    let luma = textureSampleLevel(plane0, filter_linear, uv, 0.);
    let params = source.matrix;
    var color = luma;
    if params.x != 0. {
        var chroma = textureSampleLevel(plane1, filter_linear, uv, 0.).rg;
        if params.x == 2. { chroma.y = textureSampleLevel(plane2, filter_linear, uv, 0.).r; }
        let full = params.y != 0.;
        let y = select((luma.r * 255. - 16.) / 219., luma.r, full);
        let v = (chroma * 255. - vec2f(128.)) / select(224., 255., full);
        let red = y + (2. - 2. * params.z) * v.y;
        let blue = y + (2. - 2. * params.w) * v.x;
        let green = (y - params.z * red - params.w * blue) / (1. - params.z - params.w);
        color = vec4f(saturate(vec3f(red, green, blue)), 1.);
    }
    let fx = source.effects;
    let gray = dot(color.rgb, vec3f(.2126, .7152, .0722));
    let saturated = mix(vec3f(gray), color.rgb, fx.z);
    let adjusted = saturate((saturated - .5) * fx.y + .5 + fx.x);
    let rgb = select(adjusted, 1. - adjusted, fx.w != 0.);
    return vec4f(rgb * color.a, color.a);
}

fn texcoord(top: vec4f, bottom: vec4f, at: vec2f) -> vec2f {
    let row = mix(top, bottom, at.y);
    return mix(row.xy, row.zw, at.x);
}

fn layer(source: Image, at: vec2f,
    plane0: texture_2d<f32>, plane1: texture_2d<f32>, plane2: texture_2d<f32>) -> vec4f {
    var front = vec4f(0.);
    if all(at >= source.rect.xy) && all(at < source.rect.zw) {
        let local = (at - source.rect.xy) / (source.rect.zw - source.rect.xy);
        front = sample_pixel(source, texcoord(source.top, source.bottom, local), plane0, plane1, plane2);
    }
    // Skip the blur entirely underneath an opaque foreground. The separable
    // binomial weights approximate a Gaussian in a single pass over the bars.
    if source.blur.x == 0. || front.a >= 1. { return front; }
    let weights = array<f32, 5>(1., 4., 6., 4., 1.);
    var background = vec4f(0.);
    // Keep the trip count uniform so software adapters can avoid expanding
    // the YUV sampling path 25 times during pipeline compilation.
    let size = i32(source.blur.z);
    for (var y = 0; y < size; y++) {
        for (var x = 0; x < size; x++) {
            let point = at + vec2f(f32(x - 2), f32(y - 2)) * source.blur.xy;
            let uv = texcoord(source.fill_top, source.fill_bottom, point);
            background += weights[x] * weights[y] * sample_pixel(source, uv, plane0, plane1, plane2);
        }
    }
    return front + (1. - front.a) * background / 256.;
}

fn pixel(input: Varyings) -> vec4f {
    let current = layer(images.current, input.uv, y_plane, uv_plane, v_plane);
    if input.progress >= 1. { return current * input.opacity; }
    let previous = layer(images.previous, input.uv, old_y, old_uv, old_v);
    if input.below_slide != 0u {
        // The foreground will attenuate this pixel again after the slide.
        // Compensate for that alpha so clear slide areas never dip to black.
        let remaining = 1. - current.a * input.opacity * input.progress;
        return previous * (input.opacity * (1. - input.progress) / max(remaining, 1e-8));
    }
    return mix(previous, current, input.progress) * input.opacity;
}

@fragment fn fragment(input: Varyings) -> @location(0) vec4f {
    return pixel(input);
}
@fragment fn fragment_linear(input: Varyings) -> @location(0) vec4f {
    let c = pixel(input);
    let rgb = c.rgb / max(c.a, 1e-8);
    let linear = select(pow((rgb + .055) / 1.055, vec3f(2.4)), rgb / 12.92, rgb <= vec3f(.04045));
    return vec4f(linear * c.a, c.a);
}
