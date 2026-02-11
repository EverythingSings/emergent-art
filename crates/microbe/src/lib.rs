use wasm_art_core::{Engine, Field};

const TAU: f64 = std::f64::consts::TAU;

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

    /// Random f64 in [-1, 1).
    fn next_signed(&mut self) -> f64 {
        self.next_f64() * 2.0 - 1.0
    }
}

#[derive(Clone, Copy)]
enum OrganelleKind {
    Nucleus,
    Mitochondrion,
    Vacuole,
    Granule,
}

#[derive(Clone)]
struct Organelle {
    offset_x: f64,
    offset_y: f64,
    radius: f64,
    kind: OrganelleKind,
    drift_angle: f64,
    drift_speed: f64,
}

#[derive(Clone)]
#[allow(dead_code)]
struct Organism {
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    angle: f64,
    base_radius: f64,
    membrane_modes: [(f64, f64); 6], // (amplitude, phase) for k=2..7
    organelles: Vec<Organelle>,
    energy: f64,
    age: u64,
    species: u8,
}

impl Organism {
    /// Evaluate the membrane radius at a given angle.
    fn membrane_radius_at(&self, theta: f64) -> f64 {
        let mut r = self.base_radius;
        for (i, &(amp, phase)) in self.membrane_modes.iter().enumerate() {
            let k = (i + 2) as f64; // modes k=2..7
            r += amp * (k * theta + phase).cos();
        }
        r.max(2.0)
    }

    /// Maximum possible membrane radius (sum of base + all amplitudes).
    fn max_radius(&self) -> f64 {
        let amp_sum: f64 = self.membrane_modes.iter().map(|&(a, _)| a.abs()).sum();
        self.base_radius + amp_sum + 1.0
    }
}

pub struct Microbe {
    width: usize,
    height: usize,
    nutrient: Field,
    viz: Field,
    organisms: Vec<Organism>,
    rng: Xorshift64,
    steps: u64,
    // Parameters
    num_organisms: usize,
    max_organisms: usize,
    organism_radius: f64,
    membrane_wobble: f64,
    move_speed: f64,
    move_persistence: f64,
    jitter: f64,
    repulsion_strength: f64,
    organelle_count: usize,
    nucleus_radius: f64,
    metabolism_rate: f64,
    division_threshold: f64,
    nutrient_regen_rate: f64,
    diffuse_radius: usize,
    random_seed: u64,
}

impl Microbe {
    pub fn new(width: usize, height: usize, params: &serde_json::Value) -> Self {
        let num_organisms = params.get("num_organisms").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        let max_organisms = params.get("max_organisms").and_then(|v| v.as_u64()).unwrap_or(25) as usize;
        let organism_radius = params.get("organism_radius").and_then(|v| v.as_f64()).unwrap_or(18.0);
        let membrane_wobble = params.get("membrane_wobble").and_then(|v| v.as_f64()).unwrap_or(0.3);
        let move_speed = params.get("move_speed").and_then(|v| v.as_f64()).unwrap_or(0.3);
        let move_persistence = params.get("move_persistence").and_then(|v| v.as_f64()).unwrap_or(0.95);
        let jitter = params.get("jitter").and_then(|v| v.as_f64()).unwrap_or(0.1);
        let repulsion_strength = params.get("repulsion_strength").and_then(|v| v.as_f64()).unwrap_or(2.0);
        let organelle_count = params.get("organelle_count").and_then(|v| v.as_u64()).unwrap_or(8) as usize;
        let nucleus_radius = params.get("nucleus_radius").and_then(|v| v.as_f64()).unwrap_or(5.0);
        let metabolism_rate = params.get("metabolism_rate").and_then(|v| v.as_f64()).unwrap_or(0.001);
        let division_threshold = params.get("division_threshold").and_then(|v| v.as_f64()).unwrap_or(0.9);
        let nutrient_regen_rate = params.get("nutrient_regen_rate").and_then(|v| v.as_f64()).unwrap_or(0.001);
        let diffuse_radius = params.get("diffuse_radius").and_then(|v| v.as_u64()).unwrap_or(1) as usize;
        let random_seed = params.get("random_seed").and_then(|v| v.as_u64()).unwrap_or(42);

        let mut rng = Xorshift64::new(random_seed);

        // Initialize nutrient field with uniform nutrients
        let mut nutrient = Field::new(width, height, 0.5);
        // Add some spatial variation
        for y in 0..height {
            for x in 0..width {
                let nx = x as f64 / width as f64;
                let ny = y as f64 / height as f64;
                let variation = 0.1 * (TAU * nx * 3.0).sin() * (TAU * ny * 2.0).cos();
                let idx = nutrient.idx(x, y);
                nutrient.data[idx] = (0.5 + variation).clamp(0.0, 1.0);
            }
        }

        let viz = Field::new(width, height, 0.0);

        // Spawn initial organisms
        let w = width as f64;
        let h = height as f64;
        let mut organisms = Vec::with_capacity(num_organisms);
        for _ in 0..num_organisms {
            let ox = rng.next_f64() * w;
            let oy = rng.next_f64() * h;
            let org = spawn_organism(
                &mut rng,
                ox, oy,
                organism_radius,
                membrane_wobble,
                organelle_count,
                nucleus_radius,
            );
            organisms.push(org);
        }

        Self {
            width,
            height,
            nutrient,
            viz,
            organisms,
            rng,
            steps: 0,
            num_organisms,
            max_organisms,
            organism_radius,
            membrane_wobble,
            move_speed,
            move_persistence,
            jitter,
            repulsion_strength,
            organelle_count,
            nucleus_radius,
            metabolism_rate,
            division_threshold,
            nutrient_regen_rate,
            diffuse_radius,
            random_seed,
        }
    }

