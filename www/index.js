import init, { Lab } from '../pkg/wasm_art_wasm.js';

const SIM_SIZE = 256;
const STEPS_PER_FRAME = 4;

// Interesting f/k region for Gray-Scott
const F_MIN = 0.010, F_MAX = 0.070;
const K_MIN = 0.040, K_MAX = 0.070;

const ENGINES = ['gray-scott', 'physarum', 'rose', 'microbe'];

async function main() {
    const wasm = await init();
    const lab = new Lab(SIM_SIZE, SIM_SIZE);

    const canvas = document.getElementById('canvas');
    const status = document.getElementById('status');
    canvas.width = SIM_SIZE;
    canvas.height = SIM_SIZE;

    function resize() {
        const side = Math.min(window.innerWidth, window.innerHeight) * 0.85;
        canvas.style.width = side + 'px';
        canvas.style.height = side + 'px';
    }
    resize();
    window.addEventListener('resize', resize);

    const ctx = canvas.getContext('2d');
    let paused = false;
    let engineIdx = 0;
    let mouseTracking = false;
    let currentF = 0.040, currentK = 0.060;

    function updateStatus() {
        const engine = lab.engine_name();
        const palette = lab.palette_name();
        if (engine === 'gray-scott') {
            status.textContent = `${engine} · ${palette}\nf=${currentF.toFixed(4)} k=${currentK.toFixed(4)}`;
        } else {
            status.textContent = `${engine} · ${palette}`;
        }
    }
    updateStatus();

    // Mouse move → continuous f/k parameter navigation (Gray-Scott only)
    canvas.addEventListener('mousemove', (e) => {
        if (!mouseTracking) return;
        if (lab.engine_name() !== 'gray-scott') return;
        const rect = canvas.getBoundingClientRect();
        const nx = (e.clientX - rect.left) / rect.width;
        const ny = (e.clientY - rect.top) / rect.height;
        currentF = F_MIN + nx * (F_MAX - F_MIN);
        currentK = K_MIN + ny * (K_MAX - K_MIN);
        lab.set_params_fk(currentF, currentK);
        updateStatus();
    });

    // Toggle mouse tracking with 'm' or mouse enter/leave
    canvas.addEventListener('mouseenter', () => { mouseTracking = true; });
    canvas.addEventListener('mouseleave', () => { mouseTracking = false; });

    // Click to seed
    canvas.addEventListener('click', (e) => {
        const rect = canvas.getBoundingClientRect();
        const cx = (e.clientX - rect.left) / rect.width;
        const cy = (e.clientY - rect.top) / rect.height;
        lab.seed_circle(cx, cy, 0.04);
    });

    // Keyboard controls
    document.addEventListener('keydown', (e) => {
        if (e.key === ' ') {
            e.preventDefault();
            paused = !paused;
        } else if (e.key === 'r') {
            lab.reset();
            updateStatus();
        } else if (e.key === 'p') {
            lab.next_palette();
            updateStatus();
        } else if (e.key === 'e') {
            engineIdx = (engineIdx + 1) % ENGINES.length;
            lab.set_engine(ENGINES[engineIdx]);
            updateStatus();
        }
    });

    // Render loop — zero-copy from WASM memory
    function frame() {
        if (!paused) {
            lab.step(STEPS_PER_FRAME);
            const ptr = lab.pixels_ptr();
            const data = new Uint8ClampedArray(wasm.memory.buffer, ptr, SIM_SIZE * SIM_SIZE * 4);
            const img = new ImageData(data, SIM_SIZE, SIM_SIZE);
            ctx.putImageData(img, 0, 0);
        }
        requestAnimationFrame(frame);
    }

    // Initial render
    lab.step(1);
    const ptr = lab.pixels_ptr();
    const data = new Uint8ClampedArray(wasm.memory.buffer, ptr, SIM_SIZE * SIM_SIZE * 4);
    ctx.putImageData(new ImageData(data, SIM_SIZE, SIM_SIZE), 0, 0);

    requestAnimationFrame(frame);
}

main();
