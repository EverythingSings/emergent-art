use clap::{Parser, Subcommand};
use gif::{Encoder, Frame, Repeat};
use image::{ImageBuffer, Rgba};
use std::fs::File;
use wasm_art_core::{builtin_palettes, Engine, Seed};
use wasm_art_gray_scott::GrayScott;
use wasm_art_physarum::Physarum;
use wasm_art_rose::Rose;
use wasm_art_microbe::Microbe;

#[derive(Parser)]
#[command(name = "wasm-art", about = "Emergent systems art generator")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Render an engine to a PNG image
    Render {
        #[arg(long, default_value = "gray-scott")]
        engine: String,
        #[arg(long, default_value = "{}")]
        params: String,
        #[arg(long, default_value_t = 1000)]
        steps: u64,
        #[arg(long, default_value_t = 256)]
        width: usize,
        #[arg(long, default_value_t = 256)]
        height: usize,
        #[arg(long, default_value = "ocean")]
        palette: String,
        #[arg(long, short)]
        output: String,
    },
    /// Render an animated GIF
    Gif {
        #[arg(long, default_value = "rose")]
        engine: String,
        #[arg(long, default_value = "{}")]
        params: String,
        /// Total simulation steps
        #[arg(long, default_value_t = 500)]
        steps: u64,
        /// Number of frames to capture
        #[arg(long, default_value_t = 60)]
        frames: u64,
        #[arg(long, default_value_t = 256)]
        width: usize,
        #[arg(long, default_value_t = 256)]
        height: usize,
        #[arg(long, default_value = "ocean")]
        palette: String,
        /// Frame delay in centiseconds (default 4 = 25fps)
        #[arg(long, default_value_t = 4)]
        delay: u16,
        #[arg(long, short)]
        output: String,
    },
    /// Print engine info as JSON
    Info {
        #[arg(long, default_value = "gray-scott")]
        engine: String,
        #[arg(long)]
        json: bool,
    },
}

fn create_engine(name: &str, width: usize, height: usize, params: &serde_json::Value) -> Result<Box<dyn Engine>, i32> {
    match name {
        "gray-scott" => Ok(Box::new(GrayScott::new(width, height, params))),
        "physarum" => Ok(Box::new(Physarum::new(width, height, params))),
        "rose" => Ok(Box::new(Rose::new(width, height, params))),
        "microbe" => Ok(Box::new(Microbe::new(width, height, params))),
        _ => {
            eprintln!("error: unknown engine '{name}'");
            eprintln!("available: gray-scott, physarum, rose, microbe");
            Err(2)
        }
    }
}

fn main() {
    let cli = Cli::parse();

    let exit_code = match cli.command {
        Command::Render { engine, params, steps, width, height, palette, output } => {
            run_render(&engine, &params, steps, width, height, &palette, &output)
        }
        Command::Gif { engine, params, steps, frames, width, height, palette, delay, output } => {
            run_gif(&engine, &params, steps, frames, width, height, &palette, delay, &output)
        }
        Command::Info { engine, json } => {
            run_info(&engine, json)
        }
    };

    if exit_code != 0 {
        std::process::exit(exit_code);
    }
}

fn run_render(engine_name: &str, params_str: &str, steps: u64, width: usize, height: usize, palette_name: &str, output: &str) -> i32 {
    let params: serde_json::Value = match serde_json::from_str(params_str) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: invalid params JSON: {e}");
            return 3;
        }
    };

    let mut engine = match create_engine(engine_name, width, height, &params) {
        Ok(e) => e,
        Err(code) => return code,
    };

    let palettes = builtin_palettes();
    let palette = match palettes.iter().find(|p| p.name == palette_name) {
        Some(p) => p,
        None => {
            eprintln!("error: unknown palette '{palette_name}'");
            eprintln!("available: {}", palettes.iter().map(|p| p.name).collect::<Vec<_>>().join(", "));
            return 3;
        }
    };

    // Run simulation
    engine.step(steps as usize);

    // Render to image
    let field = engine.field();
    let img = ImageBuffer::from_fn(width as u32, height as u32, |x, y| {
        let val = field.get(x as usize, y as usize);
        let rgba = palette.sample(val);
        Rgba(rgba)
    });

    match img.save(output) {
        Ok(_) => {
            let seed = Seed {
                engine: engine_name.to_string(),
                width,
                height,
                params: engine.params(),
                steps,
                random_seed: params.get("random_seed").and_then(|v| v.as_u64()).unwrap_or(42),
            };
            eprintln!("seed: {seed}");
            0
        }
        Err(e) => {
            eprintln!("error: failed to write {output}: {e}");
            4
        }
    }
}

fn run_gif(engine_name: &str, params_str: &str, steps: u64, frames: u64, width: usize, height: usize, palette_name: &str, delay: u16, output: &str) -> i32 {
    let params: serde_json::Value = match serde_json::from_str(params_str) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: invalid params JSON: {e}");
            return 3;
        }
    };

    let mut engine = match create_engine(engine_name, width, height, &params) {
        Ok(e) => e,
        Err(code) => return code,
    };

    let palettes = builtin_palettes();
    let palette = match palettes.iter().find(|p| p.name == palette_name) {
        Some(p) => p,
        None => {
            eprintln!("error: unknown palette '{palette_name}'");
            eprintln!("available: {}", palettes.iter().map(|p| p.name).collect::<Vec<_>>().join(", "));
            return 3;
        }
    };

    let file = match File::create(output) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: failed to create {output}: {e}");
            return 4;
        }
    };

    let mut encoder = match Encoder::new(file, width as u16, height as u16, &[]) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("error: failed to init gif encoder: {e}");
            return 4;
        }
    };
    if let Err(e) = encoder.set_repeat(Repeat::Infinite) {
        eprintln!("error: failed to set gif repeat: {e}");
        return 4;
    }

    let steps_per_frame = (steps / frames).max(1) as usize;

    for i in 0..frames {
        engine.step(steps_per_frame);

        // Render frame as RGBA pixels
        let field = engine.field();
        let mut rgba = vec![0u8; width * height * 4];
        for j in 0..field.data.len() {
            let c = palette.sample(field.data[j]);
            rgba[j * 4] = c[0];
            rgba[j * 4 + 1] = c[1];
            rgba[j * 4 + 2] = c[2];
            rgba[j * 4 + 3] = c[3];
        }

        let mut frame = Frame::from_rgba_speed(width as u16, height as u16, &mut rgba, 10);
        frame.delay = delay;

        if let Err(e) = encoder.write_frame(&frame) {
            eprintln!("error: failed to write gif frame: {e}");
            return 4;
        }

        eprint!("\rframe {}/{frames}", i + 1);
    }
    eprintln!();

    eprintln!("wrote {frames} frames to {output} ({steps_per_frame} steps/frame, {delay}cs delay)");
    0
}

fn run_info(engine_name: &str, json: bool) -> i32 {
    let engine = match create_engine(engine_name, 1, 1, &serde_json::json!({})) {
        Ok(e) => e,
        Err(code) => return code,
    };

    let info = serde_json::json!({
        "name": engine.name(),
        "params": engine.params(),
        "schema": engine.param_schema(),
    });

    if json {
        println!("{}", serde_json::to_string_pretty(&info).unwrap());
    } else {
        println!("Engine: {}", engine.name());
        println!("Parameters: {}", serde_json::to_string_pretty(&engine.params()).unwrap());
    }

    0
}