    pub fn reset(&mut self) {
        let params = serde_json::json!({
            "num_organisms": self.num_organisms,
            "max_organisms": self.max_organisms,
            "organism_radius": self.organism_radius,
            "membrane_wobble": self.membrane_wobble,
            "move_speed": self.move_speed,
            "move_persistence": self.move_persistence,
            "jitter": self.jitter,
            "repulsion_strength": self.repulsion_strength,
            "organelle_count": self.organelle_count,
            "nucleus_radius": self.nucleus_radius,
            "metabolism_rate": self.metabolism_rate,
            "division_threshold": self.division_threshold,
            "nutrient_regen_rate": self.nutrient_regen_rate,
            "diffuse_radius": self.diffuse_radius,
            "random_seed": self.random_seed,
        });
        *self = Microbe::new(self.width, self.height, &params);
    }

    fn step_once(&mut self) {
        let w = self.width as f64;
        let h = self.height as f64;

        // 1. Update membrane — evolve Fourier phases for wobble/breathing
        for org in &mut self.organisms {
            for (i, mode) in org.membrane_modes.iter_mut().enumerate() {
                let k = (i + 2) as f64;
                // Phase drift — higher modes oscillate faster
                mode.1 += 0.02 * k;
                // Breathing — modulate amplitude gently
                let breath = (org.age as f64 * 0.01 + k).sin() * 0.002;
                mode.0 = (mode.0 + breath).clamp(-org.base_radius * 0.4, org.base_radius * 0.4);
            }

            // Pseudopod bias: when moving, bias mode-2 toward movement direction
            let speed_sq = org.vx * org.vx + org.vy * org.vy;
            if speed_sq > 0.001 {
                let move_angle = org.vy.atan2(org.vx);
                let target_phase = -2.0 * (move_angle - org.angle);
                // Blend phase toward target
                let diff = (target_phase - org.membrane_modes[0].1).rem_euclid(TAU) - std::f64::consts::PI;
                org.membrane_modes[0].1 += diff * 0.05;
                // Increase mode-2 amplitude when moving
                let speed = speed_sq.sqrt();
                let target_amp = org.base_radius * 0.15 * (speed / self.move_speed).min(1.0);
                org.membrane_modes[0].0 += (target_amp - org.membrane_modes[0].0) * 0.1;
            }
        }

        // 2. Move organisms
        let n = self.organisms.len();
        // Compute repulsion forces between organisms
        let mut forces = vec![(0.0f64, 0.0f64); n];
        for i in 0..n {
            for j in (i + 1)..n {
                let a = &self.organisms[i];
                let b = &self.organisms[j];
                // Toroidal distance
                let mut dx = b.x - a.x;
                let mut dy = b.y - a.y;
                if dx > w * 0.5 { dx -= w; } else if dx < -w * 0.5 { dx += w; }
                if dy > h * 0.5 { dy -= h; } else if dy < -h * 0.5 { dy += h; }
                let dist = (dx * dx + dy * dy).sqrt().max(1.0);
                let overlap = (a.max_radius() + b.max_radius()) - dist;
                if overlap > 0.0 {
                    let force = self.repulsion_strength * overlap / dist;
                    let fx = -force * dx / dist;
                    let fy = -force * dy / dist;
                    forces[i].0 += fx;
                    forces[i].1 += fy;
                    forces[j].0 -= fx;
                    forces[j].1 -= fy;
                }
            }
        }

        for (i, org) in self.organisms.iter_mut().enumerate() {
            // Apply repulsion
            org.vx += forces[i].0 * 0.1;
            org.vy += forces[i].1 * 0.1;

            // Brownian jitter
            let jx = self.rng.next_signed() * self.jitter;
            let jy = self.rng.next_signed() * self.jitter;
            org.vx += jx;
            org.vy += jy;

            // Damping
            org.vx *= self.move_persistence;
            org.vy *= self.move_persistence;

            // Clamp speed
            let speed = (org.vx * org.vx + org.vy * org.vy).sqrt();
            let max_speed = self.move_speed * 2.0;
            if speed > max_speed {
                org.vx *= max_speed / speed;
                org.vy *= max_speed / speed;
            }

            // Move (toroidal)
            org.x = (org.x + org.vx).rem_euclid(w);
            org.y = (org.y + org.vy).rem_euclid(h);

            // Update orientation toward velocity
            if speed > 0.01 {
                let target = org.vy.atan2(org.vx);
                let diff = (target - org.angle).rem_euclid(TAU) - std::f64::consts::PI;
                org.angle += diff * 0.05;
            }

            org.age += 1;
        }

        // 3. Drift organelles inside their cells
        for org in &mut self.organisms {
            for organelle in &mut org.organelles {
                // Drift
                organelle.offset_x += organelle.drift_angle.cos() * organelle.drift_speed;
                organelle.offset_y += organelle.drift_angle.sin() * organelle.drift_speed;

                // Slowly change drift direction
                organelle.drift_angle += self.rng.next_signed() * 0.2;

                // Spring force toward center for nucleus
                if let OrganelleKind::Nucleus = organelle.kind {
                    organelle.offset_x *= 0.95;
                    organelle.offset_y *= 0.95;
                }

                // Contain within membrane: check against average radius with margin
                let dist = (organelle.offset_x * organelle.offset_x
                    + organelle.offset_y * organelle.offset_y)
                    .sqrt();
                let max_dist = org.base_radius - organelle.radius - 1.5;
                if max_dist > 0.0 && dist > max_dist {
                    let scale = max_dist / dist;
                    organelle.offset_x *= scale;
                    organelle.offset_y *= scale;
                    // Reflect drift direction
                    organelle.drift_angle += std::f64::consts::PI;
                }
            }
        }

        // 4. Feed & metabolize
        for org in &mut self.organisms {
            let ix = (org.x as usize).min(self.width - 1);
            let iy = (org.y as usize).min(self.height - 1);
            let idx = self.nutrient.idx(ix, iy);
            let available = self.nutrient.data[idx];
            let consumed = available.min(0.01);
            self.nutrient.data[idx] -= consumed;
            org.energy = (org.energy + consumed * 0.5).min(1.0);

            // Metabolism cost
            org.energy -= self.metabolism_rate;

            // Energy drives growth
            let target_radius = self.organism_radius * (0.6 + 0.4 * org.energy);
            org.base_radius += (target_radius - org.base_radius) * 0.01;
        }

        // 5. Division
        let mut new_organisms = Vec::new();
        let current_count = self.organisms.len();
        for org in &mut self.organisms {
            if org.energy > self.division_threshold
                && org.base_radius > self.organism_radius * 0.8
                && (current_count + new_organisms.len()) < self.max_organisms
            {
                // Split
                let split_angle = self.rng.next_f64() * TAU;
                let sep = org.base_radius * 0.6;

                let mut daughter = org.clone();

                // Halve energy
                org.energy *= 0.45;
                daughter.energy *= 0.45;

                // Shrink both
                org.base_radius *= 0.7;
                daughter.base_radius *= 0.7;

                // Separate positions
                org.x = (org.x + split_angle.cos() * sep).rem_euclid(w);
                org.y = (org.y + split_angle.sin() * sep).rem_euclid(h);
                daughter.x = (daughter.x - split_angle.cos() * sep).rem_euclid(w);
                daughter.y = (daughter.y - split_angle.sin() * sep).rem_euclid(h);

                // Separation velocity
                org.vx += split_angle.cos() * 0.5;
                org.vy += split_angle.sin() * 0.5;
                daughter.vx -= split_angle.cos() * 0.5;
                daughter.vy -= split_angle.sin() * 0.5;

                // Perturb membrane modes
                for mode in &mut daughter.membrane_modes {
                    mode.1 += self.rng.next_signed() * 0.5;
                    mode.0 *= 0.7 + self.rng.next_f64() * 0.3;
                }

                // Split organelles roughly in half
                let total = daughter.organelles.len();
                if total > 2 {
                    // Keep nucleus in both, split the rest
                    let has_nucleus = daughter.organelles.iter().any(|o| matches!(o.kind, OrganelleKind::Nucleus));
                    if has_nucleus {
                        // Remove some non-nucleus organelles from daughter
                        let mut removed = 0;
                        daughter.organelles.retain(|o| {
                            if matches!(o.kind, OrganelleKind::Nucleus) {
                                return true;
                            }
                            removed += 1;
                            removed % 2 == 0
                        });
                        // Remove the complementary set from parent
                        let mut removed2 = 0;
                        org.organelles.retain(|o| {
                            if matches!(o.kind, OrganelleKind::Nucleus) {
                                return true;
                            }
                            removed2 += 1;
                            removed2 % 2 != 0
                        });
                    }
                }

                // Scale organelle offsets to new size
                for o in &mut daughter.organelles {
                    o.offset_x *= 0.7;
                    o.offset_y *= 0.7;
                }
                for o in &mut org.organelles {
                    o.offset_x *= 0.7;
                    o.offset_y *= 0.7;
                }

                daughter.age = 0;
                new_organisms.push(daughter);
            }
        }
        self.organisms.extend(new_organisms);

        // 6. Death — remove organisms with no energy
        self.organisms.retain(|org| org.energy > 0.0);

        // Respawn if population drops too low
        if self.organisms.len() < 3 {
            let ox = self.rng.next_f64() * w;
            let oy = self.rng.next_f64() * h;
            let org = spawn_organism(
                &mut self.rng,
                ox, oy,
                self.organism_radius,
                self.membrane_wobble,
                self.organelle_count,
                self.nucleus_radius,
            );
            self.organisms.push(org);
        }

        // 7. Nutrient field — regenerate and diffuse
        // Regenerate
        for v in &mut self.nutrient.data {
            *v = (*v + self.nutrient_regen_rate).min(1.0);
        }

        // Diffuse (box blur)
        if self.diffuse_radius > 0 {
            let nw = self.width;
            let nh = self.height;
            let r = self.diffuse_radius as isize;
            let kernel_size = ((2 * r + 1) * (2 * r + 1)) as f64;
            let old = self.nutrient.data.clone();

            for y in 0..nh {
                for x in 0..nw {
                    let mut sum = 0.0;
                    for dy in -r..=r {
                        for dx in -r..=r {
                            let nx = ((x as isize + dx).rem_euclid(nw as isize)) as usize;
                            let ny = ((y as isize + dy).rem_euclid(nh as isize)) as usize;
                            sum += old[ny * nw + nx];
                        }
                    }
                    self.nutrient.data[y * nw + x] = sum / kernel_size;
                }
            }
        }

        self.steps += 1;
    }

