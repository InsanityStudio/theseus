use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize)]
pub struct RawMat {
    pub kind: String,
    #[serde(rename = "cullNone")]
    pub cull_none: bool,
    #[serde(rename = "colorA")]
    pub color_a: [u8; 4],
    #[serde(rename = "colorB")]
    pub color_b: [u8; 4],
}

#[derive(Clone, Debug, Deserialize)]
pub struct SkinOverride {
    #[serde(rename = "colorA")]
    pub color_a: Option<[u8; 4]>,
    #[serde(rename = "colorB")]
    pub color_b: Option<[u8; 4]>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MaterialsFile {
    pub retail: HashMap<String, RawMat>,
    pub skins: HashMap<String, HashMap<String, SkinOverride>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatKind {
    Standard,
    Solid,
    Backing,
    Falloff,
    FalloffTex,
    InnerWall,
    Aniso,
    EggGlow,
    EggGlowPulse,
    Reflect,
}

#[derive(Clone, Debug)]
pub struct MatDef {
    pub kind: MatKind,
    pub cull_none: bool,
    pub color_a: [f32; 4], // side / solid
    pub color_b: [f32; 4], // front
}

fn to_f4(c: [u8; 4]) -> [f32; 4] {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        c[3] as f32 / 255.0,
    ]
}

fn parse_kind(s: &str) -> MatKind {
    match s {
        "MK_SOLID" => MatKind::Solid,
        "MK_BACKING" => MatKind::Backing,
        "MK_FALLOFF" => MatKind::Falloff,
        "MK_FALLOFFTEX" => MatKind::FalloffTex,
        "MK_INNERWALL" => MatKind::InnerWall,
        "MK_ANISO" => MatKind::Aniso,
        "MK_EGGGLOW" => MatKind::EggGlow,
        "MK_EGGGLOWPULSE" => MatKind::EggGlowPulse,
        "MK_REFLECT" => MatKind::Reflect,
        _ => MatKind::Standard,
    }
}

pub struct MaterialBank {
    pub raw: MaterialsFile,
    pub active: HashMap<String, MatDef>,
    pub current_skin: String,
}

impl MaterialBank {
    pub fn from_json(json_str: &str) -> Result<Self, String> {
        let raw: MaterialsFile =
            serde_json::from_str(json_str).map_err(|e| format!("materials json: {e}"))?;
        let mut bank = Self {
            raw,
            active: HashMap::new(),
            current_skin: "Stock".to_string(),
        };
        bank.apply_skin("Stock");
        Ok(bank)
    }

    pub fn apply_skin(&mut self, skin_name: &str) {
        self.current_skin = skin_name.to_string();
        self.active.clear();
        let overrides = self.raw.skins.get(skin_name);
        for (name, m) in &self.raw.retail {
            let mut ca = m.color_a;
            let mut cb = m.color_b;
            if let Some(ov_map) = overrides {
                if let Some(ov) = ov_map.get(name) {
                    if let Some(a) = ov.color_a {
                        ca = a;
                    }
                    if let Some(b) = ov.color_b {
                        cb = b;
                    }
                }
            }
            self.active.insert(
                name.clone(),
                MatDef {
                    kind: parse_kind(&m.kind),
                    cull_none: m.cull_none,
                    color_a: to_f4(ca),
                    color_b: to_f4(cb),
                },
            );
        }
    }

    pub fn get(&self, name: &str) -> MatDef {
        if let Some(m) = self.active.get(name) {
            return m.clone();
        }
        // Fallback for materials not in retail table (e.g. XIP custom names)
        MatDef {
            kind: MatKind::Falloff,
            cull_none: false,
            color_a: [0.95, 1.0, 0.42, 0.75],
            color_b: [0.08, 0.75, 0.0, 0.0],
        }
    }
}
