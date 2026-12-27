//! Alpha-only filters. Box blur and dilation have linear work per scanline,
//! independent of the radius. Textures are cached at their actual raster scale.
use image::{Pixel, Rgba, RgbaImage};
use presenter_core::TextEffects;
use std::collections::VecDeque;

fn filter(channel: &[u8], size: [usize; 2], radius: usize, dilate: bool) -> Vec<u8> {
    if radius == 0 {
        return channel.to_vec();
    }
    let [width, height] = size;
    let mut a = channel.to_vec();
    let mut b = vec![0u8; a.len()];
    let mut queue = VecDeque::<usize>::with_capacity(radius * 2 + 1);
    for (lines, length, stride, step) in [(height, width, width, 1), (width, height, 1, width)] {
        for line in 0..lines {
            let at = |x: usize| line * stride + x * step;
            let mut sum = 0u32;
            let mut added = 0;
            queue.clear();
            for x in 0..length {
                while added < length.min(x + radius + 1) {
                    if dilate {
                        while queue.back().is_some_and(|&i| a[at(i)] <= a[at(added)]) {
                            queue.pop_back();
                        }
                        queue.push_back(added);
                    } else {
                        sum += u32::from(a[at(added)]);
                    }
                    added += 1;
                }
                if dilate {
                    if queue.front().is_some_and(|i| *i + radius < x) {
                        queue.pop_front();
                    }
                    b[at(x)] = a[at(queue[0])];
                } else {
                    if x > radius {
                        sum -= u32::from(a[at(x - radius - 1)]);
                    }
                    b[at(x)] = (sum / (radius * 2 + 1) as u32) as u8;
                }
            }
        }
        std::mem::swap(&mut a, &mut b);
    }
    a
}

pub(super) fn composite(image: &mut RgbaImage, e: &TextEffects, scale: f32) {
    let shadow = e.shadow && e.shadow_opacity > 0. && e.shadow_color[3] > 0;
    let outline = e.outline_width > 0. && e.outline_color[3] > 0;
    if !shadow && !outline {
        return;
    }
    let size = [image.width() as usize, image.height() as usize];
    let alpha = image.pixels().map(|p| p.0[3]).collect::<Vec<_>>();
    let stroke = outline.then(|| {
        filter(
            &alpha,
            size,
            (e.outline_width * scale).round().clamp(1., 128.) as usize,
            true,
        )
    });
    let shadow_alpha = shadow.then(|| {
        let radius = (e.shadow_radius * scale * 0.6).round().clamp(0., 192.) as usize;
        let first = filter(stroke.as_deref().unwrap_or(&alpha), size, radius, false);
        filter(&first, size, radius, false)
    });
    let (sin, cos) = e.shadow_angle.to_radians().sin_cos();
    let distance = (e.shadow_offset * scale).clamp(-32768., 32768.);
    let dx = (cos * distance).round() as i64;
    let dy = (sin * distance).round() as i64;
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        if pixel.0[3] == 255 {
            continue;
        }
        let mut result = Rgba([0; 4]);
        let sx = i64::from(x) - dx;
        let sy = i64::from(y) - dy;
        if let Some(values) = &shadow_alpha
            && (0..size[0] as i64).contains(&sx)
            && (0..size[1] as i64).contains(&sy)
        {
            let a = values[sy as usize * size[0] + sx as usize];
            result = Rgba(e.shadow_color);
            result.0[3] =
                (f32::from(a) * e.shadow_opacity * f32::from(result.0[3]) / 255.).round() as u8;
        }
        if let Some(values) = &stroke {
            let a = values[y as usize * size[0] + x as usize];
            let mut c = Rgba(e.outline_color);
            c.0[3] = (u16::from(a) * u16::from(c.0[3]) / 255) as u8;
            result.blend(&c);
        }
        result.blend(pixel);
        *pixel = result;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alpha_filters_do_not_wrap_around_rows() {
        let mut a = [0; 25];
        a[10] = 255;
        let r = filter(&a, [5, 5], 1, true);
        assert_eq!(r.iter().filter(|v| **v > 0).count(), 6);
        assert_eq!(r[9], 0);
        let r = filter(&a, [5, 5], 1, false);
        assert_eq!(r[11], 28);
        assert_eq!(r[9], 0);
        assert_eq!(filter(&[20, 50], [2, 1], 100, true), vec![50, 50]);
    }
}
