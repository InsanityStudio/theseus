use crate::materials::MaterialBank;
use crate::mesh::GpuMesh;
use crate::renderer::Renderer;
use glam::{Mat4, Quat, Vec3, Vec4};
use serde::Deserialize;
use std::collections::HashMap;
use web_sys::{WebGl2RenderingContext as GL, WebGlTexture};

#[derive(Clone, Debug, Deserialize)]
pub struct XapNode {
    #[serde(rename = "type")]
    pub node_type: String,
    pub def: Option<String>,
    pub children: Option<Vec<XapNode>>,
    pub translation: Option<[f32; 3]>,
    pub rotation: Option<[f32; 4]>,
    pub scale: Option<[f32; 3]>,
    pub center: Option<[f32; 3]>,
    pub visible: Option<bool>,
    pub fade: Option<f32>,
    pub rpm: Option<f32>,
    pub axis: Option<[f32; 3]>,
    pub radius: Option<f32>,
    pub url: Option<String>,
    pub name: Option<String>,
    pub appearance: Option<Box<XapNode>>,
    pub material: Option<Box<XapNode>>,
    pub geometry: Option<Box<XapNode>>,
    pub texture: Option<Box<XapNode>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenMode {
    MainMenu = 0,
    Memory = 1,
    Music = 2,
    Insignia = 3,
    Launcher = 4,
    Settings = 5,
}

impl ScreenMode {
    pub fn from_index(i: usize) -> Self {
        match i {
            1 => Self::Memory,
            2 => Self::Music,
            3 => Self::Insignia,
            4 => Self::Launcher,
            5 => Self::Settings,
            _ => Self::MainMenu,
        }
    }
}

pub struct Scene {
    pub root: XapNode,
    pub selected_pod: usize, // 0..5: Memory, Music, Insignia, Launcher, Settings
    pub screen: ScreenMode,
    pub time_sec: f32,
    pub cam_pos: Vec3,
    pub cam_rot: Quat,
    pub cam_fov: f32,
    pub target_pos: Vec3,
    pub target_rot: Quat,
    pub target_fov: f32,
    pub mouse_parallax: [f32; 2],
    pub audio_energy: f32,
    pub last_view_proj: Mat4,
}

fn axis_angle_quat(aa: [f32; 4]) -> Quat {
    let v = Vec3::new(aa[0], aa[1], aa[2]);
    let len = v.length();
    if len < 1e-6 || aa[3].abs() < 1e-6 {
        Quat::IDENTITY
    } else {
        Quat::from_axis_angle(v / len, aa[3])
    }
}

impl Scene {
    pub fn from_json(json_str: &str) -> Result<Self, String> {
        let root: XapNode =
            serde_json::from_str(json_str).map_err(|e| format!("scene json: {e}"))?;
        let init_pos = Vec3::new(11.18, -32.30, 174.30);
        let init_rot = axis_angle_quat([-0.1774, -0.9835, -0.03625, -0.04544]);
        Ok(Self {
            root,
            selected_pod: 3, // Default highlight: Launcher (or Music)
            screen: ScreenMode::MainMenu,
            time_sec: 0.0,
            cam_pos: init_pos,
            cam_rot: init_rot,
            cam_fov: 1.30,
            target_pos: init_pos,
            target_rot: init_rot,
            target_fov: 1.30,
            mouse_parallax: [0.0, 0.0],
            audio_energy: 0.0,
            last_view_proj: Mat4::IDENTITY,
        })
    }

