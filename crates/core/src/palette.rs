/// OKLab color — perceptually uniform color space.
/// L: lightness [0,1], a: green-red [-0.5,0.5], b: blue-yellow [-0.5,0.5]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OkLab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

impl OkLab {
    pub fn new(l: f64, a: f64, b: f64) -> Self {
        Self { l, a, b }
    }

    /// Convert linear sRGB [0,1] to OKLab.
    pub fn from_linear_srgb(r: f64, g: f64, b: f64) -> Self {
        let l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
        let m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
        let s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;

        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();

        Self {
            l: 0.2104542553 * l_ + 0.7936177850 * m_ - 0.0040720468 * s_,
            a: 1.9779984951 * l_ - 2.4285922050 * m_ + 0.4505937099 * s_,
            b: 0.0259040371 * l_ + 0.7827717662 * m_ - 0.8086757660 * s_,
        }
    }

    /// Convert OKLab to linear sRGB [0,1].
    pub fn to_linear_srgb(&self) -> (f64, f64, f64) {
        let l_ = self.l + 0.3963377774 * self.a + 0.2158037573 * self.b;
        let m_ = self.l - 0.1055613458 * self.a - 0.0638541728 * self.b;
        let s_ = self.l - 0.0894841775 * self.a - 1.2914855480 * self.b;

        let l = l_ * l_ * l_;
        let m = m_ * m_ * m_;
        let s = s_ * s_ * s_;

        let r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s;
        let g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s;
        let b = -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s;

        (r, g, b)
    }

    /// Convert OKLab to sRGB [0,255] bytes with gamma.
    pub fn to_srgb_u8(&self) -> [u8; 3] {
        let (r, g, b) = self.to_linear_srgb();
        [
            linear_to_srgb_u8(r),
            linear_to_srgb_u8(g),
            linear_to_srgb_u8(b),
        ]
    }

    /// Linear interpolation between two OKLab colors.
    pub fn lerp(&self, other: &OkLab, t: f64) -> OkLab {
        OkLab {
            l: self.l + (other.l - self.l) * t,
            a: self.a + (other.a - self.a) * t,
            b: self.b + (other.b - self.b) * t,
        }
    }
}

