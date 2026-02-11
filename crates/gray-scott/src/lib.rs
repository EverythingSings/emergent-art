use wasm_art_core::{Engine, Field};

const DT: f64 = 1.0;

pub struct GrayScott {
    width: usize,
    height: usize,
    u: Vec<f64>,
    v: Vec<f64>,
    u_next: Vec<f64>,
    v_next: Vec<f64>,
    /// Visualization field: (u - v) clamped to [0, 1]
    viz: Field,
    f: f64,
    k: f64,
    du: f64,
    dv: f64,
    steps: u64,
}

impl GrayScott {
    pub fn new(width: usize, height: usize, params: &serde_json::Value) -> Self {
        let n = width * height;
        let f = params.get("f").and_then(|v| v.as_f64()).unwrap_or(0.040);
        let k = params.get("k").and_then(|v| v.as_f64()).unwrap_or(0.060);
        let du = params.get("du").and_then(|v| v.as_f64()).unwrap_or(0.21);
        let dv = params.get("dv").and_then(|v| v.as_f64()).unwrap_or(0.105);

        let mut gs = Self {
            width,
            height,
            u: vec![1.0; n],
            v: vec![0.0; n],
            u_next: vec![0.0; n],
            v_next: vec![0.0; n],
            viz: Field::new(width, height, 1.0),
            f,
            k,
            du,
            dv,
            steps: 0,
        };
        gs.seed_center();
        gs.update_viz();
        gs
    }

    pub fn set_params(&mut self, f: f64, k: f64) {
        self.f = f;
        self.k = k;
    }

    pub fn seed_circle(&mut self, cx: f64, cy: f64, radius: f64) {
        let w = self.width;
        let h = self.height;
        let px = (cx * w as f64) as isize;
        let py = (cy * h as f64) as isize;
        let r = (radius * w as f64) as isize;

        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy <= r * r {
                    let x = ((px + dx).rem_euclid(w as isize)) as usize;
                    let y = ((py + dy).rem_euclid(h as isize)) as usize;
                    let idx = y * w + x;
                    self.v[idx] = 1.0;
                    self.u[idx] = 0.5;
                }
            }
        }
    }

    pub fn reset(&mut self) {
        self.u.fill(1.0);
        self.v.fill(0.0);
        self.u_next.fill(0.0);
        self.v_next.fill(0.0);
        self.steps = 0;
        self.seed_center();
        self.update_viz();
    }

    fn seed_center(&mut self) {
        let w = self.width;
        let h = self.height;
        let cx = w / 2;
        let cy = h / 2;
        let size = w / 10;

        for dy in 0..size {
            for dx in 0..size {
                let x = cx - size / 2 + dx;
                let y = cy - size / 2 + dy;
                if x < w && y < h {
                    let idx = y * w + x;
                    self.v[idx] = 1.0;
                    self.u[idx] = 0.5;
                }
            }
        }
    }

    fn update_viz(&mut self) {
        for i in 0..self.u.len() {
            self.viz.data[i] = (self.u[i] - self.v[i]).clamp(0.0, 1.0);
        }
    }
}

/// 9-point weighted Laplacian with toroidal wrapping.
/// Weights: 0.05 corners, 0.2 edges, -1.0 center.
fn laplacian(grid: &[f64], x: usize, y: usize, w: usize, h: usize) -> f64 {
    let xm = if x == 0 { w - 1 } else { x - 1 };
    let xp = if x == w - 1 { 0 } else { x + 1 };
    let ym = if y == 0 { h - 1 } else { y - 1 };
    let yp = if y == h - 1 { 0 } else { y + 1 };

    let c = grid[y * w + x];
    0.05 * grid[ym * w + xm]
        + 0.2 * grid[ym * w + x]
        + 0.05 * grid[ym * w + xp]
        + 0.2 * grid[y * w + xm]
        - 1.0 * c
        + 0.2 * grid[y * w + xp]
        + 0.05 * grid[yp * w + xm]
        + 0.2 * grid[yp * w + x]
        + 0.05 * grid[yp * w + xp]
}

