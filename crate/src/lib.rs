mod materials;
mod mesh;
mod renderer;
mod scene;

use materials::MaterialBank;
use mesh::{create_fullscreen_quad, create_sphere, unpack_meshes, GpuMesh};
use renderer::{CrtSettings, Renderer};
use scene::{Scene, ScreenMode};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, HtmlImageElement, WebGl2RenderingContext as GL, WebGlTexture};

#[wasm_bindgen]
pub struct TheseusEngine {
    gl: GL,
    renderer: Renderer,
    meshes: HashMap<String, GpuMesh>,
    quad: GpuMesh,
    textures: HashMap<String, WebGlTexture>,
    materials: MaterialBank,
    scene: Scene,
    crt: CrtSettings,
}

#[wasm_bindgen]
impl TheseusEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(
        canvas: HtmlCanvasElement,
        meshes_pack: &[u8],
        scene_json: &str,
        materials_json: &str,
    ) -> Result<TheseusEngine, JsValue> {
        let context_opts = js_sys::Object::new();
        js_sys::Reflect::set(&context_opts, &"antialias".into(), &true.into())?;
        js_sys::Reflect::set(&context_opts, &"powerPreference".into(), &"high-performance".into())?;

        let gl = canvas
            .get_context_with_context_options("webgl2", &context_opts)?
            .ok_or_else(|| JsValue::from_str("WebGL2 not supported"))?
            .dyn_into::<GL>()?;

        let w = canvas.width().max(1) as i32;
        let h = canvas.height().max(1) as i32;

        let renderer = Renderer::new(&gl, w, h).map_err(|e| JsValue::from_str(&e))?;
        let mut meshes = unpack_meshes(&gl, meshes_pack).map_err(|e| JsValue::from_str(&e))?;
        let sphere = create_sphere(&gl, 1.0, 28, 20).map_err(|e| JsValue::from_str(&e))?;
        meshes.insert("__sphere__".to_string(), sphere);
        let quad = create_fullscreen_quad(&gl).map_err(|e| JsValue::from_str(&e))?;

        let materials =
            MaterialBank::from_json(materials_json).map_err(|e| JsValue::from_str(&e))?;
        let scene = Scene::from_json(scene_json).map_err(|e| JsValue::from_str(&e))?;

        Ok(TheseusEngine {
            gl,
            renderer,
            meshes,
            quad,
            textures: HashMap::new(),
            materials,
            scene,
            crt: CrtSettings::default(),
        })
    }

    pub fn upload_texture(&mut self, name: &str, img: &HtmlImageElement) -> Result<(), JsValue> {
        let tex = self
            .gl
            .create_texture()
            .ok_or_else(|| JsValue::from_str("create_texture failed"))?;
        self.gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        self.gl
            .tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::LINEAR_MIPMAP_LINEAR as i32);
        self.gl
            .tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        self.gl
            .tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::REPEAT as i32);
        self.gl
            .tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::REPEAT as i32);
        self.gl
            .tex_image_2d_with_u32_and_u32_and_html_image_element(
                GL::TEXTURE_2D,
                0,
                GL::RGBA as i32,
                GL::RGBA,
                GL::UNSIGNED_BYTE,
                img,
            )?;
        self.gl.generate_mipmap(GL::TEXTURE_2D);
        self.textures.insert(name.to_string(), tex);
        Ok(())
    }

    pub fn resize(&mut self, width: i32, height: i32) -> Result<(), JsValue> {
        self.renderer
            .resize(&self.gl, width, height)
            .map_err(|e| JsValue::from_str(&e))
    }

    pub fn set_skin(&mut self, name: &str) {
        self.materials.apply_skin(name);
    }

    pub fn set_screen(&mut self, mode: usize) {
        self.scene.set_screen(ScreenMode::from_index(mode));
    }

    pub fn set_selected_pod(&mut self, idx: usize) {
        self.scene.selected_pod = idx;
    }

    pub fn set_mouse_parallax(&mut self, nx: f32, ny: f32) {
        self.scene.mouse_parallax = [nx, ny];
    }

    pub fn set_audio_energy(&mut self, energy: f32) {
        self.scene.audio_energy = energy;
    }

    pub fn set_crt(
        &mut self,
        enabled: bool,
        scanline: f32,
        curvature: f32,
        phosphor: f32,
        vignette: f32,
        bloom: f32,
    ) {
        self.crt.enabled = enabled;
        self.crt.scanline = scanline;
        self.crt.curvature = curvature;
        self.crt.phosphor = phosphor;
        self.crt.vignette = vignette;
        self.crt.bloom = bloom;
    }

    pub fn render_frame(&mut self, dt_sec: f32) {
        let dt = dt_sec.clamp(0.0001, 0.05);
        self.scene.update(dt);

        // Background color tinted subtly by current skin's XBOXgreendark
        let bg_mat = self.materials.get("XBOXgreendark");
        let bg = [
            bg_mat.color_a[0] * 0.28,
            bg_mat.color_a[1] * 0.28,
            bg_mat.color_a[2] * 0.28,
            1.0,
        ];

        self.renderer.begin_scene(&self.gl, self.crt.enabled, bg);
        let aspect = self.renderer.width as f32 / (self.renderer.height.max(1) as f32);
        self.scene.render(
            &self.gl,
            &self.renderer,
            &self.meshes,
            &self.textures,
            &self.materials,
            aspect,
        );
        self.renderer
            .end_scene(&self.gl, &self.quad, &self.crt, self.scene.time_sec);
    }

    pub fn get_pod_anchors(&self) -> Vec<f32> {
        self.scene
            .project_pod_anchors()
            .into_iter()
            .flat_map(|p| [p[0], p[1]])
            .collect()
    }

    pub fn get_skin_accent_css(&self) -> String {
        let m = self.materials.get("XBOXgreen");
        let r = (m.color_a[0] * 255.0) as u8;
        let g = (m.color_a[1] * 255.0) as u8;
        let b = (m.color_a[2] * 255.0) as u8;
        format!("rgb({r}, {g}, {b})")
    }
}