/// Convert sRGB u8 to OKLab via linear sRGB.
pub fn srgb_u8_to_oklab(r: u8, g: u8, b: u8) -> OkLab {
    OkLab::from_linear_srgb(
        srgb_to_linear(r as f64 / 255.0),
        srgb_to_linear(g as f64 / 255.0),
        srgb_to_linear(b as f64 / 255.0),
    )
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn linear_to_srgb_u8(c: f64) -> u8 {
    (linear_to_srgb(c.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8
}

/// A palette defined by positioned color stops in OKLab space.
/// Pure sample function: f64 [0,1] → [u8; 4] (RGBA).
#[derive(Clone)]
pub struct Palette {
    pub name: &'static str,
    stops: Vec<(f64, OkLab)>,
}

impl Palette {
    pub fn new(name: &'static str, stops: Vec<(f64, OkLab)>) -> Self {
        assert!(stops.len() >= 2, "Palette needs at least 2 stops");
        Self { name, stops }
    }

    /// Sample the palette at position t ∈ [0, 1] → RGBA bytes.
    pub fn sample(&self, t: f64) -> [u8; 4] {
        let t = t.clamp(0.0, 1.0);

        // Find the two stops to interpolate between
        let mut i = 0;
        while i < self.stops.len() - 1 && self.stops[i + 1].0 < t {
            i += 1;
        }
        if i >= self.stops.len() - 1 {
            let rgb = self.stops.last().unwrap().1.to_srgb_u8();
            return [rgb[0], rgb[1], rgb[2], 255];
        }

        let (t0, c0) = &self.stops[i];
        let (t1, c1) = &self.stops[i + 1];

        let frac = if (t1 - t0).abs() < 1e-10 {
            0.0
        } else {
            ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)
        };

        let color = c0.lerp(c1, frac);
        let rgb = color.to_srgb_u8();
        [rgb[0], rgb[1], rgb[2], 255]
    }
}

/// Built-in palettes.
pub fn builtin_palettes() -> Vec<Palette> {
    vec![
        Palette::new("ocean", vec![
            (0.00, srgb_u8_to_oklab(10, 10, 40)),
            (0.25, srgb_u8_to_oklab(20, 40, 180)),
            (0.50, srgb_u8_to_oklab(40, 200, 220)),
            (0.75, srgb_u8_to_oklab(240, 245, 250)),
            (1.00, srgb_u8_to_oklab(220, 160, 40)),
        ]),
        Palette::new("ember", vec![
            (0.00, srgb_u8_to_oklab(10, 5, 5)),
            (0.30, srgb_u8_to_oklab(140, 20, 10)),
            (0.60, srgb_u8_to_oklab(230, 120, 20)),
            (0.85, srgb_u8_to_oklab(255, 230, 80)),
            (1.00, srgb_u8_to_oklab(255, 255, 240)),
        ]),
        Palette::new("moss", vec![
            (0.00, srgb_u8_to_oklab(5, 10, 5)),
            (0.25, srgb_u8_to_oklab(15, 60, 30)),
            (0.50, srgb_u8_to_oklab(40, 140, 60)),
            (0.75, srgb_u8_to_oklab(160, 210, 120)),
            (1.00, srgb_u8_to_oklab(240, 250, 230)),
        ]),
        Palette::new("bone", vec![
            (0.00, srgb_u8_to_oklab(15, 15, 20)),
            (0.50, srgb_u8_to_oklab(120, 130, 140)),
            (1.00, srgb_u8_to_oklab(235, 230, 225)),
        ]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_round_trip() {
        // Test that sRGB → OKLab → sRGB round-trips within 1 unit
        let test_colors: Vec<(u8, u8, u8)> = vec![
            (0, 0, 0),
            (255, 255, 255),
            (255, 0, 0),
            (0, 255, 0),
            (0, 0, 255),
            (128, 64, 200),
        ];

        for (r, g, b) in test_colors {
            let lab = srgb_u8_to_oklab(r, g, b);
            let [r2, g2, b2] = lab.to_srgb_u8();
            assert!(
                (r as i16 - r2 as i16).unsigned_abs() <= 1
                    && (g as i16 - g2 as i16).unsigned_abs() <= 1
                    && (b as i16 - b2 as i16).unsigned_abs() <= 1,
                "Round trip failed for ({r},{g},{b}) -> ({r2},{g2},{b2})"
            );
        }
    }

    #[test]
    fn palette_endpoints() {
        let palettes = builtin_palettes();
        let p = &palettes[0]; // ocean
        let start = p.sample(0.0);
        let end = p.sample(1.0);
        // Start should be near navy (10, 10, 40)
        assert!(start[0] < 20);
        assert!(start[3] == 255);
        // End should be near amber (220, 160, 40)
        assert!(end[0] > 200);
        assert!(end[3] == 255);
    }

    #[test]
    fn palette_midpoint_interpolation() {
        let p = Palette::new("test", vec![
            (0.0, OkLab::new(0.0, 0.0, 0.0)),
            (1.0, OkLab::new(1.0, 0.0, 0.0)),
        ]);
        let mid = p.sample(0.5);
        // Should be roughly mid-gray
        assert!(mid[0] > 80 && mid[0] < 180, "midpoint R={}", mid[0]);
    }

    #[test]
    fn palette_clamps_out_of_range() {
        let p = &builtin_palettes()[0];
        let below = p.sample(-0.5);
        let above = p.sample(1.5);
        let start = p.sample(0.0);
        let end = p.sample(1.0);
        assert_eq!(below, start);
        assert_eq!(above, end);
    }
}
