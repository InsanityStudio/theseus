# Theseus Web (Rust + WebAssembly + WebGL2)

A 240Hz WebGL2 + Rust/WASM recreation of the [Theseus](https://github.com/MrMilenko/Theseus) Xbox Dashboard interface, using translated shaders, retail materials, skin presets, `.xm` meshes, `.xap` scene graph, and audio assets.

## Structure
- `crate/` — Rust WebGL2 + `glam` + `wasm-bindgen` engine (`theseus-web`)
- `www/` — Static web app (`index.html`, `style.css`, `app.js`, `pkg/`, `assets/`)
- `theseus_dashboard.html` — Self-contained single-file HTML bundle
- `tools/extract_assets.py` — Asset extractor/converter from `MrMilenko/Theseus`

## Run Locally
```bash
python3 -m http.server 8080 --directory www
```
Then open `http://localhost:8080` in a WebGL2-capable browser, or open `theseus_dashboard.html` directly.

## Build WASM
```bash
cd crate
cargo build --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir ../www/pkg target/wasm32-unknown-unknown/release/theseus_web.wasm
```
