use crate::materials::{MatDef, MatKind};
use crate::mesh::GpuMesh;
use glam::Mat4;
use web_sys::{
    WebGl2RenderingContext as GL, WebGlFramebuffer, WebGlProgram, WebGlRenderbuffer, WebGlShader,
    WebGlTexture, WebGlUniformLocation,
};

const VS_FF: &str = r#"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color0;
layout(location = 3) in vec2 a_texcoord0;

uniform mat4 u_FfWVP;
uniform mat4 u_FfWorldView;
uniform mat4 u_FfNormalInv;
uniform vec4 u_FfFalloffFront;
uniform vec4 u_FfFalloffDelta;
uniform vec4 u_FfTFactor;
uniform vec4 u_FfFlags1; // .x=vertexMode, .y=colorSource, .z=alphaSource, .w=normalType
uniform vec4 u_FfFlags2; // .x=envMapMode, .y=vertAlphaMul, .z=alphaMul

out vec4 v_color0;
out vec2 v_texcoord0;

void main() {
    int colorSource = int(u_FfFlags1.y);
    int alphaSource = int(u_FfFlags1.z);
    int envMapMode  = int(u_FfFlags2.x);
    float alphaMul  = u_FfFlags2.z;

    gl_Position = u_FfWVP * vec4(a_position, 1.0);

    vec4 falloffColor = vec4(0.5, 0.5, 0.5, 1.0);
    if (colorSource == 0) {
        vec3 viewPos = (u_FfWorldView * vec4(a_position, 1.0)).xyz;
        vec3 viewNrm = (u_FfNormalInv * vec4(a_normal, 0.0)).xyz;
        float plen = length(viewPos);
        float nlen = length(viewNrm);
        if (plen > 1e-6) viewPos /= plen;
        if (nlen > 1e-6) viewNrm /= nlen;
        float viewDot = abs(dot(viewNrm, viewPos));
        falloffColor = clamp(u_FfFalloffFront + u_FfFalloffDelta * viewDot, 0.0, 1.0);
    }

    vec4 color;
    if      (colorSource == 0) color = falloffColor;
    else if (colorSource == 1) color = a_color0;
    else if (colorSource == 2) color = u_FfTFactor;
    else                       color = vec4(1.0);

    float alpha = color.a;
    if      (alphaSource == 1) alpha = u_FfTFactor.a;
    else if (alphaSource == 2) alpha = a_color0.a;
    else if (alphaSource == 3) alpha = 1.0;
    alpha *= alphaMul;

    v_color0 = vec4(color.rgb, alpha);
    v_texcoord0 = a_texcoord0;

    if (envMapMode == 1) {
        vec3 vn = normalize((u_FfNormalInv * vec4(a_normal, 0.0)).xyz);
        v_texcoord0 = vn.xy * 0.5 + 0.5;
    }
}
"#;

const FS_FF: &str = r#"#version 300 es
precision highp float;

in vec4 v_color0;
in vec2 v_texcoord0;

uniform sampler2D s_tex0;
uniform vec4 u_FfFragFlags1; // .x=colorOp (0=v_Color,1=tex,2=mul,3=add), .y=alphaOp (0=v_Color.a,1=tex.a,2=mul)

out vec4 fragColor;

void main() {
    int colorOp = int(u_FfFragFlags1.x);
    int alphaOp = int(u_FfFragFlags1.y);

    vec4 tex = texture(s_tex0, v_texcoord0);

    vec3 color;
    if      (colorOp == 0) color = v_color0.rgb;
    else if (colorOp == 1) color = tex.rgb;
    else if (colorOp == 2) color = v_color0.rgb * tex.rgb;
    else                   color = clamp(v_color0.rgb + tex.rgb, 0.0, 1.0);

    float alpha;
    if      (alphaOp == 0) alpha = v_color0.a;
    else if (alphaOp == 1) alpha = tex.a;
    else                   alpha = v_color0.a * tex.a;

    if (alpha < 0.004) discard;
    fragColor = vec4(color, alpha);
}
"#;

const VS_CRT: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 a_position;
layout(location = 3) in vec2 a_texcoord0;
out vec2 v_texcoord0;
void main() {
    gl_Position = vec4(a_position.xy, 0.0, 1.0);
    v_texcoord0 = a_texcoord0;
}
"#;

