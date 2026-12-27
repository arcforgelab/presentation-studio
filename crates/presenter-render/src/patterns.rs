//! Identical procedural test images for the control panel and native outputs.
use super::*;
use egui::{Align2, FontId, Stroke, vec2};
use presenter_core::{CardKind, OutputConfig, ScreenTest};
use std::f32::consts::TAU;

impl Renderer {
    pub fn test_card(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        test: &ScreenTest,
        output: &OutputConfig,
        time: f32,
    ) {
        if !ui.is_rect_visible(rect) || !rect.is_positive() {
            return;
        }
        let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let color = |r: u8, g: u8, b: u8| {
            if test.invert {
                Color32::from_rgb(255 - r, 255 - g, 255 - b)
            } else {
                Color32::from_rgb(r, g, b)
            }
        };
        let black = color(0, 0, 0);
        let white = color(255, 255, 255);
        let size = rect.size();
        let at = |u: f32, v: f32| rect.min + vec2(size.x * u, size.y * v);
        let s = (size.x / output.width.max(1) as f32).clamp(0.125, 4.);
        let line = |a, b, c| {
            p.line_segment([a, b], Stroke::new(s.max(0.58), c));
        };
        if test.shown {
            p.rect_filled(rect, 0., black);
            match test.pattern {
                CardKind::Grid | CardKind::Radar => {
                    if test.grid {
                        let interval = test.spacing.clamp(8, 1000);
                        let lines = |horizontal: bool, extent: u32| {
                            let count = (extent / interval).min(900) as i32;
                            for i in -count / 2..=count / 2 {
                                let f = 0.5 + (i as f32 * interval as f32) / extent.max(1) as f32;
                                let c = if i == 0 {
                                    color(239, 21, 217)
                                } else if i % 5 == 0 {
                                    color(138, 158, 191)
                                } else {
                                    color(85, 93, 109)
                                };
                                if horizontal {
                                    line(at(0., f), at(1., f), c);
                                } else {
                                    line(at(f, 0.), at(f, 1.), c);
                                }
                            }
                        };
                        lines(false, output.width);
                        lines(true, output.height);
                    }
                    if test.pattern == CardKind::Radar {
                        let a = time * 1.8;
                        for i in 0..80 {
                            let angle = a - i as f32 * 0.007;
                            let d = vec2(angle.cos(), angle.sin()) * size.y * 0.45;
                            p.line_segment(
                                [rect.center(), rect.center() + d],
                                Stroke::new(
                                    (size.y * 0.004).max(1.),
                                    Color32::from_rgba_unmultiplied(
                                        255,
                                        236,
                                        0,
                                        (255 - i * 3) as u8,
                                    ),
                                ),
                            );
                        }
                    } else {
                        if test.diagonals {
                            line(rect.left_top(), rect.right_bottom(), color(104, 252, 82));
                            line(rect.left_bottom(), rect.right_top(), color(104, 252, 82));
                        }
                        if test.circles {
                            for offset in [-1., 0., 1.] {
                                p.circle_stroke(
                                    rect.center() + vec2(size.y * offset, 0.),
                                    size.y * 0.495,
                                    Stroke::new(s.max(0.8), color(244, 224, 33)),
                                );
                            }
                        }
                    }
                    p.rect_stroke(
                        rect,
                        0.,
                        Stroke::new(1., color(47, 210, 230)),
                        egui::StrokeKind::Inside,
                    );
                }
                CardKind::Bars => {
                    for (i, [r, g, b]) in [
                        [230, 230, 230],
                        [230, 230, 0],
                        [0, 230, 230],
                        [0, 230, 0],
                        [230, 0, 230],
                        [230, 0, 0],
                        [0, 0, 230],
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        p.rect_filled(
                            Rect::from_min_max(
                                at(i as f32 / 7., 0.),
                                at((i + 1) as f32 / 7., 0.78),
                            ),
                            0.,
                            color(r, g, b),
                        );
                    }
                    for i in 0..8 {
                        let v = (i * 36) as u8;
                        p.rect_filled(
                            Rect::from_min_max(
                                at(i as f32 / 8., 0.82),
                                at((i + 1) as f32 / 8., 1.),
                            ),
                            0.,
                            color(v, v, v),
                        );
                    }
                }
                CardKind::Focus => {
                    for y in 0..10 {
                        for x in 0..16 {
                            let c = if (x + y) % 2 == 0 { white } else { black };
                            p.rect_filled(
                                Rect::from_min_max(
                                    at(x as f32 / 16., y as f32 / 10.),
                                    at((x + 1) as f32 / 16., (y + 1) as f32 / 10.),
                                ),
                                0.,
                                c,
                            );
                        }
                    }
                    for i in 0..72 {
                        let f = i as f32 * TAU / 72.;
                        p.line_segment(
                            [
                                rect.center(),
                                rect.center() + vec2(f.cos(), f.sin()) * size.y * 0.32,
                            ],
                            Stroke::new(
                                (size.x / 350.).max(0.5),
                                if i % 2 == 0 { white } else { black },
                            ),
                        );
                    }
                }
                CardKind::Grayscale => {
                    for i in 0..256 {
                        let x = i as f32 / 256.;
                        let x1 = (i + 1) as f32 / 256.;
                        let v = i as u8;
                        let q = 255 - (i / 16 * 17) as u8;
                        p.rect_filled(
                            Rect::from_min_max(at(x, 0.), at(x1, 0.5)),
                            0.,
                            color(v, v, v),
                        );
                        p.rect_filled(
                            Rect::from_min_max(at(x, 0.5), at(x1, 1.)),
                            0.,
                            color(q, q, q),
                        );
                    }
                }
                CardKind::White => {
                    p.rect_filled(rect, 0., white);
                }
                CardKind::Black | CardKind::Bounce => {}
                CardKind::Lines => {
                    let x = (time / 4.).fract();
                    p.line_segment(
                        [at(x, 0.), at(x, 1.)],
                        Stroke::new(2. * s.max(1.), color(247, 224, 31)),
                    );
                }
                CardKind::Sync => {
                    let t = time.fract();
                    p.circle_filled(
                        at(0.5, 0.34),
                        size.y * 0.155,
                        if t < 0.1 {
                            color(101, 255, 94)
                        } else {
                            color(64, 80, 80)
                        },
                    );
                    for i in 0..21 {
                        let x = 0.1 + i as f32 * 0.04;
                        line(at(x, 0.67), at(x, 0.83), white);
                    }
                    p.circle_filled(at(0.1 + t * 0.8, 0.75), size.y * 0.04, color(245, 214, 52));
                }
            }
            if test.pattern == CardKind::Bounce || test.logo.is_some() {
                let center = if test.pattern == CardKind::Bounce {
                    let tri = |v: f32| 1. - ((v % 2.) - 1.).abs();
                    at(0.08 + 0.84 * tri(time / 4.), 0.13 + 0.74 * tri(time / 2.6))
                } else {
                    rect.center()
                };
                let badge = Rect::from_center_size(center, Vec2::splat(size.y * 0.16));
                if let Some(path) = test.logo.as_deref().filter(|x| *x != "@ekkya") {
                    if let Some(texture) = self.image_texture(ui.ctx(), path) {
                        paint_texture(&p, texture, badge, 0., 0, Color32::WHITE);
                    }
                } else {
                    p.rect_filled(badge, badge.width() * 0.28, Color32::from_rgb(81, 70, 230));
                    for (i, h) in [0.15, 0.44, 0.67, 0.29, 0.49, 0.18].into_iter().enumerate() {
                        let w = badge.width();
                        p.rect_filled(
                            Rect::from_center_size(
                                center + vec2((i as f32 - 2.5) * w * 0.13, 0.),
                                vec2(w * 0.079, h * w),
                            ),
                            w * 0.04,
                            Color32::WHITE,
                        );
                    }
                }
            }
        }
        if test.identify {
            let title = match &output.target {
                presenter_core::OutputTarget::System {
                    monitor: Some(id), ..
                } => id.as_str(),
                _ => "Ekkya Studio",
            };
            let desc = format!("{} × {}", output.width, output.height);
            let box_rect = Rect::from_min_max(at(0.15, 0.05), at(0.85, 0.40));
            p.rect_filled(box_rect, 4., Color32::from_black_alpha(166));
            for (v, label, scale) in [
                (0.125, output.name.as_str(), 0.103),
                (0.247, title, 0.065),
                (0.336, &desc, 0.052),
            ] {
                p.text(
                    at(0.5, v),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional((size.y * scale).max(8.)),
                    Color32::WHITE,
                );
            }
            p.rect_stroke(
                rect,
                0.,
                Stroke::new(2., Color32::from_rgb(20, 206, 221)),
                egui::StrokeKind::Inside,
            );
        }
    }
}