impl Engine for GrayScott {
    fn step(&mut self, iterations: usize) {
        let w = self.width;
        let h = self.height;
        let f = self.f;
        let k = self.k;
        let du = self.du;
        let dv = self.dv;

        for _ in 0..iterations {
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    let u = self.u[idx];
                    let v = self.v[idx];

                    let lap_u = laplacian(&self.u, x, y, w, h);
                    let lap_v = laplacian(&self.v, x, y, w, h);

                    let uvv = u * v * v;
                    self.u_next[idx] = u + DT * (du * lap_u - uvv + f * (1.0 - u));
                    self.v_next[idx] = v + DT * (dv * lap_v + uvv - (f + k) * v);
                }
            }
            std::mem::swap(&mut self.u, &mut self.u_next);
            std::mem::swap(&mut self.v, &mut self.v_next);
            self.steps += 1;
        }

        self.update_viz();
    }

    fn field(&self) -> &Field {
        &self.viz
    }

    fn width(&self) -> usize {
        self.width
    }

    fn height(&self) -> usize {
        self.height
    }

    fn name(&self) -> &str {
        "gray-scott"
    }

    fn params(&self) -> serde_json::Value {
        serde_json::json!({
            "f": self.f,
            "k": self.k,
            "du": self.du,
            "dv": self.dv,
        })
    }

    fn param_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "f":  { "type": "number", "min": 0.0, "max": 0.1, "default": 0.040, "description": "Feed rate" },
            "k":  { "type": "number", "min": 0.0, "max": 0.1, "default": 0.060, "description": "Kill rate" },
            "du": { "type": "number", "min": 0.0, "max": 1.0, "default": 0.21,  "description": "Diffusion rate of U" },
            "dv": { "type": "number", "min": 0.0, "max": 1.0, "default": 0.105, "description": "Diffusion rate of V" },
        })
    }

    fn step_count(&self) -> u64 {
        self.steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initialization_sets_center_seed() {
        let gs = GrayScott::new(64, 64, &serde_json::json!({}));
        let center = 32 * 64 + 32;
        assert!(gs.v[center] > 0.5);
        assert_eq!(gs.v[0], 0.0);
        assert_eq!(gs.u[0], 1.0);
    }

    #[test]
    fn step_changes_state() {
        let mut gs = GrayScott::new(64, 64, &serde_json::json!({}));
        let v_before: Vec<f64> = gs.v.clone();
        gs.step(1);
        assert_ne!(gs.v, v_before);
    }

    #[test]
    fn laplacian_of_flat_field_is_zero() {
        let grid = vec![5.0; 32 * 32];
        let lap = laplacian(&grid, 16, 16, 32, 32);
        assert!(lap.abs() < 1e-10, "Laplacian of uniform field should be ~0, got {lap}");
    }

    #[test]
    fn reset_restores_initial() {
        let mut gs = GrayScott::new(64, 64, &serde_json::json!({}));
        gs.step(10);
        gs.reset();
        assert_eq!(gs.u[0], 1.0);
        assert_eq!(gs.v[0], 0.0);
        let center = 32 * 64 + 32;
        assert!(gs.v[center] > 0.5);
        assert_eq!(gs.step_count(), 0);
    }

    #[test]
    fn viz_field_dimensions() {
        let gs = GrayScott::new(64, 64, &serde_json::json!({}));
        let f = gs.field();
        assert_eq!(f.width, 64);
        assert_eq!(f.height, 64);
        assert_eq!(f.data.len(), 64 * 64);
    }

    #[test]
    fn engine_trait_name_and_params() {
        let gs = GrayScott::new(32, 32, &serde_json::json!({"f": 0.035, "k": 0.065}));
        assert_eq!(gs.name(), "gray-scott");
        let p = gs.params();
        assert_eq!(p["f"], 0.035);
        assert_eq!(p["k"], 0.065);
    }

    #[test]
    fn seed_circle_places_v() {
        let mut gs = GrayScott::new(64, 64, &serde_json::json!({}));
        gs.seed_circle(0.25, 0.25, 0.05);
        let x = (0.25 * 64.0) as usize;
        let y = (0.25 * 64.0) as usize;
        let idx = y * 64 + x;
        assert!(gs.v[idx] > 0.5);
    }

    #[test]
    fn step_count_tracks() {
        let mut gs = GrayScott::new(32, 32, &serde_json::json!({}));
        assert_eq!(gs.step_count(), 0);
        gs.step(5);
        assert_eq!(gs.step_count(), 5);
        gs.step(3);
        assert_eq!(gs.step_count(), 8);
    }
}
