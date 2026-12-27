//! Plane geometry, with the same conventions as Ketcher: y grows downwards.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

pub const fn v2(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}

impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        v2(self.x + o.x, self.y + o.y)
    }
}
impl Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 {
        v2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for Vec2 {
    type Output = Vec2;
    fn mul(self, s: f64) -> Vec2 {
        v2(self.x * s, self.y * s)
    }
}
impl Neg for Vec2 {
    type Output = Vec2;
    fn neg(self) -> Vec2 {
        v2(-self.x, -self.y)
    }
}

impl Vec2 {
    pub fn from_angle(angle: f64) -> Vec2 {
        v2(angle.cos(), angle.sin())
    }
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn dist(self, o: Vec2) -> f64 {
        (self - o).len()
    }
    pub fn dot(self, o: Vec2) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: Vec2) -> f64 {
        self.x * o.y - self.y * o.x
    }
    /// Angle of this vector from the x axis.
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }
    /// Signed angle from this vector to another.
    pub fn angle_to(self, o: Vec2) -> f64 {
        self.cross(o).atan2(self.dot(o))
    }
    /// Unit vector, or zero when this vector has no length.
    pub fn normalized(self) -> Vec2 {
        let l = self.len();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }
    pub fn rotate(self, angle: f64) -> Vec2 {
        self.rotate_sc(angle.sin(), angle.cos())
    }
    pub fn rotate_sc(self, sin: f64, cos: f64) -> Vec2 {
        v2(self.x * cos - self.y * sin, self.x * sin + self.y * cos)
    }
    pub fn rotate_around(self, center: Vec2, angle: f64) -> Vec2 {
        (self - center).rotate(angle) + center
    }
    pub fn turn_left(self) -> Vec2 {
        v2(-self.y, self.x)
    }
    pub fn add_scaled(self, o: Vec2, s: f64) -> Vec2 {
        self + o * s
    }
    pub fn lerp(self, o: Vec2, t: f64) -> Vec2 {
        self + (o - self) * t
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

/// Axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    pub fn new(a: Vec2, b: Vec2) -> Rect {
        Rect {
            min: v2(a.x.min(b.x), a.y.min(b.y)),
            max: v2(a.x.max(b.x), a.y.max(b.y)),
        }
    }
    pub fn centered(c: Vec2, w: f64, h: f64) -> Rect {
        Rect {
            min: v2(c.x - w / 2.0, c.y - h / 2.0),
            max: v2(c.x + w / 2.0, c.y + h / 2.0),
        }
    }
    pub fn of_points(points: impl IntoIterator<Item = Vec2>) -> Option<Rect> {
        points.into_iter().fold(None, |acc, p| {
            Some(match acc {
                None => Rect { min: p, max: p },
                Some(r) => r.include(p),
            })
        })
    }
    pub fn include(self, p: Vec2) -> Rect {
        Rect {
            min: v2(self.min.x.min(p.x), self.min.y.min(p.y)),
            max: v2(self.max.x.max(p.x), self.max.y.max(p.y)),
        }
    }
    pub fn union(self, o: Rect) -> Rect {
        self.include(o.min).include(o.max)
    }
    pub fn expand(self, dx: f64, dy: f64) -> Rect {
        Rect {
            min: self.min - v2(dx, dy),
            max: self.max + v2(dx, dy),
        }
    }
    pub fn translate(self, d: Vec2) -> Rect {
        Rect {
            min: self.min + d,
            max: self.max + d,
        }
    }
    pub fn scale(self, s: f64) -> Rect {
        Rect {
            min: self.min * s,
            max: self.max * s,
        }
    }
    pub fn width(self) -> f64 {
        self.max.x - self.min.x
    }
    pub fn height(self) -> f64 {
        self.max.y - self.min.y
    }
    pub fn center(self) -> Vec2 {
        (self.min + self.max) * 0.5
    }
    pub fn contains(self, p: Vec2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn corners(self) -> [Vec2; 4] {
        [
            self.min,
            v2(self.max.x, self.min.y),
            self.max,
            v2(self.min.x, self.max.y),
        ]
    }

    /// How far to travel from `p` along `d` to leave this box: 0 when the ray misses it.
    pub fn shift_ray(self, p: Vec2, d: Vec2) -> f64 {
        let d = d.normalized();
        let r = self.corners().map(|c| c - p);
        let rc = r.map(|v| v.cross(d));
        let rd = r.map(|v| v.dot(d));
        let (mut pid, mut nid) = (None::<usize>, None::<usize>);
        for i in 0..4 {
            let slot = if rc[i] > 0.0 { &mut pid } else { &mut nid };
            if slot.is_none_or(|j| rd[j] < rd[i]) {
                *slot = Some(i);
            }
        }
        let (Some(p), Some(n)) = (pid, nid) else {
            return 0.0;
        };
        let (a, b) = if rd[p] > rd[n] { (n, p) } else { (p, n) };
        rd[a] + rc[a].abs() * (rd[b] - rd[a]) / (rc[a].abs() + rc[b].abs())
    }
}

/// Distance from a point to a segment.
pub fn dist_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 > 0.0 {
        ((p - a).dot(ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.dist(a + ab * t)
}

/// Whether two open segments cross.
pub fn segments_cross(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
    let side = |p: Vec2, q: Vec2, r: Vec2| (q - p).cross(r - p);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

/// Even-odd test for a point inside a polygon.
pub fn in_polygon(p: Vec2, poly: &[Vec2]) -> bool {
    let mut inside = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// Snap an angle to a multiple of `step`, both in radians.
pub fn snap_angle(angle: f64, step: f64) -> f64 {
    (angle / step).round() * step
}