const FS_CRT: &str = r#"#version 300 es
precision highp float;
in vec2 v_texcoord0;
uniform sampler2D s_crtScene;
uniform vec4 u_CrtParams1; // scanline, curvature, phosphor, vignette
uniform vec4 u_CrtParams2; // bloom, flicker, bleed, brightness
uniform vec4 u_CrtParams3; // time, res.x, res.y, enabled
out vec4 fragColor;

vec2 distort(vec2 uv, float k) {
    vec2 cc = uv - 0.5;
    float r2 = dot(cc, cc);
    return uv + cc * r2 * k;
}

void main() {
    vec2 uv = v_texcoord0;
    if (u_CrtParams3.w < 0.5) {
        fragColor = texture(s_crtScene, uv);
        return;
    }

    float scanlineIntensity = u_CrtParams1.x;
    float curvature         = u_CrtParams1.y;
    float phosphorMask      = u_CrtParams1.z;
    float vignette          = u_CrtParams1.w;
    float bloom             = u_CrtParams2.x;
    float flicker           = u_CrtParams2.y;
    float colorBleed        = u_CrtParams2.z;
    float brightness        = u_CrtParams2.w;
    float time              = u_CrtParams3.x;
    vec2  resolution        = u_CrtParams3.yz;

    if (curvature > 0.0) {
        uv = distort(uv, curvature * 0.3);
        if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0) {
            fragColor = vec4(0.0, 0.0, 0.0, 1.0);
            return;
        }
    }

    vec3 color;
    if (colorBleed > 0.0) {
        float offset = colorBleed / resolution.x;
        color.r = texture(s_crtScene, vec2(uv.x + offset, uv.y)).r;
        color.g = texture(s_crtScene, uv).g;
        color.b = texture(s_crtScene, vec2(uv.x - offset, uv.y)).b;
    } else {
        color = texture(s_crtScene, uv).rgb;
    }

    if (bloom > 0.0) {
        float ps = 1.5 / resolution.x;
        float pt = 1.5 / resolution.y;
        vec3 b = (
            texture(s_crtScene, uv + vec2(-ps, -pt)).rgb +
            texture(s_crtScene, uv + vec2( ps, -pt)).rgb +
            texture(s_crtScene, uv + vec2(-ps,  pt)).rgb +
            texture(s_crtScene, uv + vec2( ps,  pt)).rgb
        ) * 0.25;
        color = mix(color, max(color, b), bloom);
    }

    if (scanlineIntensity > 0.0) {
        float scanline = sin(uv.y * resolution.y * 3.14159) * 0.5 + 0.5;
        scanline = pow(scanline, 1.5);
        color *= mix(1.0, scanline, scanlineIntensity * 0.5);
    }

    if (phosphorMask > 0.0) {
        int px = int(gl_FragCoord.x) - 3 * (int(gl_FragCoord.x) / 3);
        vec3 mask = vec3(1.0);
        if      (px == 0) mask = vec3(1.0, 1.0 - phosphorMask * 0.5, 1.0 - phosphorMask * 0.5);
        else if (px == 1) mask = vec3(1.0 - phosphorMask * 0.5, 1.0, 1.0 - phosphorMask * 0.5);
        else              mask = vec3(1.0 - phosphorMask * 0.5, 1.0 - phosphorMask * 0.5, 1.0);
        color *= mask;
    }

    if (flicker > 0.0) {
        color *= 1.0 - flicker * 0.03 * sin(time * 15.0);
    }

    if (vignette > 0.0) {
        vec2 vig = uv * (1.0 - uv);
        float v = pow(max(0.0, vig.x * vig.y * 16.0), vignette * 0.3);
        color *= v;
    }

    fragColor = vec4(color * brightness, 1.0);
}
"#;

fn compile_shader(gl: &GL, ty: u32, src: &str) -> Result<WebGlShader, String> {
    let shader = gl.create_shader(ty).ok_or("create_shader failed")?;
    gl.shader_source(&shader, src);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, GL::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        Err(gl.get_shader_info_log(&shader).unwrap_or_default())
    }
}

