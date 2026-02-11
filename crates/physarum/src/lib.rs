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
    angle: f64,
}

pub struct Physarum {
    width: usize,
    height: usize,
    trail: Field,
    viz: Field,
    particles: Vec<Particle>,
    rng: Xorshift64,
    steps: u64,
    // Parameters
    sensor_angle: f64,
    sensor_distance: f64,
    turn_speed: f64,
    move_speed: f64,
    deposit_amount: f64,
    decay_factor: f64,
    diffuse_radius: usize,
    num_particles: usize,
}

impl Physarum {
    pub fn new(width: usize, height: usize, params: &serde_json::Value) -> Self {
        let sensor_angle = params.get("sensor_angle").and_then(|v| v.as_f64()).unwrap_or(0.6);
        let sensor_distance = params.get("sensor_distance").and_then(|v| v.as_f64()).unwrap_or(9.0);
        let turn_speed = params.get("turn_speed").and_then(|v| v.as_f64()).unwrap_or(0.4);
        let move_speed = params.get("move_speed").and_then(|v| v.as_f64()).unwrap_or(1.0);
        let deposit_amount = params.get("deposit_amount").and_then(|v| v.as_f64()).unwrap_or(5.0);
        let decay_factor = params.get("decay_factor").and_then(|v| v.as_f64()).unwrap_or(0.9);
        let diffuse_radius = params.get("diffuse_radius").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
        let random_seed = params.get("random_seed").and_then(|v| v.as_u64()).unwrap_or(42);
        let num_particles = params.get("num_particles").and_then(|v| v.as_u64())
            .unwrap_or(((width * height) as f64 * 0.15) as u64) as usize;

        let mut rng = Xorshift64::new(random_seed);
        let w = width as f64;
        let h = height as f64;

        // Spawn particles in a circle near center
        let cx = w / 2.0;
        let cy = h / 2.0;
        let spawn_radius = w.min(h) * 0.3;
        let particles: Vec<Particle> = (0..num_particles)
            .map(|_| {
                let angle = rng.next_f64() * std::f64::consts::TAU;
                let r = rng.next_f64().sqrt() * spawn_radius;
                Particle {
                    x: cx + r * angle.cos(),
                    y: cy + r * angle.sin(),
                    angle: rng.next_f64() * std::f64::consts::TAU,
                }
            })
            .collect();

        Self {
            width,
            height,
            trail: Field::new(width, height, 0.0),
            viz: Field::new(width, height, 0.0),
            particles,
            rng,
            steps: 0,
            sensor_angle,
            sensor_distance,
            turn_speed,
            move_speed,
            deposit_amount,
            decay_factor,
            diffuse_radius,
            num_particles,
        }
    }

    pub fn reset(&mut self) {
        let params = serde_json::json!({
            "sensor_angle": self.sensor_angle,
            "sensor_distance": self.sensor_distance,
            "turn_speed": self.turn_speed,
            "move_speed": self.move_speed,
            "deposit_amount": self.deposit_amount,
            "decay_factor": self.decay_factor,
            "diffuse_radius": self.diffuse_radius,
            "num_particles": self.num_particles,
        });
        *self = Physarum::new(self.width, self.height, &params);
    }

    fn sense(&self, x: f64, y: f64, angle: f64) -> f64 {
        let sx = x + angle.cos() * self.sensor_distance;
        let sy = y + angle.sin() * self.sensor_distance;
        let ix = (sx.rem_euclid(self.width as f64)) as usize;
        let iy = (sy.rem_euclid(self.height as f64)) as usize;
        self.trail.get(ix.min(self.width - 1), iy.min(self.height - 1))
    }

