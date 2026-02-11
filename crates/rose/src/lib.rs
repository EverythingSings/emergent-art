use wasm_art_core::{Engine, Field};

/// Deterministic xorshift64 PRNG.
struct Xorshift64(u64);

impl Xorshift64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 1 } else { seed })
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Random f64 in [0, 1).
    fn next_f64(&mut self) -> f64 {
        (self.next() >> 11) as f64 / ((1u64 << 53) as f64)
    }
}

struct Particle {
    x: f64,
    y: f64,
}

/// Precomputed 2D noise grid for smooth spatial perturbation.
struct NoiseGrid {
    size: usize,
    /// Two channels: dx and dy perturbation, interleaved [dx0, dy0, dx1, dy1, ...]
    data: Vec<f64>,
}

impl NoiseGrid {
    fn new(size: usize, rng: &mut Xorshift64) -> Self {
        let n = size * size;
        let mut data = Vec::with_capacity(n * 2);
        for _ in 0..n {
            data.push(rng.next_f64() * 2.0 - 1.0); // dx in [-1, 1]
            data.push(rng.next_f64() * 2.0 - 1.0); // dy in [-1, 1]
        }
        // Smooth the grid by averaging with neighbors (one pass)
        let mut smoothed = vec![0.0; n * 2];
        for y in 0..size {
            for x in 0..size {
                let mut sx = 0.0;
                let mut sy = 0.0;
                let mut count = 0.0;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = (x as i32 + dx).rem_euclid(size as i32) as usize;
                        let ny = (y as i32 + dy).rem_euclid(size as i32) as usize;
                        let idx = (ny * size + nx) * 2;
                        sx += data[idx];
                        sy += data[idx + 1];
                        count += 1.0;
                    }
                }
                let idx = (y * size + x) * 2;
                smoothed[idx] = sx / count;
                smoothed[idx + 1] = sy / count;
            }
        }
        Self { size, data: smoothed }
    }

    /// Bilinearly interpolate noise at normalized coordinates (0..1, 0..1).
    fn sample(&self, nx: f64, ny: f64) -> (f64, f64) {
        let s = self.size as f64;
        let gx = nx * s;
        let gy = ny * s;
        let x0 = gx.floor() as usize % self.size;
        let y0 = gy.floor() as usize % self.size;
        let x1 = (x0 + 1) % self.size;
        let y1 = (y0 + 1) % self.size;
        let fx = gx.fract();
        let fy = gy.fract();

        let i00 = (y0 * self.size + x0) * 2;
        let i10 = (y0 * self.size + x1) * 2;
        let i01 = (y1 * self.size + x0) * 2;
        let i11 = (y1 * self.size + x1) * 2;

        let dx = self.data[i00] * (1.0 - fx) * (1.0 - fy)
            + self.data[i10] * fx * (1.0 - fy)
            + self.data[i01] * (1.0 - fx) * fy
            + self.data[i11] * fx * fy;
        let dy = self.data[i00 + 1] * (1.0 - fx) * (1.0 - fy)
            + self.data[i10 + 1] * fx * (1.0 - fy)
            + self.data[i01 + 1] * (1.0 - fx) * fy
            + self.data[i11 + 1] * fx * fy;

        (dx, dy)
    }
}

pub struct Rose {
    width: usize,
    height: usize,
    trail: Field,
    viz: Field,
    particles: Vec<Particle>,
    noise: NoiseGrid,
    #[allow(dead_code)]
    rng: Xorshift64,
    phase: f64,
    steps: u64,
    // Parameters
    k_num: u32,
    k_den: u32,
    amplitude: f64,
    angular_speed: f64,
    radial_pull: f64,
    phase_drift: f64,
    noise_strength: f64,
    deposit_amount: f64,
    decay_factor: f64,
    diffuse_radius: usize,
    num_particles: usize,
    k_morph_speed: f64,
    k_morph_range: f64,
}