    pub fn set_screen(&mut self, mode: ScreenMode) {
        self.screen = mode;
        match mode {
            ScreenMode::MainMenu => {
                self.target_pos = Vec3::new(11.18, -32.30, 174.30);
                self.target_rot = axis_angle_quat([-0.1774, -0.9835, -0.03625, -0.04544]);
                self.target_fov = 1.30;
            }
            ScreenMode::Launcher => {
                self.target_pos = Vec3::new(32.0, -18.0, 125.0);
                self.target_rot = axis_angle_quat([0.05, -0.99, 0.02, 0.14]);
                self.target_fov = 1.18;
            }
            ScreenMode::Memory => {
                self.target_pos = Vec3::new(-18.0, -16.0, 132.0);
                self.target_rot = axis_angle_quat([-0.08, 0.99, 0.02, 0.12]);
                self.target_fov = 1.20;
            }
            ScreenMode::Music => {
                self.target_pos = Vec3::new(26.0, -24.0, 130.0);
                self.target_rot = axis_angle_quat([0.02, -0.99, 0.01, 0.09]);
                self.target_fov = 1.22;
            }
            ScreenMode::Insignia => {
                self.target_pos = Vec3::new(18.0, -34.0, 136.0);
                self.target_rot = axis_angle_quat([-0.04, -0.99, 0.0, 0.06]);
                self.target_fov = 1.24;
            }
            ScreenMode::Settings => {
                self.target_pos = Vec3::new(14.0, -48.0, 132.0);
                self.target_rot = axis_angle_quat([0.10, -0.99, 0.02, 0.08]);
                self.target_fov = 1.20;
            }
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.time_sec += dt;
        // Frame-rate independent exponential smoothing (looks identical at 60Hz, 144Hz, 240Hz!)
        let k = 1.0 - (-7.5 * dt).exp();
        self.cam_pos = self.cam_pos.lerp(self.target_pos, k);
        self.cam_rot = self.cam_rot.slerp(self.target_rot, k);
        self.cam_fov += (self.target_fov - self.cam_fov) * k;
    }

    pub fn view_matrix(&self) -> Mat4 {
        // Replicates Theseus CCamera::UpdateViewMatrix() noisy wobble (1 deg each way)
        let t = self.time_sec * 0.25;
        let deg = std::f32::consts::PI / 180.0;
        let yaw = (t * std::f32::consts::FRAC_PI_2).sin() * deg + self.mouse_parallax[0] * 0.035;
        let pitch = (t * std::f32::consts::PI).sin() * deg + self.mouse_parallax[1] * 0.025;
        let wobble = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
        let facing = wobble * self.cam_rot;
        let cam_world = Mat4::from_translation(self.cam_pos) * Mat4::from_quat(facing);
        cam_world.inverse()
    }

    pub fn render(
        &mut self,
        gl: &GL,
        renderer: &Renderer,
        meshes: &HashMap<String, GpuMesh>,
        textures: &HashMap<String, WebGlTexture>,
        mats: &MaterialBank,
        aspect: f32,
    ) {
        let proj = Mat4::perspective_rh_gl(self.cam_fov, aspect.max(0.1), 1.0, 1000.0);
        let view = self.view_matrix();
        self.last_view_proj = proj * view;

        // 1. Background Cellwall (from default-desktop/default.xap)
        let waver_angle = (self.time_sec * 0.75 * std::f32::consts::TAU / 60.0).sin() * 0.12;
        let cell_world = Mat4::from_translation(Vec3::new(10.0, -28.0, 0.0))
            * Mat4::from_rotation_y(waver_angle)
            * Mat4::from_scale(Vec3::splat(260.0));
        let cell_wv = view * cell_world;

        if let Some(sphere) = meshes.get("__sphere__") {
            let mut mat = mats.get("InnerWall_02");
            mat.cull_none = true;
            renderer.draw_mesh(gl, sphere, &cell_wv, &proj, &mat, 0.55, None, self.time_sec, false);
        }
        if let Some(cellwall) = meshes.get("cellwall.xm") {
            let mut mat = mats.get("InnerWall_01");
            mat.cull_none = true;
            let tex = textures.get("cellwall");
            renderer.draw_mesh(gl, cellwall, &cell_wv, &proj, &mat, 0.65, tex, self.time_sec, true);
        }

        // 2. Central Xbox Orb (from Data/Orbs/xbox/xbox.xm)
        let orb_spin = self.time_sec * 0.35;
        let orb_pulse = 1.0 + self.audio_energy * 0.08;
        let orb_world = Mat4::from_translation(Vec3::new(-24.0, -24.0, 8.0))
            * Mat4::from_rotation_y(orb_spin)
            * Mat4::from_rotation_x((self.time_sec * 0.5).sin() * 0.08)
            * Mat4::from_scale(Vec3::splat(21.0 * orb_pulse));
        let orb_wv = view * orb_world;
        if let Some(orb_mesh) = meshes.get("xbox.xm") {
            let mat = mats.get("CellEgg/Parts");
            renderer.draw_mesh(gl, orb_mesh, &orb_wv, &proj, &mat, 0.72, None, self.time_sec, false);
        }

        // 3. Traverse mainmenu5 scene graph
        Self::render_node(
            gl,
            renderer,
            meshes,
            textures,
            mats,
            &self.root,
            &view,
            &proj,
            1.0,
            self.screen,
            self.time_sec,
        );
    }

    fn render_node(
        gl: &GL,
        renderer: &Renderer,
        meshes: &HashMap<String, GpuMesh>,
        textures: &HashMap<String, WebGlTexture>,
        mats: &MaterialBank,
        node: &XapNode,
        parent_wv: &Mat4,
        proj: &Mat4,
        parent_alpha: f32,
        screen: ScreenMode,
        time_sec: f32,
    ) {
        if node.visible == Some(false) {
            return;
        }

        let def_name = node.def.as_deref().unwrap_or("");
        // Skip hidden backing clones & sub-screen metapanels when on MainMenu
        if def_name.ends_with("a") && def_name.starts_with("podsupport_") {
            return;
        }
        if screen == ScreenMode::MainMenu
            && (def_name.contains("metapanel") || def_name.contains("backing"))
        {
            return;
        }

        let mut local = Mat4::IDENTITY;
        if node.node_type == "Transform" {
            let t = node.translation.unwrap_or([0.0, 0.0, 0.0]);
            let r = node.rotation.unwrap_or([0.0, 0.0, 1.0, 0.0]);
            let s = node.scale.unwrap_or([1.0, 1.0, 1.0]);
            local = Mat4::from_translation(Vec3::from(t))
                * Mat4::from_quat(axis_angle_quat(r))
                * Mat4::from_scale(Vec3::from(s));
        } else if node.node_type == "Spinner" {
            let mut rpm = node.rpm.unwrap_or(0.0);
            // Enable subtle authentic spin on the main orb/pod spinners
            if rpm == 0.0 {
                if def_name == "Large_X_Spinner" {
                    rpm = 1.0;
                } else if def_name.contains("Pod_") || def_name.contains("MainPod_") {
                    rpm = 1.3;
                }
            }
            let axis = Vec3::from(node.axis.unwrap_or([0.0, 1.0, 0.0]));
            if axis.length_squared() > 1e-6 && rpm.abs() > 1e-5 {
                let angle = time_sec * (rpm * std::f32::consts::TAU / 60.0);
                local = Mat4::from_axis_angle(axis.normalize(), angle);
            }
        }

        let wv = *parent_wv * local;

        if node.node_type == "Shape" {
            if let Some(geom) = &node.geometry {
                let mesh_opt = if geom.node_type == "Sphere" {
                    meshes.get("__sphere__")
                } else if let Some(url) = &geom.url {
                    meshes.get(url.as_str())
                } else {
                    None
                };

                if let Some(mesh) = mesh_opt {
                    let mat_name = node
                        .appearance
                        .as_ref()
                        .and_then(|a| a.material.as_ref())
                        .and_then(|m| m.name.as_deref())
                        .unwrap_or("FlatSurfaces");

                    let mat = mats.get(mat_name);

                    let tex = node
                        .appearance
                        .as_ref()
                        .and_then(|a| a.texture.as_ref())
                        .and_then(|t| t.url.as_deref())
                        .and_then(|u| {
                            if u.contains("orbcellwall") {
                                textures.get("orbcellwall")
                            } else if u.contains("cellwall") {
                                textures.get("cellwall")
                            } else {
                                None
                            }
                        });

                    renderer.draw_mesh(
                        gl,
                        mesh,
                        &wv,
                        proj,
                        &mat,
                        parent_alpha,
                        tex,
                        time_sec,
                        false,
                    );
                }
            }
        }

        if let Some(children) = &node.children {
            for child in children {
                Self::render_node(
                    gl,
                    renderer,
                    meshes,
                    textures,
                    mats,
                    child,
                    &wv,
                    proj,
                    parent_alpha,
                    screen,
                    time_sec,
                );
            }
        }
    }

    /// Projects the 5 main menu pod world anchors to normalized screen coordinates [0..1, 0..1]
    pub fn project_pod_anchors(&self) -> Vec<[f32; 2]> {
        // Approximate world anchors for the 5 orbital menu bars (Memory, Music, Insignia, Launcher, Settings)
        let anchors = [
            Vec3::new(36.0, 22.0, 12.0),
            Vec3::new(42.0, 3.0, 12.0),
            Vec3::new(42.0, -16.0, 12.0),
            Vec3::new(36.0, -35.0, 12.0),
            Vec3::new(26.0, -52.0, 12.0),
        ];
        anchors
            .iter()
            .map(|&p| {
                let clip = self.last_view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
                if clip.w.abs() < 1e-4 {
                    [0.5, 0.5]
                } else {
                    let ndc = clip.truncate() / clip.w;
                    [(ndc.x * 0.5 + 0.5), (1.0 - (ndc.y * 0.5 + 0.5))]
                }
            })
            .collect()
    }
}