    fn update_viz(&mut self) {
        let w = self.width;
        let h = self.height;
        let wf = w as f64;
        let hf = h as f64;

        // Clear viz
        self.viz.fill(0.0);

        // Background: subtle nutrient gradient
        for i in 0..self.nutrient.data.len() {
            self.viz.data[i] = self.nutrient.data[i] * 0.08;
        }

        // Stamp each organism
        for org in &self.organisms {
            let max_r = org.max_radius();
            let max_r_ceil = max_r.ceil() as isize + 1;

            let cx = org.x;
            let cy = org.y;

            for dy in -max_r_ceil..=max_r_ceil {
                for dx in -max_r_ceil..=max_r_ceil {
                    let px_f = cx + dx as f64;
                    let py_f = cy + dy as f64;

                    let px = (px_f.rem_euclid(wf)) as usize;
                    let py = (py_f.rem_euclid(hf)) as usize;
                    if px >= w || py >= h {
                        continue;
                    }

                    let fdx = dx as f64;
                    let fdy = dy as f64;
                    let dist = (fdx * fdx + fdy * fdy).sqrt();

                    let theta = fdy.atan2(fdx) - org.angle;
                    let membrane_r = org.membrane_radius_at(theta);

                    if dist > membrane_r {
                        continue; // outside cell
                    }

                    let edge_dist = membrane_r - dist;
                    let val;

                    if edge_dist < 1.5 {
                        // Membrane edge — bright
                        val = 0.55 + 0.15 * (1.0 - edge_dist / 1.5);
                    } else {
                        // Cytoplasm base with slight radial gradient
                        let mut cval = 0.15 + 0.05 * (dist / membrane_r);

                        // Check organelles
                        for organelle in &org.organelles {
                            let org_dx = fdx - organelle.offset_x;
                            let org_dy = fdy - organelle.offset_y;
                            let org_dist = (org_dx * org_dx + org_dy * org_dy).sqrt();
                            if org_dist < organelle.radius {
                                let t = 1.0 - org_dist / organelle.radius;
                                let ov = match organelle.kind {
                                    OrganelleKind::Nucleus => 0.75 + 0.25 * t * t,
                                    OrganelleKind::Mitochondrion => 0.45 + 0.15 * t,
                                    OrganelleKind::Vacuole => 0.30 + 0.10 * t,
                                    OrganelleKind::Granule => 0.50 + 0.10 * t * t,
                                };
                                if ov > cval {
                                    cval = ov;
                                }
                            }
                        }

                        val = cval;
                    }

                    let idx = self.viz.idx(px, py);
                    if val > self.viz.data[idx] {
                        self.viz.data[idx] = val;
                    }
                }
            }
        }
    }
}

