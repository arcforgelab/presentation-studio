//! Open licensed Phosphor icons. Code points are from phosphor-icons/web regular.
//! Source and MIT license are recorded alongside the bundled font.
use egui::{
    Align2, Color32, FontFamily, FontId, Rect, RichText, Shape, Stroke, StrokeKind, Ui, Vec2,
};
#[derive(Clone, Copy)]
pub enum Icon {
    Search,
    Text,
    Theme,
    Play,
    Edit,
    Reflow,
    Bible,
    More,
    Media,
    Live,
    Circle,
    Audio,
    Stage,
    Timer,
    Message,
    Announcements,
    Monitor,
    Menu,
    Props,
    Macro,
    Plus,
    Grid,
    Table,
    Easy,
    Next,
    Clear,
    Video,
    Settings,
    Library,
    Playlist,
    Slide,
    Import,
    Notifications,
    Status,
    ChevronUp,
    ChevronDown,
    ChevronRight,
    Filter,
    Folder,
    Globe,
    Shuffle,
    Download,
    Sparkle,
    Lightning,
    Star,
    Heart,
    Catalog,
    LookDefault,
    Notes,
    Timeline,
    Target,
    Transition,
}
impl Icon {
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Search => "\u{e30c}",
            Self::Text => "\u{e6ee}",
            Self::Theme => "\u{e464}",
            Self::Play => "\u{e3d0}",
            Self::Edit => "\u{e3b4}",
            Self::Reflow => "\u{e48a}",
            Self::Bible => "\u{e0e6}",
            Self::More => "\u{e1fe}",
            Self::Media => "\u{e2ca}",
            Self::Live => "\u{e0f2}",
            Self::Circle => "\u{e18a}",
            Self::Audio => "\u{e340}",
            Self::Stage => "\u{e3a8}",
            Self::Timer => "\u{e492}",
            Self::Announcements => "\u{e132}",
            Self::Monitor => "\u{e342}",
            Self::Menu => "\u{e2f2}",
            Self::Message => "\u{e398}",
            Self::Props => "\u{e466}",
            Self::Macro => "\u{e85e}",
            Self::Plus => "\u{e3d4}",
            Self::Grid => "\u{e296}",
            Self::Table => "\u{e2f2}",
            Self::Easy => "\u{e2f0}",
            Self::Next => "\u{e5a6}",
            Self::Clear => "\u{e4f6}",
            Self::Video => "\u{e4da}",
            Self::Settings => "\u{e270}",
            Self::Library => "\u{e0e6}",
            Self::Playlist => "\u{e2f2}",
            Self::Slide => "\u{e23a}",
            Self::Import => "\u{e20c}",
            Self::Notifications => "\u{e0ce}",
            Self::Status => "\u{e4c4}",
            Self::ChevronUp => "\u{e13c}",
            Self::ChevronDown => "\u{e136}",
            Self::ChevronRight => "\u{e13a}",
            Self::Filter => "\u{e266}",
            Self::Folder => "\u{e24a}",
            Self::Globe => "\u{e288}",
            Self::Shuffle => "\u{e422}",
            Self::Download => "\u{e03e}",
            Self::Sparkle => "\u{e6a2}",
            Self::Lightning => "\u{e2de}",
            Self::Star => "\u{e46a}",
            Self::Heart => "\u{e2a8}",
            Self::Catalog => "\u{e036}",
            Self::LookDefault => "\u{ea64}",
            Self::Notes => "\u{e198}",
            Self::Timeline => "\u{e67c}",
            Self::Target => "\u{e47c}",
            Self::Transition => "\u{e792}",
        }
    }
    pub fn font(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name("studio-icons".into()))
    }
    pub fn text(self, size: f32) -> RichText {
        RichText::new(self.glyph()).font(Self::font(size))
    }
    pub fn button(self, ui: &mut Ui, label: &str) -> egui::Response {
        ui.add(
            egui::Button::new(self.text(18.0))
                .frame(false)
                .min_size(Vec2::splat(25.0)),
        )
        .on_hover_text(label)
    }
    pub fn paint(self, ui: &Ui, center: egui::Pos2, size: f32, color: Color32) {
        if size <= 0.
            || !ui.is_rect_visible(Rect::from_center_size(center, Vec2::splat(size * 1.4)))
        {
            return;
        }
        if matches!(self, Self::Catalog) {
            crate::brand::mark(ui, Rect::from_center_size(center, Vec2::splat(size)), None);
            return;
        }
        let scale = size / 20.;
        let p = ui.painter();
        let at = |x: f32, y: f32| center + Vec2::new(x, y) * scale;
        let stroke = |w: f32| Stroke::new((w * scale).max(0.8), color);
        let line = |x, y, a, b, w| {
            p.line_segment([at(x, y), at(a, b)], stroke(w));
        };
        let tile = |x: f32, y: f32, w: f32, h: f32, r: f32| {
            p.rect_filled(
                Rect::from_min_size(at(x, y), Vec2::new(w, h) * scale),
                r * scale,
                color,
            );
        };
        let poly = |points: &[(f32, f32)]| {
            p.add(Shape::convex_polygon(
                points.iter().map(|&(x, y)| at(x, y)).collect(),
                color,
                Stroke::NONE,
            ));
        };
        let font = |text: &str, pt: f32, heavy: bool| {
            let font = if heavy {
                FontId::new(pt * scale, FontFamily::Name("studio-ui-bold".into()))
            } else {
                FontId::proportional(pt * scale)
            };
            p.text(center, Align2::CENTER_CENTER, text, font, color);
        };
        match self {
            Self::Play => poly(&[
                (-7., -5.8),
                (-6., -7.4),
                (-4., -7.3),
                (7., -1.8),
                (8., 0.),
                (7., 1.7),
                (-4., 7.),
                (-6., 7.),
                (-7., 5.8),
            ]),
            Self::Search => {
                p.circle_stroke(at(-2.25, -2.4), 6.1 * scale, stroke(1.65));
                line(2., 2., 8.5, 8.5, 1.8);
            }
            Self::Text => font("Aa", 15.5, false),
            Self::More => {
                for x in [-8., 0., 8.] {
                    p.circle_filled(at(x, 0.), 2.45 * scale, color);
                }
            }
            Self::Edit => {
                poly(&[
                    (-5.8, 1.),
                    (2.6, -7.4),
                    (5.2, -4.8),
                    (-3.2, 3.6),
                    (-6.9, 4.7),
                ]);
                poly(&[(3.4, -8.2), (4.8, -9.5), (7.4, -6.9), (6., -5.6)]);
                tile(-9., 6., 18., 3., 0.);
            }
            Self::Theme => {
                for y in [-9., -3., 3.] {
                    tile(-9., y, 5.5, 5.3, 0.6);
                }
                poly(&[(2., -8.), (7., -3.), (2., 2.), (-2.7, -3.)]);
                tile(4., 2., 5., 6., 0.5);
                tile(-2., 4., 5., 4., 0.5);
            }
            Self::Reflow => {
                line(-7., -4., -7., -7., 1.6);
                line(-7., -7., 7., -7., 1.6);
                line(7., -7., 7., -4., 1.6);
                line(0., -7., 0., 7., 2.);
                line(-3., 7., 3., 7., 1.7);
                line(-9., 2., -4., -1.7, 1.5);
                line(-4., -1.7, 4., 1.7, 1.5);
                line(4., 1.7, 9., -2., 1.5);
            }
            Self::Bible => {
                tile(-7., -9., 14., 16., 1.);
                tile(-7., 8., 14., 1., 0.);
                let ink = Stroke::new(1.7 * scale, Color32::from_gray(77));
                p.line_segment([at(0., -6.), at(0., 3.5)], ink);
                p.line_segment([at(-3., -3.), at(3., -3.)], ink);
            }
            Self::Library | Self::Slide => {
                poly(&[(-8., -6.5), (-4., -5.), (-4., 5.), (-8., 6.5)]);
                poly(&[
                    (-2.7, -4.8),
                    (7.6, -7.),
                    (7.6, 7.),
                    (-2.7, 4.8),
                    (2., 2.3),
                    (2., -2.3),
                ]);
            }
            Self::Audio => {
                let w = 2.;
                line(-4., -5.5, 7., -8., 3.);
                line(-4., -5., -4., 5.2, w);
                line(7., -8., 7., 3., w);
                p.circle_filled(at(-6.1, 5.3), 3. * scale, color);
                p.circle_filled(at(4.9, 3.), 3. * scale, color);
            }
            Self::Media => {
                p.circle_filled(at(-1.8, -6.2), 1.9 * scale, color);
                poly(&[(-9., 2.), (-6., -1.5), (-2., 2.5), (-6.8, 7.), (-9., 6.)]);
                poly(&[(-5., 8.), (4.2, -3.5), (9., 0.), (9., 7.), (8., 8.)]);
            }
            Self::Grid => {
                for x in [-8., 1.] {
                    for y in [-8., 1.] {
                        tile(x, y, 7.4, 7.4, 0.35);
                    }
                }
            }
            Self::Table | Self::Menu => {
                for y in [-7., -1., 5.] {
                    tile(-8.5, y, 17., 2.4, 0.45);
                }
            }
            Self::Easy => font("T", 18., true),
            Self::Playlist => {
                for y in [-6., -1., 4.] {
                    tile(-7.5, y, 2., 2., 0.5);
                    tile(-3.5, y, 11., 2., 0.5);
                }
            }
            Self::Next => {
                poly(&[(-9., -8.), (-5., -8.), (2., 0.), (-5., 8.), (-9., 8.)]);
                poly(&[(-2.4, -8.), (9., -8.), (9., 8.), (-2.4, 8.), (4.5, 0.)]);
            }
            Self::LookDefault => {
                for x in [-3.7, 3.7] {
                    p.circle_stroke(at(x, -3.2), 2.45 * scale, stroke(1.3));
                }
                line(-1.2, -3., 1.2, -3., 1.3);
                for sign in [-1., 1.] {
                    poly(&[
                        (0., 1.),
                        (2.4 * sign, 0.),
                        (5.7 * sign, 2.6),
                        (4.1 * sign, 5.6),
                        (1.2 * sign, 4.7),
                        (0., 3.5),
                    ]);
                    poly(&[
                        (4.1 * sign, 5.6),
                        (5.7 * sign, 2.6),
                        (7.6 * sign, 3.5),
                        (9.3 * sign, 2.),
                        (8. * sign, 4.9),
                        (6.3 * sign, 5.8),
                    ]);
                }
            }
            Self::Live => {
                p.circle_filled(center, 3.1 * scale, color);
                for r in [5.8, 8.65] {
                    for sign in [-1., 1.] {
                        p.add(Shape::line(
                            (0..=10)
                                .map(|i| {
                                    let angle = (i as f32 - 5.) * 0.153;
                                    at(sign * r * angle.cos(), r * angle.sin())
                                })
                                .collect(),
                            stroke(1.2),
                        ));
                    }
                }
            }
            Self::Video => {
                tile(-8.5, -5., 11., 10., 0.8);
                poly(&[(4., -2.5), (9., -5.5), (9., 5.5), (4., 2.5)]);
            }
            Self::Stage => {
                p.circle_filled(at(0., -6.1), 2.6 * scale, color);
                poly(&[(-4., -2.), (4., -2.), (6., 1.), (-6., 1.)]);
                tile(-6.7, 2., 13.4, 2., 0.5);
                tile(-2., 4., 4., 5., 0.4);
            }
            Self::Message => {
                poly(&[
                    (-8., -1.),
                    (9., -8.),
                    (2., 9.),
                    (0., 2.),
                    (5., -4.),
                    (-1.6, 0.8),
                ]);
            }
            Self::Announcements => {
                tile(-8., -4., 4.5, 8., 0.5);
                poly(&[(-2., -4.), (8., -7.), (8., 7.), (-2., 4.)]);
                line(-5., 3., -3., 8., 2.5);
            }
            Self::Monitor => {
                p.rect_stroke(
                    Rect::from_two_pos(at(-8.4, -5.8), at(8.4, 5.8)),
                    0.,
                    stroke(1.4),
                    StrokeKind::Inside,
                );
                for y in [-2., 0.2, 2.4] {
                    line(-5.2, y, 5.2, y, 0.9);
                }
            }
            Self::Props => {
                poly(&[(0., -9.), (7., -4.8), (0., -0.4), (-7., -4.8)]);
                for y in [-1., 2.5, 6.] {
                    line(-8., y - 2., 0., y + 2., 1.5);
                    line(0., y + 2., 8., y - 2., 1.5);
                }
            }
            Self::Macro => {
                for sign in [-1., 1.] {
                    let x = 8.3 * sign;
                    line(x, -8.6, x, 8.6, 1.4);
                    for y in [-8.6, 8.6] {
                        line(x, y, sign * 5.8, y, 1.4);
                    }
                }
                p.line(
                    vec![
                        at(-5., 5.6),
                        at(-5., -5.6),
                        at(0., 1.8),
                        at(5., -5.6),
                        at(5., 5.6),
                    ],
                    stroke(1.6),
                );
            }
            Self::Notifications => {
                let points = [
                    (-8., 5.),
                    (-6., 2.),
                    (-5., -4.),
                    (-3., -7.),
                    (0., -8.),
                    (3., -7.),
                    (5., -4.),
                    (6., 2.),
                    (8., 5.),
                ];
                poly(&points);
                p.circle_filled(at(0., 7.), 1.7 * scale, color);
            }
            Self::Transition => {
                for x in [-9., -5., -1., 3.] {
                    tile(x, -7., 3., 2., 0.);
                    tile(x, 5., 3., 2., 0.);
                }
                line(-9., -4., -9., 4., 1.);
                line(-5., -4., -5., 4., 1.);
                poly(&[(1., -4.), (4., -4.), (9., 0.), (4., 4.), (1., 4.), (5., 0.)]);
            }
            Self::Target => {
                for radius in [4.5, 8.] {
                    p.circle_stroke(center, radius * scale, stroke(1.55));
                }
                p.circle_filled(center, 2.15 * scale, color);
            }
            Self::Filter => {
                p.circle_stroke(center, 8. * scale, stroke(1.3));
                for (y, w) in [(-3., 10.), (0., 7.), (3., 4.)] {
                    line(-w / 2., y, w / 2., y, 1.2);
                }
            }
            Self::Circle => {}
            _ => {
                p.text(
                    center,
                    Align2::CENTER_CENTER,
                    self.glyph(),
                    Self::font(size),
                    color,
                );
            }
        }
    }
}
