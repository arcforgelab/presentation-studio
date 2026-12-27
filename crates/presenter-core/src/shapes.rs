//! Editable shape parameters. Custom vertices are stored in ten-thousandths
//! of the object's own bounding box, independent of slide or output resolution.
use crate::ShapeKind;

pub const MAX_PATH_VERTICES: usize = 1024;
pub const VERTEX_SCALE: u16 = 10_000;

impl ShapeKind {
    pub fn is_extended(&self) -> bool {
        !matches!(self, Self::Rectangle | Self::Line | Self::Ellipse)
    }
    pub fn closed(&self) -> bool {
        !matches!(self, Self::Line | Self::Custom { closed: false, .. })
    }
    pub fn validate(&self) -> Result<(), String> {
        let valid = match self {
            Self::RoundedRectangle { radius } => *radius <= 50,
            Self::Polygon { sides } => (3..=64).contains(sides),
            Self::Star { points, depth } => (3..=64).contains(points) && (1..=99).contains(depth),
            Self::Custom { points, closed } => {
                ((if *closed { 3 } else { 2 })..=MAX_PATH_VERTICES).contains(&points.len())
                    && points.iter().flatten().all(|p| *p <= VERTEX_SCALE)
                    && points.windows(2).all(|pair| pair[0] != pair[1])
                    && (!closed || points.first() != points.last())
            }
            _ => true,
        };
        valid
            .then_some(())
            .ok_or_else(|| "Invalid shape geometry".into())
    }
    /// Coordinates in the unrotated object. The caller handles flips,
    /// rotation and the final placement on the slide.
    pub fn path(&self, width: f32, height: f32) -> Vec<[f32; 2]> {
        use std::f32::consts::{FRAC_PI_2, TAU};
        if !width.is_finite()
            || !height.is_finite()
            || width <= 0.
            || height <= 0.
            || self.validate().is_err()
        {
            return Vec::new();
        }
        let unit = |points: &[[f32; 2]]| {
            points
                .iter()
                .map(|[x, y]| [x * width, y * height])
                .collect()
        };
        let regular = |count: usize, inner: f32, start: f32| {
            let mut min = [f32::MAX; 2];
            let mut max = [f32::MIN; 2];
            let mut vertices: Vec<_> = (0..count)
                .map(|i| {
                    let a = start + i as f32 * TAU / count as f32;
                    let r = if i % 2 == 1 { inner } else { 1. };
                    let point = [a.cos() * r, a.sin() * r];
                    for axis in 0..2 {
                        min[axis] = min[axis].min(point[axis]);
                        max[axis] = max[axis].max(point[axis]);
                    }
                    point
                })
                .collect();
            for v in &mut vertices {
                for axis in 0..2 {
                    v[axis] =
                        (v[axis] - min[axis]) / (max[axis] - min[axis]) * [width, height][axis];
                }
            }
            vertices
        };
        match self {
            Self::Rectangle | Self::RoundedRectangle { radius: 0 } => {
                unit(&[[0., 0.], [1., 0.], [1., 1.], [0., 1.]])
            }
            Self::RoundedRectangle { radius } => {
                let r = width.min(height) * f32::from(*radius) * 0.01;
                let mut path = Vec::with_capacity(52);
                for (i, [cx, cy]) in [
                    [width - r, r],
                    [width - r, height - r],
                    [r, height - r],
                    [r, r],
                ]
                .iter()
                .enumerate()
                {
                    for j in 0..=12 {
                        let a = (i as f32 - 1. + j as f32 / 12.) * FRAC_PI_2;
                        path.push([cx + r * a.cos(), cy + r * a.sin()]);
                    }
                }
                path
            }
            Self::Line => unit(&[[0., 0.], [1., 1.]]),
            Self::Ellipse => regular(64, 1., 0.),
            Self::Triangle => unit(&[[0.5, 0.], [1., 1.], [0., 1.]]),
            Self::RightTriangle => unit(&[[0., 0.], [1., 1.], [0., 1.]]),
            Self::Diamond => unit(&[[0.5, 0.], [1., 0.5], [0.5, 1.], [0., 0.5]]),
            Self::Polygon { sides } => regular(
                usize::from(*sides),
                1.,
                if sides % 2 == 0 { 0. } else { -FRAC_PI_2 },
            ),
            Self::Star { points, depth } => regular(
                usize::from(*points) * 2,
                f32::from(*depth) * 0.01,
                -FRAC_PI_2,
            ),
            Self::Arrow => unit(&[
                [0., 0.25],
                [0.57, 0.25],
                [0.57, 0.],
                [1., 0.5],
                [0.57, 1.],
                [0.57, 0.75],
                [0., 0.75],
            ]),
            Self::DoubleArrow => unit(&[
                [0., 0.5],
                [0.3, 0.],
                [0.3, 0.25],
                [0.7, 0.25],
                [0.7, 0.],
                [1., 0.5],
                [0.7, 1.],
                [0.7, 0.75],
                [0.3, 0.75],
                [0.3, 1.],
            ]),
            Self::Custom { points, .. } => points
                .iter()
                .map(|[x, y]| {
                    [
                        f32::from(*x) * width / f32::from(VERTEX_SCALE),
                        f32::from(*y) * height / f32::from(VERTEX_SCALE),
                    ]
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_geometry_scales_and_validates_before_allocation() {
        let path = ShapeKind::Custom {
            points: vec![[0, 5000], [2500, 2500], [10000, 5000]],
            closed: false,
        };
        assert_eq!(
            path.path(320., 200.),
            vec![[0., 100.], [80., 50.], [320., 100.]]
        );
        assert!(!path.closed());
        assert_eq!(
            serde_json::from_slice::<ShapeKind>(&serde_json::to_vec(&path).unwrap()).unwrap(),
            path
        );
        for invalid in [
            ShapeKind::Star {
                points: 2,
                depth: 50,
            },
            ShapeKind::Polygon { sides: 66 },
            ShapeKind::RoundedRectangle { radius: 51 },
            ShapeKind::Custom {
                points: vec![[0, 0], [0, 0]],
                closed: false,
            },
            ShapeKind::Custom {
                points: vec![[0, 0], [10001, 0]],
                closed: false,
            },
            ShapeKind::Custom {
                points: vec![[0, 0], [100, 1]],
                closed: true,
            },
            ShapeKind::Custom {
                points: vec![[0, 0]; 1025],
                closed: true,
            },
        ] {
            assert!(invalid.validate().is_err() && invalid.path(300., 100.).is_empty());
        }
    }
    #[test]
    fn presets_fill_their_selection_box_without_changing_legacy_identifiers() {
        for kind in [
            ShapeKind::Rectangle,
            ShapeKind::RoundedRectangle { radius: 17 },
            ShapeKind::Diamond,
            ShapeKind::Ellipse,
            ShapeKind::Arrow,
            ShapeKind::DoubleArrow,
            ShapeKind::Triangle,
            ShapeKind::RightTriangle,
            ShapeKind::Star {
                points: 5,
                depth: 42,
            },
            ShapeKind::Polygon { sides: 5 },
        ] {
            assert!(kind.closed());
            let vertices = kind.path(320., 110.);
            for (axis, limit) in [320., 110.].into_iter().enumerate() {
                assert!(vertices.iter().any(|v| v[axis].abs() < 0.001));
                assert!(vertices.iter().any(|v| (v[axis] - limit).abs() < 0.001));
                assert!(
                    vertices
                        .iter()
                        .all(|v| v[axis] >= -0.001 && v[axis] <= limit + 0.001)
                );
            }
        }
        assert_eq!(
            serde_json::to_string(&ShapeKind::Rectangle).unwrap(),
            "\"rectangle\""
        );
        assert_eq!(
            serde_json::to_string(&ShapeKind::Ellipse).unwrap(),
            "\"ellipse\""
        );
    }
}