fn link_program(gl: &GL, vs_src: &str, fs_src: &str) -> Result<WebGlProgram, String> {
    let vs = compile_shader(gl, GL::VERTEX_SHADER, vs_src)?;
    let fs = compile_shader(gl, GL::FRAGMENT_SHADER, fs_src)?;
    let prog = gl.create_program().ok_or("create_program failed")?;
    gl.attach_shader(&prog, &vs);
    gl.attach_shader(&prog, &fs);
    gl.link_program(&prog);
    if gl
        .get_program_parameter(&prog, GL::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(prog)
    } else {
        Err(gl.get_program_info_log(&prog).unwrap_or_default())
    }
}

pub struct CrtSettings {
    pub enabled: bool,
    pub scanline: f32,
    pub curvature: f32,
    pub phosphor: f32,
    pub vignette: f32,
    pub bloom: f32,
    pub flicker: f32,
    pub bleed: f32,
    pub brightness: f32,
}

impl Default for CrtSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            scanline: 0.45,
            curvature: 0.18,
            phosphor: 0.25,
            vignette: 0.35,
            bloom: 0.35,
            flicker: 0.15,
            bleed: 0.6,
            brightness: 1.08,
        }
    }
}

pub struct Renderer {
    pub ff_prog: WebGlProgram,
    u_wvp: Option<WebGlUniformLocation>,
    u_wv: Option<WebGlUniformLocation>,
    u_nrm_inv: Option<WebGlUniformLocation>,
    u_falloff_front: Option<WebGlUniformLocation>,
    u_falloff_delta: Option<WebGlUniformLocation>,
    u_tfactor: Option<WebGlUniformLocation>,
    u_flags1: Option<WebGlUniformLocation>,
    u_flags2: Option<WebGlUniformLocation>,
    u_frag_flags1: Option<WebGlUniformLocation>,
    u_tex0: Option<WebGlUniformLocation>,

    pub crt_prog: WebGlProgram,
    u_crt_scene: Option<WebGlUniformLocation>,
    u_crt_p1: Option<WebGlUniformLocation>,
    u_crt_p2: Option<WebGlUniformLocation>,
    u_crt_p3: Option<WebGlUniformLocation>,

    pub white_tex: WebGlTexture,
    fbo: Option<WebGlFramebuffer>,
    fbo_tex: Option<WebGlTexture>,
    fbo_rbo: Option<WebGlRenderbuffer>,
    pub width: i32,
    pub height: i32,
}