impl Rose {
    pub fn new(width: usize, height: usize, params: &serde_json::Value) -> Self {
        let k_num = params.get("k_num").and_then(|v| v.as_u64()).unwrap_or(3) as u32;
        let k_den = params.get("k_den").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
        let amplitude = params.get("amplitude").and_then(|v| v.as_f64()).unwrap_or(0.4);
        let angular_speed = params.get("angular_speed").and_then(|v| v.as_f64()).unwrap_or(0.02);
        let radial_pull = params.get("radial_pull").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let phase_drift = params.get("phase_drift").and_then(|v| v.as_f64()).unwrap_or(0.005);
        let noise_strength = params.get("noise_strength").and_then(|v| v.as_f64()).unwrap_or(0.1);
        let deposit_amount = params.get("deposit_amount").and_then(|v| v.as_f64()).unwrap_or(5.0);
        let decay_factor = params.get("decay_factor").and_then(|v| v.as_f64()).unwrap_or(0.95);
        let diffuse_radius = params.get("diffuse_radius").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
        let random_seed = params.get("random_seed").and_then(|v| v.as_u64()).unwrap_or(42);
        let num_particles = params.get("num_particles").and_then(|v| v.as_u64())
            .unwrap_or(((width * height) as f64 * 0.10) as u64) as usize;
        let k_morph_speed = params.get("k_morph_speed").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let k_morph_range = params.get("k_morph_range").and_then(|v| v.as_f64()).unwrap_or(0.0);

        let mut rng = Xorshift64::new(random_seed);
        let noise = NoiseGrid::new(32, &mut rng);

        let w = width as f64;
        let h = height as f64;

        // Spawn particles uniformly across the field
        let particles: Vec<Particle> = (0..num_particles)
            .map(|_| Particle {
                x: rng.next_f64() * w,
                y: rng.next_f64() * h,
            })
            .collect();

        Self {
            width,
            height,
            trail: Field::new(width, height, 0.0),
            viz: Field::new(width, height, 0.0),
            particles,
            noise,
            rng,
            phase: 0.0,
            steps: 0,
            k_num,
            k_den,
            amplitude,
            angular_speed,
            radial_pull,
            phase_drift,
            noise_strength,
            deposit_amount,
            decay_factor,
            diffuse_radius,
            num_particles,
            k_morph_speed,
            k_morph_range,
        }
    }

    pub fn reset(&mut self) {
        let params = serde_json::json!({
            "k_num": self.k_num,
            "k_den": self.k_den,
            "amplitude": self.amplitude,
            "angular_speed": self.angular_speed,
            "radial_pull": self.radial_pull,
            "phase_drift": self.phase_drift,
            "noise_strength": self.noise_strength,
            "deposit_amount": self.deposit_amount,
            "decay_factor": self.decay_factor,
            "diffuse_radius": self.diffuse_radius,
            "num_particles": self.num_particles,
            "k_morph_speed": self.k_morph_speed,
            "k_morph_range": self.k_morph_range,
        });
        *self = Rose::new(self.width, self.height, &params);
    }

    /// Compute flow velocity at a given position.
    /// Returns (vx, vy) combining radial pull toward curve and tangential circulation.
    fn flow_at(&self, x: f64, y: f64) -> (f64, f64) {
        let w = self.width as f64;
        let h = self.height as f64;
        let cx = w / 2.0;
        let cy = h / 2.0;

        let dx = x - cx;
        let dy = y - cy;
        let r = (dx * dx + dy * dy).sqrt();
        let theta = dy.atan2(dx);

        // Rose curve: R(θ) = amplitude * cos(k * θ + phase)
        // k morphs over time: k_base + k_morph_range * sin(steps * k_morph_speed)
        let k_base = self.k_num as f64 / self.k_den.max(1) as f64;
        let k = k_base + self.k_morph_range * (self.steps as f64 * self.k_morph_speed).sin();
        let half_diag = (cx * cx + cy * cy).sqrt();
        let rose_r = (self.amplitude * (k * theta + self.phase).cos()).abs() * half_diag;

        // Radial unit vector
        let eps = 1e-6;
        let r_safe = r.max(eps);
        let rx = dx / r_safe;
        let ry = dy / r_safe;

        // Tangential unit vector (perpendicular to radial, counter-clockwise)
        let tx = -ry;
        let ty = rx;

        // Radial component: pull toward the curve surface
        let radial_delta = rose_r - r;
        let vr = radial_delta * self.radial_pull;

        // Tangential component: circulate around center
        let vt = self.angular_speed * r_safe;

        // Combine
        let vx = vr * rx + vt * tx;
        let vy = vr * ry + vt * ty;

        // Add noise perturbation
        let nx = x / w;
        let ny = y / h;
        let (ndx, ndy) = self.noise.sample(nx, ny);

        (vx + ndx * self.noise_strength, vy + ndy * self.noise_strength)
    }

