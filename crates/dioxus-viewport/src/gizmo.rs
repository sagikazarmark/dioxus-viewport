use crate::{Manipulation, Pose, Projection};
use dioxus_viewport_core::Camera;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(crate) struct Framing {
    pub bounds: [[f32; 3]; 2],
    pub pose: Pose,
    pub projection: Projection,
}

impl Framing {
    pub fn camera(self, aspect: f32) -> Camera {
        self.pose.frame(self.bounds, aspect, self.projection)
    }

    pub fn update(&mut self, next: Self, locked: bool) -> Self {
        if !locked {
            *self = next;
        }
        *self
    }
}

type Point = [f64; 2];

// For displacement t along a basis vector, the exact screen displacement
// after perspective division is t * [x,y] / (1 + t*w). Orthographic w = 0.
#[derive(Clone, Copy)]
struct Axis {
    x: f64,
    y: f64,
    w: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Projected {
    pub center: Point,
    axes: [Axis; 3],
    scale: f64,
}

impl Projected {
    pub fn new(
        cam: Camera,
        [width, height]: Point,
        origin: [f64; 3],
        axes: [[f64; 3]; 3],
    ) -> Option<Self> {
        let m = cam.matrix.map(f64::from);
        let row = |i: usize, [x, y, z]: [f64; 3]| m[i] * x + m[4 + i] * y + m[8 + i] * z;
        let w = row(3, origin) + m[15];
        let depth = row(2, origin) + m[14];
        if !(w > 0. && (0. ..=w).contains(&depth)) {
            return None;
        }
        let x = (row(0, origin) + m[12]) / w;
        let y = (row(1, origin) + m[13]) / w;
        let center = [(1. + x) * width / 2., (1. - y) * height / 2.];
        let axes = axes.map(|a| Axis {
            x: (row(0, a) - x * row(3, a)) * width / (2. * w),
            y: (y * row(3, a) - row(1, a)) * height / (2. * w),
            w: row(3, a) / w,
        });
        // Pixels per world mm perpendicular to the viewing direction.
        let scale = m[1].hypot(m[5]).hypot(m[9]) * height / (2. * w);
        (scale.is_finite()
            && scale > 0.
            && axes
                .iter()
                .all(|a| a.x.is_finite() && a.y.is_finite() && a.w.is_finite()))
        .then_some(Self {
            center,
            axes,
            scale,
        })
    }

    pub fn tip(self, axis: usize, pixels: f64) -> Option<Point> {
        let a = self.axes[axis];
        let len = a.x.hypot(a.y);
        // End-on translation is ill-conditioned. Do not invent a direction.
        (len > self.scale * 0.18).then(|| {
            [
                self.center[0] + pixels * a.x / len,
                self.center[1] + pixels * a.y / len,
            ]
        })
    }

    fn plane(self, axis: usize) -> Option<(Axis, Axis)> {
        let a = self.axes[(axis + 1) % 3];
        let b = self.axes[(axis + 2) % 3];
        // Area of the projected unit parallelogram vanishes edge-on.
        ((a.x * b.y - a.y * b.x).abs() > 0.18 * self.scale * self.scale).then_some((a, b))
    }

    pub fn all_available(self) -> bool {
        (0..3).all(|axis| self.tip(axis, 1.).is_some() && self.plane(axis).is_some())
    }

    pub fn ring(self, axis: usize, pixels: f64) -> Option<[Point; 64]> {
        let (a, b) = self.plane(axis)?;
        // Keep even the nearest arc in front of the eye at extreme zoom-out.
        let r = (pixels / self.scale).min(0.35 / a.w.hypot(b.w));
        Some(std::array::from_fn(|i| {
            let (s, c) = (TAU * i as f64 / 64.).sin_cos();
            let t = r / (1. + r * (c * a.w + s * b.w));
            [
                self.center[0] + t * (c * a.x + s * b.x),
                self.center[1] + t * (c * a.y + s * b.y),
            ]
        }))
    }

    fn angle(self, axis: usize, [x, y]: Point) -> Option<f64> {
        let (a, b) = self.plane(axis)?;
        let (x, y) = (x - self.center[0], y - self.center[1]);
        if x.hypot(y) < 3. {
            return None;
        }
        // Invert the projected plane at this pointer. Reject the horizon and
        // points behind it instead of jumping 180° as the ray goes parallel.
        let u = x * b.y - y * b.x;
        let v = y * a.x - x * a.y;
        let det = a.x * b.y - a.y * b.x;
        let d = det - a.w * u - b.w * v;
        (d / det > 0.05).then(|| (v / d).atan2(u / d))
    }
}

pub(crate) struct Gesture {
    frame: Projected,
    axis: usize,
    snap: bool,
    start: Point,
    rotation: Option<Rotation>,
    last_delta: f64,
}

struct Rotation {
    start: f64,
    previous: f64,
    turns: i32,
}

impl Gesture {
    pub fn start(
        frame: Projected,
        axis: usize,
        rotation: bool,
        snap: bool,
        start: Point,
    ) -> Option<Self> {
        let rotation = if rotation {
            let angle = frame.angle(axis, start)?;
            Some(Rotation {
                start: angle,
                previous: angle,
                turns: 0,
            })
        } else {
            frame.tip(axis, 1.)?;
            None
        };
        Some(Self {
            frame,
            axis,
            snap,
            start,
            rotation,
            last_delta: 0.,
        })
    }