impl Renderer {
    pub fn new(gl: &GL, width: i32, height: i32) -> Result<Self, String> {
        let ff_prog = link_program(gl, VS_FF, FS_FF)?;
        let crt_prog = link_program(gl, VS_CRT, FS_CRT)?;

        let white_tex = gl.create_texture().ok_or("white tex")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&white_tex));
        let white_px: [u8; 4] = [255, 255, 255, 255];
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::RGBA as i32,
            1,
            1,
            0,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            Some(&white_px),
        )
        .map_err(|e| format!("{e:?}"))?;

        let mut r = Self {
            u_wvp: gl.get_uniform_location(&ff_prog, "u_FfWVP"),
            u_wv: gl.get_uniform_location(&ff_prog, "u_FfWorldView"),
            u_nrm_inv: gl.get_uniform_location(&ff_prog, "u_FfNormalInv"),
            u_falloff_front: gl.get_uniform_location(&ff_prog, "u_FfFalloffFront"),
            u_falloff_delta: gl.get_uniform_location(&ff_prog, "u_FfFalloffDelta"),
            u_tfactor: gl.get_uniform_location(&ff_prog, "u_FfTFactor"),
            u_flags1: gl.get_uniform_location(&ff_prog, "u_FfFlags1"),
            u_flags2: gl.get_uniform_location(&ff_prog, "u_FfFlags2"),
            u_frag_flags1: gl.get_uniform_location(&ff_prog, "u_FfFragFlags1"),
            u_tex0: gl.get_uniform_location(&ff_prog, "s_tex0"),
            ff_prog,

            u_crt_scene: gl.get_uniform_location(&crt_prog, "s_crtScene"),
            u_crt_p1: gl.get_uniform_location(&crt_prog, "u_CrtParams1"),
            u_crt_p2: gl.get_uniform_location(&crt_prog, "u_CrtParams2"),
            u_crt_p3: gl.get_uniform_location(&crt_prog, "u_CrtParams3"),
            crt_prog,

            white_tex,
            fbo: None,
            fbo_tex: None,
            fbo_rbo: None,
            width,
            height,
        };
        r.resize(gl, width, height)?;
        Ok(r)
    }

    pub fn resize(&mut self, gl: &GL, width: i32, height: i32) -> Result<(), String> {
        let w = width.max(1);
        let h = height.max(1);
        self.width = w;
        self.height = h;

        if let Some(f) = self.fbo.take() {
            gl.delete_framebuffer(Some(&f));
        }
        if let Some(t) = self.fbo_tex.take() {
            gl.delete_texture(Some(&t));
        }
        if let Some(r) = self.fbo_rbo.take() {
            gl.delete_renderbuffer(Some(&r));
        }

        let fbo = gl.create_framebuffer().ok_or("fbo")?;
        gl.bind_framebuffer(GL::FRAMEBUFFER, Some(&fbo));

        let tex = gl.create_texture().ok_or("fbo_tex")?;
        gl.bind_texture(GL::TEXTURE_2D, Some(&tex));
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MIN_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_MAG_FILTER, GL::LINEAR as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_S, GL::CLAMP_TO_EDGE as i32);
        gl.tex_parameteri(GL::TEXTURE_2D, GL::TEXTURE_WRAP_T, GL::CLAMP_TO_EDGE as i32);
        gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            GL::TEXTURE_2D,
            0,
            GL::RGBA as i32,
            w,
            h,
            0,
            GL::RGBA,
            GL::UNSIGNED_BYTE,
            None,
        )
        .map_err(|e| format!("{e:?}"))?;
        gl.framebuffer_texture_2d(
            GL::FRAMEBUFFER,
            GL::COLOR_ATTACHMENT0,
            GL::TEXTURE_2D,
            Some(&tex),
            0,
        );

        let rbo = gl.create_renderbuffer().ok_or("rbo")?;
        gl.bind_renderbuffer(GL::RENDERBUFFER, Some(&rbo));
        gl.renderbuffer_storage(GL::RENDERBUFFER, GL::DEPTH_COMPONENT24, w, h);
        gl.framebuffer_renderbuffer(
            GL::FRAMEBUFFER,
            GL::DEPTH_ATTACHMENT,
            GL::RENDERBUFFER,
            Some(&rbo),
        );

        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        self.fbo = Some(fbo);
        self.fbo_tex = Some(tex);
        self.fbo_rbo = Some(rbo);
        Ok(())
    }

    pub fn begin_scene(&self, gl: &GL, crt_enabled: bool, bg: [f32; 4]) {
        if crt_enabled {
            gl.bind_framebuffer(GL::FRAMEBUFFER, self.fbo.as_ref());
        } else {
            gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        }
        gl.viewport(0, 0, self.width, self.height);
        gl.clear_color(bg[0], bg[1], bg[2], bg[3]);
        gl.clear(GL::COLOR_BUFFER_BIT | GL::DEPTH_BUFFER_BIT);
        gl.use_program(Some(&self.ff_prog));
        gl.enable(GL::DEPTH_TEST);
        gl.enable(GL::BLEND);
    }

    pub fn draw_mesh(
        &self,
        gl: &GL,
        mesh: &GpuMesh,
        world_view: &Mat4,
        proj: &Mat4,
        mat: &MatDef,
        alpha_mul: f32,
        tex: Option<&WebGlTexture>,
        time_sec: f32,
        additive_override: bool,
    ) {
        let wvp = *proj * *world_view;
        let normal_inv = world_view.inverse().transpose();

        gl.uniform_matrix4fv_with_f32_array(self.u_wvp.as_ref(), false, &wvp.to_cols_array());
        gl.uniform_matrix4fv_with_f32_array(
            self.u_wv.as_ref(),
            false,
            &world_view.to_cols_array(),
        );
        gl.uniform_matrix4fv_with_f32_array(
            self.u_nrm_inv.as_ref(),
            false,
            &normal_inv.to_cols_array(),
        );

        let (color_source, alpha_source, color_op, alpha_op, env_map) = match mat.kind {
            MatKind::Solid | MatKind::Backing => (2.0, 1.0, 0.0, 0.0, 0.0),
            MatKind::Standard => {
                if tex.is_some() {
                    (3.0, 0.0, 1.0, 1.0, 0.0)
                } else {
                    (2.0, 1.0, 0.0, 0.0, 0.0)
                }
            }
            MatKind::FalloffTex => (0.0, 0.0, 2.0, 2.0, 0.0),
            MatKind::InnerWall => (0.0, 0.0, 2.0, 2.0, 0.0),
            MatKind::Reflect => (0.0, 0.0, 2.0, 2.0, 1.0),
            _ => {
                if tex.is_some() {
                    (0.0, 0.0, 2.0, 2.0, 0.0)
                } else {
                    (0.0, 0.0, 0.0, 0.0, 0.0)
                }
            }
        };

        let mut side = mat.color_a;
        let mut front = mat.color_b;
        if mat.kind == MatKind::EggGlowPulse {
            let pulse = 0.65 + 0.35 * (time_sec * 4.2).sin();
            side[3] *= pulse;
            front[3] *= pulse;
        }

        gl.uniform4f(
            self.u_falloff_front.as_ref(),
            side[0],
            side[1],
            side[2],
            side[3],
        );
        gl.uniform4f(
            self.u_falloff_delta.as_ref(),
            front[0] - side[0],
            front[1] - side[1],
            front[2] - side[2],
            front[3] - side[3],
        );
        gl.uniform4f(self.u_tfactor.as_ref(), side[0], side[1], side[2], side[3]);

        gl.uniform4f(
            self.u_flags1.as_ref(),
            0.0,
            color_source,
            alpha_source,
            1.0,
        );
        gl.uniform4f(self.u_flags2.as_ref(), env_map, 0.0, alpha_mul, 0.0);
        gl.uniform4f(self.u_frag_flags1.as_ref(), color_op, alpha_op, 0.0, 0.0);

        gl.active_texture(GL::TEXTURE0);
        gl.bind_texture(GL::TEXTURE_2D, Some(tex.unwrap_or(&self.white_tex)));
        gl.uniform1i(self.u_tex0.as_ref(), 0);

        if mat.cull_none {
            gl.disable(GL::CULL_FACE);
        } else {
            gl.enable(GL::CULL_FACE);
            gl.cull_face(GL::BACK);
        }

        let is_additive = additive_override
            || matches!(
                mat.kind,
                MatKind::EggGlow | MatKind::EggGlowPulse | MatKind::InnerWall | MatKind::FalloffTex
            );
        if is_additive {
            gl.depth_mask(false);
            gl.blend_func(GL::SRC_ALPHA, GL::ONE);
        } else if side[3] < 0.99 || front[3] < 0.99 || alpha_mul < 0.99 {
            gl.depth_mask(false);
            gl.blend_func(GL::SRC_ALPHA, GL::ONE_MINUS_SRC_ALPHA);
        } else {
            gl.depth_mask(true);
            gl.blend_func(GL::SRC_ALPHA, GL::ONE_MINUS_SRC_ALPHA);
        }

        gl.bind_vertex_array(Some(&mesh.vao));
        gl.draw_elements_with_i32(mesh.draw_mode, mesh.index_count, GL::UNSIGNED_SHORT, 0);
    }

    pub fn end_scene(&self, gl: &GL, quad: &GpuMesh, crt: &CrtSettings, time_sec: f32) {
        gl.depth_mask(true);
        if !crt.enabled {
            return;
        }
        gl.bind_framebuffer(GL::FRAMEBUFFER, None);
        gl.viewport(0, 0, self.width, self.height);
        gl.disable(GL::DEPTH_TEST);
        gl.disable(GL::BLEND);
        gl.disable(GL::CULL_FACE);

        gl.use_program(Some(&self.crt_prog));
        gl.active_texture(GL::TEXTURE0);
        gl.bind_texture(GL::TEXTURE_2D, self.fbo_tex.as_ref());
        gl.uniform1i(self.u_crt_scene.as_ref(), 0);

        gl.uniform4f(
            self.u_crt_p1.as_ref(),
            crt.scanline,
            crt.curvature,
            crt.phosphor,
            crt.vignette,
        );
        gl.uniform4f(
            self.u_crt_p2.as_ref(),
            crt.bloom,
            crt.flicker,
            crt.bleed,
            crt.brightness,
        );
        gl.uniform4f(
            self.u_crt_p3.as_ref(),
            time_sec,
            self.width as f32,
            self.height as f32,
            1.0,
        );

        gl.bind_vertex_array(Some(&quad.vao));
        gl.draw_elements_with_i32(quad.draw_mode, quad.index_count, GL::UNSIGNED_SHORT, 0);
    }
}
