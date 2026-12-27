//! Offline generator for the sample library, without fonts, external artwork or network.
//! Run cargo run --release -p presenter --example render_sample_backdrops at repository root.
use std::f32::consts::{PI, TAU};
type Rgb = [f32; 3];
fn rgb(code: u32) -> Rgb {
    [
        (code >> 16) as f32,
        ((code >> 8) & 255) as f32,
        (code & 255) as f32,
    ]
}
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t.clamp(0., 1.))
}
fn lum(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|c| a[c] + b[c] * t)
}
fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^= n >> 16;
    n as f32 / u32::MAX as f32
}
fn ease(t: f32) -> f32 {
    let s = t.clamp(0., 1.);
    s * s * (3. - 2. * s)
}
fn noise(x: f32, y: f32) -> f32 {
    let (a, b) = (x.floor() as i32, y.floor() as i32);
    let (u, v) = (ease(x - x.floor()), ease(y - y.floor()));
    (hash(a, b) * (1. - u) + hash(a + 1, b) * u) * (1. - v)
        + (hash(a, b + 1) * (1. - u) + hash(a + 1, b + 1) * u) * v
}
fn fbm(mut x: f32, mut y: f32, oct: u32) -> f32 {
    let mut sum = 0.;
    let mut factor = 0.52;
    for _ in 0..oct {
        sum += factor * noise(x, y);
        (x, y) = (1.76 * x - 1.02 * y + 2.7, 1.02 * x + 1.76 * y - 3.4);
        factor *= 0.48;
    }
    sum
}
fn draw(id: usize, x: f32, y: f32) -> Rgb {
    let grain = hash((x * 1920.) as i32, (y * 1080.) as i32) - 0.5;
    let ax = x * 16. / 9.;
    let c = match id {
        0 => {
            // Folded light
            let (dx, dy) = (ax - 1.39, y - 0.42);
            let r = dx.hypot(dy);
            let angle = dy.atan2(dx);
            let glow = (-r * r * 2.2).exp();
            let mut c = mix(rgb(0x060f21), rgb(0x14286c), glow);
            for i in 0..9 {
                let f = i as f32;
                let v = r + 0.135 * (2. * angle + 4.1 * r + f * 0.14).sin() - f * 0.058 - 0.022;
                let light = if i < 4 {
                    rgb(0x3ba1ff)
                } else if i < 7 {
                    rgb(0x885bff)
                } else {
                    rgb(0xcb81f0)
                };
                c = lum(c, light, (-v.abs() * 42.).exp() * (0.12 + 0.43 * glow));
                if v > 0. && v < 0.053 {
                    c = lum(c, light, (1. - v / 0.053) * 0.15);
                }
            }
            c
        }
        1 | 4 => {
            // Layered alpine horizon at dawn and at blue hour
            let blue = id == 4;
            let sky = if blue {
                [0x071c34, 0x337598, 0xf2837a, 0xf5bf82]
            } else {
                [0x382049, 0xef705c, 0xfdbb71, 0xffd784]
            };
            let d = if blue { 0.33 } else { 0.72 };
            let radius = ((x - d) * 1.778).hypot(y - 0.425);
            let mut c = mix(rgb(sky[0]), rgb(sky[1]), ease(y * 2.2));
            let clouds = fbm(ax * 2., y * 10., 6);
            c = mix(
                c,
                rgb(sky[2]),
                ease((y - 0.26) * 3.8 + (clouds - 0.45) * 0.45),
            );
            c = mix(c, rgb(sky[3]), (-radius * 4.2).exp() * 1.32);
            c = lum(
                c,
                rgb(0xffecab),
                0.15 * clouds * ease(1. - (y - 0.36).abs() * 4.),
            );
            if radius < 0.111 {
                c = mix(rgb(0xffedbd), rgb(0xfff8e4), ease(1. - y));
            }
            for i in 0..8 {
                let f = i as f32;
                let k = if blue { -x } else { x };
                let ridge = 0.42
                    + f * 0.065
                    + (k * PI * 2.4 + f * 1.9).cos() * 0.057
                    + (fbm(k * 7. + f * 8., 5. + f * 23., 9) - 0.42) * 0.23
                    - 0.095 * (k.abs() - 0.5).abs();
                if y > ridge {
                    let front = if blue { 0x04111f } else { 0x130f25 };
                    let back = if blue { 0x728a9a } else { 0xb55756 };
                    c = mix(
                        rgb(back),
                        rgb(front),
                        ((f / 6.6).powf(0.67) + (y - ridge) * 0.43).clamp(0., 1.),
                    );
                    c = lum(c, rgb(0xe98270), (-radius * 4.6).exp() * (7. - f) / 10.);
                }
            }
            c
        }
        2 => {
            // Tide
            let mut c = mix(rgb(0x06172b), rgb(0x124961), x * 0.85);
            let t = fbm(x * 3. + 5., y * 3., 5);
            let w = (y - 0.55 + 0.21 * (x * 4.4 - 0.6).cos() + 0.31 * (t - 0.6)).abs();
            let k = fbm(x * 10. + t, y * 14. + t * 5., 7);
            c = mix(c, rgb(0x13bfb5), (-w * 5.).exp() * (0.3 + k));
            c = lum(
                c,
                rgb(0x85e5d5),
                (-w * 8.7).exp() * ease(k * 3.3 - 1.05) * 0.72,
            );
            for i in 0..21 {
                let f = i as f32;
                let a =
                    y - 0.42 + 0.17 * (x * 4.8 + f * 0.025).cos() + 0.21 * (t - 0.5) - f * 0.012;
                c = lum(c, rgb(0xb4faed), (-a.abs() * 430.).exp() * 0.48);
            }
            c
        }
        3 => {
            // Aurora and stars
            let t = fbm(ax * 2.7, y * 2.2, 7);
            let k = fbm(ax * 3.4 + 2. * t, y * 4.7 - 1.65 * t, 7);
            let v = y - 0.55 + (x * 4.1 + 0.95).sin() * 0.28 + (t - 0.45) * 0.4;
            let mut c = mix(rgb(0x04091b), rgb(0x361953), 0.85 * k);
            let color = mix(rgb(0xff4365), rgb(0x2263ee), ease(x * 0.88 + t * 0.6));
            let wisps = (t * 10. + k * 18. + v * 5.).cos() * 0.5 + 0.5;
            c = lum(
                c,
                color,
                (-v.abs() * 6.9).exp() * (0.24 + 0.7 * wisps + 1.7 * (k - 0.45).max(0.)),
            );
            let star = hash((x * 1920.) as i32, (y * 1080.) as i32);
            if star > 0.998 {
                c = lum(c, rgb(0xcde9ff), 0.2 + (star - 0.998) * 350.);
            }
            c
        }
        _ => {
            // Ember
            let mut c = mix(rgb(0x190a24), rgb(0xa93238), ease((x + y) * 0.58));
            for i in 0..10 {
                let f = i as f32;
                let r = (ax - 1.5 + f * 0.042).hypot(y - 0.93 + f * 0.042);
                let distance = r - (0.25 + f * 0.039 + (y * TAU - f * 0.25).sin() * 0.053);
                c = lum(
                    c,
                    mix(rgb(0xffb55f), rgb(0xff3667), f * 0.1),
                    (-distance.abs() * 32.).exp() * 0.4,
                );
            }
            c
        }
    };
    lum(c, [1., 1., 1.], grain * 6.)
}
fn main() {
    let out = std::path::Path::new("apps/presenter/assets/samples");
    for (id, name) in ["orbit", "daybreak", "tide", "aurora", "summit", "ember"]
        .iter()
        .enumerate()
    {
        let img = image::RgbImage::from_fn(1920, 1080, |x, y| {
            image::Rgb(
                draw(id, x as f32 / 1920., y as f32 / 1080.)
                    .map(|p| p.round().clamp(0., 255.) as u8),
            )
        });
        let file = std::fs::File::create(out.join(format!("{name}.jpg"))).unwrap();
        image::codecs::jpeg::JpegEncoder::new_with_quality(file, 91)
            .encode_image(&img)
            .unwrap();
    }
}
