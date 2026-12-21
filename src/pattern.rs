//! The lattice patterns: each a smooth function of three phases (one cell is 2π each way) whose
//! zero surface is the middle of the lattice's wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern { Gyroid, SchwarzP, Diamond, Iwp, Round, Square, Honeycomb, Voronoi }

/// The organic patterns, made by the mesher.
pub const ALL: [Pattern; 4] = [Pattern::Gyroid, Pattern::SchwarzP, Pattern::Diamond, Pattern::Iwp];
/// The patterns of holes, made by the sheet. Voronoi is for hollow bodies only.
pub const SIMPLE: [Pattern; 4] = [Pattern::Round, Pattern::Square, Pattern::Honeycomb, Pattern::Voronoi];

impl Pattern {
    pub fn from_id(id: &str) -> Option<Pattern> { ALL.into_iter().chain(SIMPLE).find(|p| p.id() == id) }
    pub fn simple(self) -> bool { SIMPLE.contains(&self) }
    pub fn id(self) -> &'static str { match self { Pattern::Gyroid => "gyroid", Pattern::SchwarzP => "schwarz-p", Pattern::Diamond => "diamond", Pattern::Iwp => "i-wp", Pattern::Round => "holes", Pattern::Square => "squares", Pattern::Honeycomb => "honeycomb", Pattern::Voronoi => "voronoi" } }
    pub fn name(self) -> &'static str { match self { Pattern::Gyroid => "Gyroid", Pattern::SchwarzP => "Schwarz P", Pattern::Diamond => "Diamond", Pattern::Iwp => "I-WP", Pattern::Round => "Round holes", Pattern::Square => "Squares", Pattern::Honeycomb => "Honeycomb", Pattern::Voronoi => "Voronoi" } }
    /// Typical size of the gradient on the surface, to scale the field's floor.
    pub fn slope(self) -> f64 { match self { Pattern::Iwp => 3.0, Pattern::Diamond => 1.0, _ => 1.5 } }
    /// Wall area (middle surface) in one cell of side 1.
    pub fn area(self) -> f64 { match self { Pattern::Gyroid => 3.09, Pattern::SchwarzP => 2.35, Pattern::Diamond => 3.84, Pattern::Iwp => 3.46, _ => 0.0 } }
    /// The thickest wall, as a share of the cell, that still leaves the pattern open.
    pub fn max_wall(self) -> f64 { match self { Pattern::Gyroid => 0.25, Pattern::SchwarzP => 0.25, Pattern::Diamond => 0.18, _ => 0.15 } }
    /// The narrowest opening through the pattern before the wall's thickness, as a share of the cell.
    pub fn opening(self) -> f64 { match self { Pattern::Gyroid => 0.45, Pattern::SchwarzP => 0.5, Pattern::Diamond => 0.33, _ => 0.27 } }
    pub fn eval(self, a: f64, b: f64, c: f64) -> (f64, [f64; 3]) {
        let ((sa, ca), (sb, cb), (sc, cc)) = (a.sin_cos(), b.sin_cos(), c.sin_cos());
        match self {
            Pattern::Gyroid => (sa * cb + sb * cc + sc * ca, [ca * cb - sc * sa, cb * cc - sa * sb, cc * ca - sb * sc]),
            Pattern::SchwarzP => (ca + cb + cc, [-sa, -sb, -sc]),
            Pattern::Diamond => (
                sa * sb * sc + sa * cb * cc + ca * sb * cc + ca * cb * sc,
                [ca * sb * sc + ca * cb * cc - sa * sb * cc - sa * cb * sc, sa * cb * sc - sa * sb * cc + ca * cb * cc - ca * sb * sc, sa * sb * cc - sa * cb * sc - ca * sb * sc + ca * cb * cc],
            ),
            // cos 2x = 2cos²x - 1, sin 2x = 2 sin x cos x
            Pattern::Iwp => (
                2.0 * (ca * cb + cb * cc + cc * ca - ca * ca - cb * cb - cc * cc) + 3.0,
                [2.0 * sa * (2.0 * ca - cb - cc), 2.0 * sb * (2.0 * cb - ca - cc), 2.0 * sc * (2.0 * cc - ca - cb)],
            ),
            Pattern::Round | Pattern::Square | Pattern::Honeycomb | Pattern::Voronoi => (1.0, [0.0; 3]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gradients_match_the_functions() {
        for p in ALL {
            for q in [[0.3, 1.1, 2.0], [4.0, 5.5, 0.7], [2.2, 3.3, 6.0]] {
                let g = p.eval(q[0], q[1], q[2]).1;
                for k in 0..3 {
                    let (mut a, mut b) = (q, q);
                    a[k] -= 1e-5;
                    b[k] += 1e-5;
                    let n = (p.eval(b[0], b[1], b[2]).0 - p.eval(a[0], a[1], a[2]).0) / 2e-5;
                    assert!((n - g[k]).abs() < 1e-6, "{p:?} {k}");
                }
            }
        }
    }
}