/// Spawn a new organism with procedural internal structure.
fn spawn_organism(
    rng: &mut Xorshift64,
    x: f64,
    y: f64,
    base_radius: f64,
    membrane_wobble: f64,
    organelle_count: usize,
    nucleus_radius: f64,
) -> Organism {
    let species = (rng.next() % 2) as u8;

    // Species-specific traits
    let (radius_mult, wobble_mult, speed_mult, org_count_mult) = match species {
        0 => (1.2, 1.3, 0.7, 1.2),  // amoeba: larger, more deformation, slower
        _ => (0.85, 0.6, 1.4, 0.8),  // flagellate: smaller, rounder, faster
    };

    let actual_radius = base_radius * radius_mult;
    let actual_wobble = membrane_wobble * wobble_mult;
    let actual_org_count = ((organelle_count as f64 * org_count_mult) as usize).max(3);

    // Membrane modes
    let mut membrane_modes = [(0.0f64, 0.0f64); 6];
    for (i, mode) in membrane_modes.iter_mut().enumerate() {
        let k = (i + 2) as f64;
        // Higher modes get smaller amplitudes
        let amp = actual_wobble * actual_radius * (0.15 / k) * (0.5 + rng.next_f64());
        let phase = rng.next_f64() * TAU;
        *mode = (amp, phase);
    }

    // Build organelles
    let mut organelles = Vec::with_capacity(actual_org_count);

    // Always one nucleus near center
    organelles.push(Organelle {
        offset_x: rng.next_signed() * actual_radius * 0.1,
        offset_y: rng.next_signed() * actual_radius * 0.1,
        radius: nucleus_radius * radius_mult,
        kind: OrganelleKind::Nucleus,
        drift_angle: rng.next_f64() * TAU,
        drift_speed: 0.01,
    });

    // 1–3 mitochondria
    let mito_count = 1 + (rng.next() % 3) as usize;
    for _ in 0..mito_count.min(actual_org_count - 1) {
        let angle = rng.next_f64() * TAU;
        let dist = rng.next_f64() * (actual_radius * 0.6);
        organelles.push(Organelle {
            offset_x: angle.cos() * dist,
            offset_y: angle.sin() * dist,
            radius: 2.0 + rng.next_f64() * 1.5,
            kind: OrganelleKind::Mitochondrion,
            drift_angle: rng.next_f64() * TAU,
            drift_speed: 0.03 + rng.next_f64() * 0.02,
        });
    }

    // 0–2 vacuoles
    let vacuole_count = (rng.next() % 3) as usize;
    for _ in 0..vacuole_count {
        if organelles.len() >= actual_org_count {
            break;
        }
        let angle = rng.next_f64() * TAU;
        let dist = rng.next_f64() * (actual_radius * 0.5);
        organelles.push(Organelle {
            offset_x: angle.cos() * dist,
            offset_y: angle.sin() * dist,
            radius: 3.0 + rng.next_f64() * 2.0,
            kind: OrganelleKind::Vacuole,
            drift_angle: rng.next_f64() * TAU,
            drift_speed: 0.01 + rng.next_f64() * 0.01,
        });
    }

    // Fill remaining with granules
    while organelles.len() < actual_org_count {
        let angle = rng.next_f64() * TAU;
        let dist = rng.next_f64() * (actual_radius * 0.65);
        organelles.push(Organelle {
            offset_x: angle.cos() * dist,
            offset_y: angle.sin() * dist,
            radius: 1.0 + rng.next_f64() * 1.5,
            kind: OrganelleKind::Granule,
            drift_angle: rng.next_f64() * TAU,
            drift_speed: 0.02 + rng.next_f64() * 0.03,
        });
    }

    // Initial velocity — species-dependent
    let move_angle = rng.next_f64() * TAU;
    let base_speed = 0.3 * speed_mult;

    Organism {
        x,
        y,
        vx: move_angle.cos() * base_speed * 0.5,
        vy: move_angle.sin() * base_speed * 0.5,
        angle: move_angle,
        base_radius: actual_radius,
        membrane_modes,
        organelles,
        energy: 0.5 + rng.next_f64() * 0.3,
        age: 0,
        species,
    }
}