    fn diffuse_and_decay(&mut self) {
        let w = self.width;
        let h = self.height;
        let r = self.diffuse_radius as isize;
        let kernel_size = ((2 * r + 1) * (2 * r + 1)) as f64;

        // Copy current trail for reading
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
        // Normalize trail to [0,1] for visualization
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

impl Engine for Physarum {
    fn step(&mut self, iterations: usize) {
        let w = self.width as f64;
        let h = self.height as f64;

        for _ in 0..iterations {
            // Sense, turn, move, deposit for each particle
            for i in 0..self.particles.len() {
                let p = &self.particles[i];
                let x = p.x;
                let y = p.y;
                let angle = p.angle;

                // Sense forward, left, right
                let f_val = self.sense(x, y, angle);
                let l_val = self.sense(x, y, angle + self.sensor_angle);
                let r_val = self.sense(x, y, angle - self.sensor_angle);

                // Turn based on sensed values
                let new_angle = if f_val > l_val && f_val > r_val {
                    angle // keep going
                } else if f_val < l_val && f_val < r_val {
                    // Random choice between left and right
                    if self.rng.next() % 2 == 0 {
                        angle + self.turn_speed
                    } else {
                        angle - self.turn_speed
                    }
                } else if l_val > r_val {
                    angle + self.turn_speed
                } else {
                    angle - self.turn_speed
                };

                // Move
                let nx = (x + new_angle.cos() * self.move_speed).rem_euclid(w);
                let ny = (y + new_angle.sin() * self.move_speed).rem_euclid(h);

                self.particles[i].x = nx;
                self.particles[i].y = ny;
                self.particles[i].angle = new_angle;

                // Deposit
                let ix = nx as usize;
                let iy = ny as usize;
                if ix < self.width && iy < self.height {
                    let idx = self.trail.idx(ix, iy);
                    self.trail.data[idx] += self.deposit_amount;
                }
            }

            self.diffuse_and_decay();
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
        "physarum"
    }

    fn params(&self) -> serde_json::Value {
        serde_json::json!({
            "sensor_angle": self.sensor_angle,
            "sensor_distance": self.sensor_distance,
            "turn_speed": self.turn_speed,
            "move_speed": self.move_speed,
            "deposit_amount": self.deposit_amount,
            "decay_factor": self.decay_factor,
            "diffuse_radius": self.diffuse_radius,
            "num_particles": self.num_particles,
        })
    }

    fn param_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "sensor_angle":    { "type": "number", "min": 0.0, "max": 3.14, "default": 0.6,  "description": "Angle offset for left/right sensors (radians)" },
            "sensor_distance": { "type": "number", "min": 1.0, "max": 50.0, "default": 9.0,  "description": "Distance to sensor from particle" },
            "turn_speed":      { "type": "number", "min": 0.0, "max": 3.14, "default": 0.4,  "description": "Turning rate (radians per step)" },
            "move_speed":      { "type": "number", "min": 0.1, "max": 5.0,  "default": 1.0,  "description": "Movement speed (pixels per step)" },
            "deposit_amount":  { "type": "number", "min": 0.1, "max": 20.0, "default": 5.0,  "description": "Trail deposit per step" },
            "decay_factor":    { "type": "number", "min": 0.0, "max": 1.0,  "default": 0.9,  "description": "Trail decay multiplier" },
            "diffuse_radius":  { "type": "integer","min": 0,   "max": 3,    "default": 1,    "description": "Box blur radius for trail diffusion" },
            "num_particles":   { "type": "integer","min": 100, "max": 100000, "default": "15% of pixels", "description": "Number of particles" },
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
    fn physarum_creates_trail() {
        let mut ph = Physarum::new(64, 64, &serde_json::json!({}));
        ph.step(10);
        let has_nonzero = ph.trail.data.iter().any(|&v| v > 0.0);
        assert!(has_nonzero, "Physarum should deposit trail after stepping");
    }

    #[test]
    fn physarum_engine_trait() {
        let ph = Physarum::new(32, 32, &serde_json::json!({}));
        assert_eq!(ph.name(), "physarum");
        assert_eq!(ph.width(), 32);
        assert_eq!(ph.height(), 32);
        assert_eq!(ph.step_count(), 0);
    }

    #[test]
    fn physarum_viz_normalized() {
        let mut ph = Physarum::new(64, 64, &serde_json::json!({}));
        ph.step(20);
        let f = ph.field();
        assert!(f.data.iter().all(|&v| (0.0..=1.0).contains(&v)));
    }

    #[test]
    fn physarum_deterministic() {
        let mut ph1 = Physarum::new(32, 32, &serde_json::json!({"random_seed": 123}));
        let mut ph2 = Physarum::new(32, 32, &serde_json::json!({"random_seed": 123}));
        ph1.step(10);
        ph2.step(10);
        assert_eq!(ph1.trail.data, ph2.trail.data);
    }

    #[test]
    fn physarum_step_count_tracks() {
        let mut ph = Physarum::new(32, 32, &serde_json::json!({"num_particles": 100}));
        ph.step(5);
        assert_eq!(ph.step_count(), 5);
        ph.step(3);
        assert_eq!(ph.step_count(), 8);
    }

    #[test]
    fn physarum_reset() {
        let mut ph = Physarum::new(32, 32, &serde_json::json!({}));
        ph.step(10);
        ph.reset();
        assert_eq!(ph.step_count(), 0);
    }
}