    pub fn update(&mut self, point: Point) -> Option<Manipulation> {
        let axis = self.axis;
        let rotation = self.rotation.is_some();
        let mut delta = if let Some(r) = &mut self.rotation {
            let angle = self.frame.angle(axis, point)?;
            // Count branch crossings, not incremental floating-point deltas.
            // A return to the exact start point then reports exactly zero.
            if angle - r.previous > PI {
                r.turns -= 1;
            } else if angle - r.previous < -PI {
                r.turns += 1;
            }
            r.previous = angle;
            (angle - r.start).to_degrees() + f64::from(r.turns) * 360.
        } else {
            let a = self.frame.axes[axis];
            let dx = point[0] - self.start[0];
            let dy = point[1] - self.start[1];
            let t = (a.x * dx + a.y * dy) / (a.x * a.x + a.y * a.y);
            let d = 1. - a.w * t;
            if d <= 0.05 {
                return None;
            }
            t / d
        };
        if self.snap {
            let step = if rotation { 15. } else { 1. };
            delta = (delta / step).round() * step;
        }
        if !delta.is_finite() || delta == self.last_delta {
            return None;
        }
        self.last_delta = delta;
        Some(Manipulation::Move {
            axis,
            rotation,
            delta,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Orientation;

    const AXES: [[f64; 3]; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    const BOUNDS: [[f32; 3]; 2] = [[-60., -30., 0.], [60., 30., 18.]];

    #[test]
    fn lock_preserves_independent_views_until_release() {
        for orientation in [Orientation::Isometric, Orientation::Top, Orientation::Front] {
            let mut view = Framing {
                pose: Pose::oriented(orientation),
                projection: Projection::Orthographic,
                bounds: BOUNDS,
            };
            let before = view.camera(1.7);
            let next = Framing {
                bounds: [[5., 8., 1.], [100., 220., 83.]],
                pose: Pose::default(),
                projection: Projection::Perspective,
            };
            for _ in 0..100 {
                assert_eq!(view.update(next, true).camera(1.7), before);
            }
            assert_ne!(view.update(next, false).camera(1.7), before);
            assert_eq!(view.camera(1.7), next.camera(1.7));
        }
    }

    #[test]
    fn project_and_invert_local_axes_and_rings() {
        let axes = [AXES[1], AXES[2], AXES[0]];
        let origin = [14., 7., 8.];
        let size = [513.25, 318.5];
        let pose = Pose::oriented(Orientation::Isometric);
        for projection in [Projection::Orthographic, Projection::Perspective] {
            for dpr in [1_f64, 1.25, 2.] {
                let [w, h] = size.map(|n| (n * dpr).round() as f32);
                let cam = pose.frame(BOUNDS, w / h, projection);
                let p = Projected::new(cam, size, origin, axes).unwrap();
                assert!(p.all_available());
                for (i, a) in axes.iter().enumerate() {
                    let start = p.tip(i, 78.).unwrap();
                    let mut drag = Gesture::start(p, i, false, false, start).unwrap();
                    for mm in [6., -19., 78.] {
                        let moved = std::array::from_fn(|j| origin[j] + mm * a[j]);
                        let end = Projected::new(cam, size, moved, axes).unwrap().center;
                        let point = std::array::from_fn(|j| start[j] + end[j] - p.center[j]);
                        let Some(Manipulation::Move {
                            axis,
                            rotation: false,
                            delta,
                        }) = drag.update(point)
                        else {
                            panic!()
                        };
                        assert_eq!(i, axis);
                        assert!((mm - delta).abs() < 1e-8);
                        assert_eq!(drag.update(point), None);
                    }
                    let ring = p.ring(i, 42.).unwrap();
                    let mut drag = Gesture::start(p, i, true, false, ring[0]).unwrap();
                    for j in 1..=144 {
                        let point = ring[j % 64];
                        let Some(Manipulation::Move {
                            axis,
                            rotation: true,
                            delta,
                        }) = drag.update(point)
                        else {
                            panic!()
                        };
                        assert_eq!(i, axis);
                        assert!((j as f64 * 360. / 64. - delta).abs() < 1e-8);
                        assert_eq!(drag.update(point), None);
                    }
                    for j in (0..144).rev() {
                        drag.update(ring[j % 64]);
                    }
                    assert_eq!(drag.last_delta, 0.);
                }
            }
        }
    }

    #[test]
    fn top_view_snaps_signed_totals_and_rejects_singular_handles() {
        let pose = Pose::oriented(Orientation::Top);
        let cam = pose.frame(BOUNDS, 1., Projection::Orthographic);
        let p = Projected::new(cam, [400.; 2], [0.; 3], AXES).unwrap();
        assert!(!p.all_available());
        assert_eq!(p.center, [200.; 2]);
        assert_eq!(p.tip(2, 80.), None);
        assert_eq!(p.ring(0, 42.), None);
        assert!(Gesture::start(p, 2, false, true, p.center).is_none());
        assert!(Gesture::start(p, 1, true, true, [180., 200.]).is_none());
        let mut drag = Gesture::start(p, 0, false, true, [280., 200.]).unwrap();
        assert_eq!(drag.update([280. - 0.4 * p.scale, 200.]), None);
        assert_eq!(
            drag.update([280. - 2.6 * p.scale, 247.]),
            Some(Manipulation::Move {
                axis: 0,
                rotation: false,
                delta: -3.
            })
        );
        assert_eq!(
            drag.update([280., 200.]),
            Some(Manipulation::Move {
                axis: 0,
                rotation: false,
                delta: 0.
            })
        );
        let mut drag = Gesture::start(p, 2, true, true, [240., 200.]).unwrap();
        assert_eq!(drag.update(p.center), None);
        assert_eq!(
            drag.update([240., 210.]),
            Some(Manipulation::Move {
                axis: 2,
                rotation: true,
                delta: -15.
            })
        );
        assert_eq!(drag.update([240., 211.]), None);
        assert_eq!(
            drag.update([200., 160.]),
            Some(Manipulation::Move {
                axis: 2,
                rotation: true,
                delta: 90.
            })
        );
    }
}