impl Engine for Microbe {
    fn step(&mut self, iterations: usize) {
        for _ in 0..iterations {
            self.step_once();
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
        "microbe"
    }

    fn params(&self) -> serde_json::Value {
        serde_json::json!({
            "num_organisms": self.num_organisms,
            "max_organisms": self.max_organisms,
            "organism_radius": self.organism_radius,
            "membrane_wobble": self.membrane_wobble,
            "move_speed": self.move_speed,
            "move_persistence": self.move_persistence,
            "jitter": self.jitter,
            "repulsion_strength": self.repulsion_strength,
            "organelle_count": self.organelle_count,
            "nucleus_radius": self.nucleus_radius,
            "metabolism_rate": self.metabolism_rate,
            "division_threshold": self.division_threshold,
            "nutrient_regen_rate": self.nutrient_regen_rate,
            "diffuse_radius": self.diffuse_radius,
            "random_seed": self.random_seed,
        })
    }

    fn param_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "num_organisms":      { "type": "integer", "min": 2,    "max": 30,   "default": 10,    "description": "Initial organism count" },
            "max_organisms":      { "type": "integer", "min": 5,    "max": 40,   "default": 25,    "description": "Population cap" },
            "organism_radius":    { "type": "number",  "min": 8.0,  "max": 40.0, "default": 18.0,  "description": "Base membrane radius (pixels)" },
            "membrane_wobble":    { "type": "number",  "min": 0.0,  "max": 1.0,  "default": 0.3,   "description": "Amplitude of membrane deformation" },
            "move_speed":         { "type": "number",  "min": 0.05, "max": 1.0,  "default": 0.3,   "description": "Drift speed (pixels/step)" },
            "move_persistence":   { "type": "number",  "min": 0.8,  "max": 1.0,  "default": 0.95,  "description": "Velocity damping (1.0 = no damping)" },
            "jitter":             { "type": "number",  "min": 0.0,  "max": 0.5,  "default": 0.1,   "description": "Random Brownian perturbation" },
            "repulsion_strength": { "type": "number",  "min": 0.0,  "max": 5.0,  "default": 2.0,   "description": "Soft-body repulsion between cells" },
            "organelle_count":    { "type": "integer", "min": 2,    "max": 15,   "default": 8,     "description": "Organelles per organism" },
            "nucleus_radius":     { "type": "number",  "min": 2.0,  "max": 10.0, "default": 5.0,   "description": "Nucleus size" },
            "metabolism_rate":    { "type": "number",  "min": 0.0,  "max": 0.01, "default": 0.001, "description": "Energy cost per step" },
            "division_threshold": { "type": "number",  "min": 0.5,  "max": 1.0,  "default": 0.9,   "description": "Energy to trigger division" },
            "nutrient_regen_rate":{ "type": "number",  "min": 0.0,  "max": 0.01, "default": 0.001, "description": "Background nutrient regeneration" },
            "diffuse_radius":     { "type": "integer", "min": 0,    "max": 3,    "default": 1,     "description": "Box blur radius for nutrient field" },
            "random_seed":        { "type": "integer", "min": 0,    "max": 18446744073709551615u64, "default": 42, "description": "PRNG seed" },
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
    fn microbe_creates_organisms() {
        let m = Microbe::new(64, 64, &serde_json::json!({}));
        assert!(!m.organisms.is_empty(), "Should have organisms after creation");
        assert_eq!(m.organisms.len(), 10, "Default num_organisms is 10");
    }

    #[test]
    fn microbe_step_produces_viz() {
        let mut m = Microbe::new(64, 64, &serde_json::json!({}));
        m.step(10);
        let has_nonzero = m.viz.data.iter().any(|&v| v > 0.05);
        assert!(has_nonzero, "Viz should have visible organisms after stepping");
    }

    #[test]
    fn microbe_engine_trait() {
        let m = Microbe::new(32, 32, &serde_json::json!({}));
        assert_eq!(m.name(), "microbe");
        assert_eq!(m.width(), 32);
        assert_eq!(m.height(), 32);
        assert_eq!(m.step_count(), 0);
    }

    #[test]
    fn microbe_viz_bounded() {
        let mut m = Microbe::new(64, 64, &serde_json::json!({}));
        m.step(20);
        let f = m.field();
        assert!(f.data.iter().all(|&v| (0.0..=1.1).contains(&v)),
            "Viz values should be roughly in [0,1]");
    }

    #[test]
    fn microbe_deterministic() {
        let mut m1 = Microbe::new(32, 32, &serde_json::json!({"random_seed": 123}));
        let mut m2 = Microbe::new(32, 32, &serde_json::json!({"random_seed": 123}));
        m1.step(10);
        m2.step(10);
        assert_eq!(m1.viz.data, m2.viz.data);
    }

    #[test]
    fn microbe_step_count_tracks() {
        let mut m = Microbe::new(32, 32, &serde_json::json!({}));
        m.step(5);
        assert_eq!(m.step_count(), 5);
        m.step(3);
        assert_eq!(m.step_count(), 8);
    }

    #[test]
    fn microbe_reset() {
        let mut m = Microbe::new(32, 32, &serde_json::json!({}));
        m.step(10);
        m.reset();
        assert_eq!(m.step_count(), 0);
    }

    #[test]
    fn membrane_shape_varies() {
        let mut rng = Xorshift64::new(42);
        let org = spawn_organism(&mut rng, 50.0, 50.0, 18.0, 0.3, 8, 5.0);
        let r0 = org.membrane_radius_at(0.0);
        let r1 = org.membrane_radius_at(1.0);
        assert!((r0 - r1).abs() > 0.01, "Membrane should not be perfectly circular");
    }

    #[test]
    fn organisms_have_nucleus() {
        let mut rng = Xorshift64::new(42);
        let org = spawn_organism(&mut rng, 50.0, 50.0, 18.0, 0.3, 8, 5.0);
        let has_nucleus = org.organelles.iter().any(|o| matches!(o.kind, OrganelleKind::Nucleus));
        assert!(has_nucleus, "Every organism should have a nucleus");
    }
}
