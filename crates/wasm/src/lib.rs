use wasm_bindgen::prelude::*;
use wasm_art_core::{builtin_palettes, Engine, Palette};
use wasm_art_gray_scott::GrayScott;
use wasm_art_physarum::Physarum;
use wasm_art_rose::Rose;
use wasm_art_microbe::Microbe;

enum EngineKind {
    GrayScott(GrayScott),
    Physarum(Physarum),
    Rose(Rose),
    Microbe(Microbe),
}

impl EngineKind {
    fn as_engine(&self) -> &dyn Engine {
        match self {
            EngineKind::GrayScott(e) => e,
            EngineKind::Physarum(e) => e,
            EngineKind::Rose(e) => e,
            EngineKind::Microbe(e) => e,
        }
    }

    fn as_engine_mut(&mut self) -> &mut dyn Engine {
        match self {
            EngineKind::GrayScott(e) => e,
            EngineKind::Physarum(e) => e,
            EngineKind::Rose(e) => e,
            EngineKind::Microbe(e) => e,
        }
    }
}

#[wasm_bindgen]
pub struct Lab {
    engine: EngineKind,
    palettes: Vec<Palette>,
    palette_idx: usize,
    pixels: Vec<u8>,
    width: usize,
    height: usize,
}

#[wasm_bindgen]
impl Lab {
    #[wasm_bindgen(constructor)]
    pub fn new(width: usize, height: usize) -> Lab {
        let engine = EngineKind::GrayScott(GrayScott::new(width, height, &serde_json::json!({})));
        let palettes = builtin_palettes();
        let n = width * height;
        let mut lab = Lab {
            engine,
            palettes,
            palette_idx: 0,
            pixels: vec![255; n * 4],
            width,
            height,
        };
        lab.render();
        lab
    }

    pub fn step(&mut self, iterations: usize) {
        self.engine.as_engine_mut().step(iterations);
        self.render();
    }

    pub fn pixels_ptr(&self) -> *const u8 {
        self.pixels.as_ptr()
    }

    pub fn set_engine(&mut self, name: &str) {
        let params = serde_json::json!({});
        match name {
            "gray-scott" => {
                self.engine = EngineKind::GrayScott(GrayScott::new(self.width, self.height, &params));
            }
            "physarum" => {
                self.engine = EngineKind::Physarum(Physarum::new(self.width, self.height, &params));
            }
            "rose" => {
                self.engine = EngineKind::Rose(Rose::new(self.width, self.height, &params));
            }
            "microbe" => {
                self.engine = EngineKind::Microbe(Microbe::new(self.width, self.height, &params));
            }
            _ => return,
        }
        self.render();
    }

    pub fn set_params_fk(&mut self, f: f64, k: f64) {
        if let EngineKind::GrayScott(ref mut gs) = self.engine {
            gs.set_params(f, k);
            gs.reset();
            self.render();
        }
    }

    pub fn seed_circle(&mut self, cx: f64, cy: f64, radius: f64) {
        if let EngineKind::GrayScott(ref mut gs) = self.engine {
            gs.seed_circle(cx, cy, radius);
        }
    }

    pub fn next_palette(&mut self) {
        self.palette_idx = (self.palette_idx + 1) % self.palettes.len();
        self.render();
    }

    pub fn palette_name(&self) -> String {
        self.palettes[self.palette_idx].name.to_string()
    }

    pub fn engine_name(&self) -> String {
        self.engine.as_engine().name().to_string()
    }

    pub fn engine_info_json(&self) -> String {
        let e = self.engine.as_engine();
        serde_json::json!({
            "name": e.name(),
            "params": e.params(),
            "schema": e.param_schema(),
            "steps": e.step_count(),
            "width": self.width,
            "height": self.height,
        }).to_string()
    }

    pub fn reset(&mut self) {
        match self.engine {
            EngineKind::GrayScott(ref mut gs) => gs.reset(),
            EngineKind::Physarum(ref mut ph) => ph.reset(),
            EngineKind::Rose(ref mut r) => r.reset(),
            EngineKind::Microbe(ref mut m) => m.reset(),
        }
        self.render();
    }

    fn render(&mut self) {
        let field = self.engine.as_engine().field();
        let palette = &self.palettes[self.palette_idx];
        for i in 0..field.data.len() {
            let rgba = palette.sample(field.data[i]);
            self.pixels[i * 4] = rgba[0];
            self.pixels[i * 4 + 1] = rgba[1];
            self.pixels[i * 4 + 2] = rgba[2];
            self.pixels[i * 4 + 3] = rgba[3];
        }
    }
}