    fn diffuse_and_decay(&mut self) {
        let w = self.width;
        let h = self.height;
        let r = self.diffuse_radius as isize;
        let kernel_size = ((2 * r + 1) * (2 * r + 1)) as f64;

        let old = self.trail.data.clone();

        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.0;
                for dy in -r..=r {
                    for dx in -r..=r {
                        let nx = ((x as isize + dx).rem_euclid(w as isize)) as usize;
                        let ny = ((y as isize + dy).rem_euclid(h as isize)) as usize;
                        sum += old[ny * w + nx];
                    }
                }
                let avg = sum / kernel_size;
                self.trail.data[y * w + x] = avg * self.decay_factor;
            }
        }
    }

    fn update_viz(&mut self) {
        let max = self.trail.data.iter().cloned().fold(0.0f64, f64::max);
        if max > 0.0 {
            for i in 0..self.trail.data.len() {
                self.viz.data[i] = (self.trail.data[i] / max).clamp(0.0, 1.0);
            }
        } else {
            self.viz.data.fill(0.0);
        }
    }
}

impl Engine for Rose {
    fn step(&mut self, iterations: usize) {
        let w = self.width as f64;
        let h = self.height as f64;

        for _ in 0..iterations {
            for i in 0..self.particles.len() {
                let x = self.particles[i].x;
                let y = self.particles[i].y;

                let (vx, vy) = self.flow_at(x, y);

                let nx = (x + vx).rem_euclid(w);
                let ny = (y + vy).rem_euclid(h);

                self.particles[i].x = nx;
                self.particles[i].y = ny;

                // Deposit trail
                let ix = nx as usize;
                let iy = ny as usize;
                if ix < self.width && iy < self.height {
                    let idx = self.trail.idx(ix, iy);
                    self.trail.data[idx] += self.deposit_amount;
                }
            }

            self.diffuse_and_decay();
            self.phase += self.phase_drift;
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
        "rose"
    }

    fn params(&self) -> serde_json::Value {
        serde_json::json!({
            "k_num": self.k_num,
            "k_den": self.k_den,
            "amplitude": self.amplitude,
            "angular_speed": self.angular_speed,
            "radial_pull": self.radial_pull,
            "phase_drift": self.phase_drift,
            "noise_strength": self.noise_strength,
            "deposit_amount": self.deposit_amount,
            "decay_factor": self.decay_factor,
            "diffuse_radius": self.diffuse_radius,
            "num_particles": self.num_particles,
            "k_morph_speed": self.k_morph_speed,
            "k_morph_range": self.k_morph_range,
            "random_seed": 42,
        })
    }

    fn param_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "k_num":          { "type": "integer","min": 1,   "max": 12,    "default": 3,      "description": "Rose k numerator" },
            "k_den":          { "type": "integer","min": 1,   "max": 12,    "default": 1,      "description": "Rose k denominator" },
            "amplitude":      { "type": "number", "min": 0.1, "max": 1.0,   "default": 0.4,    "description": "Curve scale relative to field" },
            "angular_speed":  { "type": "number", "min": 0.001,"max": 0.1,  "default": 0.02,   "description": "Tangential flow speed" },
            "radial_pull":    { "type": "number", "min": 0.0, "max": 5.0,   "default": 1.0,    "description": "Attraction toward curve surface" },
            "phase_drift":    { "type": "number", "min": 0.0, "max": 0.1,   "default": 0.005,  "description": "Curve rotation per step" },
            "noise_strength": { "type": "number", "min": 0.0, "max": 1.0,   "default": 0.1,    "description": "Flow perturbation strength" },
            "deposit_amount": { "type": "number", "min": 0.1, "max": 20.0,  "default": 5.0,    "description": "Trail deposit per particle" },
            "decay_factor":   { "type": "number", "min": 0.0, "max": 1.0,   "default": 0.95,   "description": "Trail decay multiplier" },
            "diffuse_radius": { "type": "integer","min": 0,   "max": 3,     "default": 1,      "description": "Box blur radius for trail diffusion" },
            "num_particles":  { "type": "integer","min": 100, "max": 100000, "default": "10% of pixels", "description": "Number of particles" },
            "k_morph_speed":  { "type": "number", "min": 0.0, "max": 0.1,   "default": 0.0,    "description": "Rate of k oscillation (0 = disabled)" },
            "k_morph_range":  { "type": "number", "min": 0.0, "max": 8.0,   "default": 0.0,    "description": "Amplitude of k oscillation in petal count" },
            "random_seed":    { "type": "integer","min": 0,   "max": 18446744073709551615u64,    "default": 42,     "description": "PRNG seed" },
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
    fn xorshift_deterministic() {
        let mut rng1 = Xorshift64::new(42);
        let mut rng2 = Xorshift64::new(42);
        for _ in 0..100 {
            assert_eq!(rng1.next(), rng2.next());
        }
    }

    #[test]
    fn xorshift_different_seeds_differ() {
        let mut rng1 = Xorshift64::new(42);
        let mut rng2 = Xorshift64::new(99);
        let same = (0..10).all(|_| rng1.next() == rng2.next());
        assert!(!same);
    }

    #[test]
    fn noise_grid_produces_values_in_range() {
        let mut rng = Xorshift64::new(42);
        let grid = NoiseGrid::new(32, &mut rng);
        for &v in &grid.data {
            assert!(v >= -1.0 && v <= 1.0, "noise value {v} out of range");
        }
    }

    #[test]
    fn noise_grid_bilinear_interpolation() {
        let mut rng = Xorshift64::new(42);
        let grid = NoiseGrid::new(32, &mut rng);
        // Sampling at grid corners should return values
        let (dx, dy) = grid.sample(0.0, 0.0);
        assert!(dx.is_finite() && dy.is_finite());
        // Mid-field sample
        let (dx, dy) = grid.sample(0.5, 0.5);
        assert!(dx.is_finite() && dy.is_finite());
    }

    #[test]
    fn rose_creates_trail() {
        let mut rose = Rose::new(64, 64, &serde_json::json!({}));
        rose.step(10);
        let has_nonzero = rose.trail.data.iter().any(|&v| v > 0.0);
        assert!(has_nonzero, "Rose should deposit trail after stepping");
    }

    #[test]
    fn rose_engine_trait() {
        let rose = Rose::new(32, 32, &serde_json::json!({}));
        assert_eq!(rose.name(), "rose");
        assert_eq!(rose.width(), 32);
        assert_eq!(rose.height(), 32);
        assert_eq!(rose.step_count(), 0);
    }

    #[test]
    fn rose_viz_normalized() {
        let mut rose = Rose::new(64, 64, &serde_json::json!({}));
        rose.step(20);
        let f = rose.field();
        assert!(f.data.iter().all(|&v| (0.0..=1.0).contains(&v)));
    }

    #[test]
    fn rose_deterministic() {
        let mut r1 = Rose::new(32, 32, &serde_json::json!({"random_seed": 123}));
        let mut r2 = Rose::new(32, 32, &serde_json::json!({"random_seed": 123}));
        r1.step(10);
        r2.step(10);
        assert_eq!(r1.trail.data, r2.trail.data);
    }

    #[test]
    fn rose_step_count_tracks() {
        let mut rose = Rose::new(32, 32, &serde_json::json!({"num_particles": 100}));
        rose.step(5);
        assert_eq!(rose.step_count(), 5);
        rose.step(3);
        assert_eq!(rose.step_count(), 8);
    }

    #[test]
    fn rose_reset() {
        let mut rose = Rose::new(32, 32, &serde_json::json!({}));
        rose.step(10);
        rose.reset();
        assert_eq!(rose.step_count(), 0);
    }

    #[test]
    fn rose_rational_k() {
        // k=5/2 should work without panicking
        let mut rose = Rose::new(64, 64, &serde_json::json!({"k_num": 5, "k_den": 2}));
        rose.step(10);
        let has_nonzero = rose.trail.data.iter().any(|&v| v > 0.0);
        assert!(has_nonzero);
    }

    #[test]
    fn rose_morph_changes_geometry() {
        // With morphing enabled, the effective k changes over steps
        let mut rose = Rose::new(64, 64, &serde_json::json!({
            "k_num": 3, "k_morph_speed": 0.05, "k_morph_range": 2.0, "num_particles": 100
        }));
        rose.step(20);
        let has_nonzero = rose.trail.data.iter().any(|&v| v > 0.0);
        assert!(has_nonzero, "Morphing rose should still produce trail");
    }

    #[test]
    fn rose_flow_at_center() {
        let rose = Rose::new(64, 64, &serde_json::json!({}));
        // At center, flow should be finite (no NaN/Inf from division by zero)
        let (vx, vy) = rose.flow_at(32.0, 32.0);
        assert!(vx.is_finite() && vy.is_finite());
    }
}
