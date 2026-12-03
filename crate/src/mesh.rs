use std::collections::HashMap;
use web_sys::{WebGl2RenderingContext as GL, WebGlBuffer, WebGlVertexArrayObject};

// D3DFVF flags from Theseus
const D3DFVF_XYZ: u32 = 0x002;
const D3DFVF_NORMAL: u32 = 0x010;
const D3DFVF_DIFFUSE: u32 = 0x040;
const D3DFVF_TEX1: u32 = 0x100;
const D3DFVF_NORMPACKED3: u32 = 0x20000000;

pub struct GpuMesh {
    pub vao: WebGlVertexArrayObject,
    pub _vbo: WebGlBuffer,
    pub _ibo: WebGlBuffer,
    pub index_count: i32,
    pub draw_mode: u32, // GL::TRIANGLES or GL::TRIANGLE_STRIP
    pub has_normal: bool,
    pub has_diffuse: bool,
    pub has_tex: bool,
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn read_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn read_f32(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn unpack_normal_111110(packed: u32) -> [f32; 3] {
    let mut x = (packed & 0x7FF) as i32;
    let mut y = ((packed >> 11) & 0x7FF) as i32;
    let mut z = ((packed >> 22) & 0x3FF) as i32;
    if x >= 1024 {
        x -= 2048;
    }
    if y >= 1024 {
        y -= 2048;
    }
    if z >= 512 {
        z -= 1024;
    }
    [x as f32 / 1023.0, y as f32 / 1023.0, z as f32 / 511.0]
}

/// Unified vertex layout uploaded to WebGL2:
/// [pos.x, pos.y, pos.z, nrm.x, nrm.y, nrm.z, col.r, col.g, col.b, col.a, uv.u, uv.v] (12 floats = 48 bytes)
fn upload_mesh(
    gl: &GL,
    verts: &[f32],
    indices: &[u16],
    draw_mode: u32,
    has_normal: bool,
    has_diffuse: bool,
    has_tex: bool,
) -> Result<GpuMesh, String> {
    let vao = gl
        .create_vertex_array()
        .ok_or("failed to create VAO")?;
    gl.bind_vertex_array(Some(&vao));

    let vbo = gl.create_buffer().ok_or("failed to create VBO")?;
    gl.bind_buffer(GL::ARRAY_BUFFER, Some(&vbo));
    unsafe {
        let view = js_sys::Float32Array::view(verts);
        gl.buffer_data_with_array_buffer_view(GL::ARRAY_BUFFER, &view, GL::STATIC_DRAW);
    }

    let ibo = gl.create_buffer().ok_or("failed to create IBO")?;
    gl.bind_buffer(GL::ELEMENT_ARRAY_BUFFER, Some(&ibo));
    unsafe {
        let view = js_sys::Uint16Array::view(indices);
        gl.buffer_data_with_array_buffer_view(GL::ELEMENT_ARRAY_BUFFER, &view, GL::STATIC_DRAW);
    }

    let stride = 12 * 4;
    // location 0: a_position (vec3)
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_with_i32(0, 3, GL::FLOAT, false, stride, 0);
    // location 1: a_normal (vec3)
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_with_i32(1, 3, GL::FLOAT, false, stride, 3 * 4);
    // location 2: a_color0 (vec4)
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_with_i32(2, 4, GL::FLOAT, false, stride, 6 * 4);
    // location 3: a_texcoord0 (vec2)
    gl.enable_vertex_attrib_array(3);
    gl.vertex_attrib_pointer_with_i32(3, 2, GL::FLOAT, false, stride, 10 * 4);

    gl.bind_vertex_array(None);

    Ok(GpuMesh {
        vao,
        _vbo: vbo,
        _ibo: ibo,
        index_count: indices.len() as i32,
        draw_mode,
        has_normal,
        has_diffuse,
        has_tex,
    })
}

pub fn parse_xm(gl: &GL, data: &[u8]) -> Result<GpuMesh, String> {
    if data.len() < 24 {
        return Err("xm too small".into());
    }
    let prim_type = read_u32(data, 0);
    let _face_count = read_u32(data, 4);
    let fvf = read_u32(data, 8);
    let stride = read_u32(data, 12) as usize;
    let vert_count = read_u32(data, 16) as usize;
    let index_count = read_u32(data, 20) as usize;

    let vb_start = 24;
    let ib_start = vb_start + vert_count * stride;
    if ib_start + index_count * 2 > data.len() {
        return Err("xm truncated".into());
    }

    let has_xyz = (fvf & D3DFVF_XYZ) != 0;
    let has_norm_float = (fvf & D3DFVF_NORMAL) != 0;
    let has_norm_packed = (fvf & D3DFVF_NORMPACKED3) != 0;
    let has_diffuse = (fvf & D3DFVF_DIFFUSE) != 0;
    let has_tex = (fvf & D3DFVF_TEX1) != 0 || ((fvf & 0xF00) != 0);

    let mut verts = Vec::with_capacity(vert_count * 12);
    for i in 0..vert_count {
        let mut o = vb_start + i * stride;
        let (px, py, pz) = if has_xyz {
            let v = (read_f32(data, o), read_f32(data, o + 4), read_f32(data, o + 8));
            o += 12;
            v
        } else {
            (0.0, 0.0, 0.0)
        };

        let (nx, ny, nz) = if has_norm_float {
            let n = (read_f32(data, o), read_f32(data, o + 4), read_f32(data, o + 8));
            o += 12;
            n
        } else if has_norm_packed {
            let p = read_u32(data, o);
            o += 4;
            let n = unpack_normal_111110(p);
            (n[0], n[1], n[2])
        } else {
            (0.0, 0.0, 1.0)
        };

        let (cr, cg, cb, ca) = if has_diffuse && o + 4 <= vb_start + (i + 1) * stride {
            // D3DCOLOR is BGRA in little-endian u32
            let b = data[o] as f32 / 255.0;
            let g = data[o + 1] as f32 / 255.0;
            let r = data[o + 2] as f32 / 255.0;
            let a = data[o + 3] as f32 / 255.0;
            o += 4;
            (r, g, b, a)
        } else {
            (1.0, 1.0, 1.0, 1.0)
        };

        let (u, v) = if has_tex && o + 8 <= vb_start + (i + 1) * stride {
            (read_f32(data, o), read_f32(data, o + 4))
        } else {
            (0.0, 0.0)
        };

        verts.extend_from_slice(&[px, py, pz, nx, ny, nz, cr, cg, cb, ca, u, v]);
    }

    let mut indices = Vec::with_capacity(index_count);
    for i in 0..index_count {
        indices.push(read_u16(data, ib_start + i * 2));
    }

    let draw_mode = if prim_type == 5 {
        GL::TRIANGLE_STRIP
    } else {
        GL::TRIANGLES
    };

    upload_mesh(
        gl,
        &verts,
        &indices,
        draw_mode,
        has_norm_float || has_norm_packed,
        has_diffuse,
        has_tex,
    )
}

pub fn unpack_meshes(gl: &GL, pack: &[u8]) -> Result<HashMap<String, GpuMesh>, String> {
    let mut map = HashMap::new();
    if pack.len() < 4 {
        return Ok(map);
    }
    let count = read_u32(pack, 0) as usize;
    let mut off = 4;
    for _ in 0..count {
        let name_len = read_u16(pack, off) as usize;
        off += 2;
        let name = String::from_utf8_lossy(&pack[off..off + name_len]).to_string();
        off += name_len;
        let data_len = read_u32(pack, off) as usize;
        off += 4;
        let mesh_data = &pack[off..off + data_len];
        off += data_len;
        if let Ok(gpu) = parse_xm(gl, mesh_data) {
            map.insert(name, gpu);
        }
    }
    Ok(map)
}

pub fn create_sphere(gl: &GL, radius: f32, slices: u32, stacks: u32) -> Result<GpuMesh, String> {
    let mut verts = Vec::new();
    let mut indices = Vec::new();

    for stack in 0..=stacks {
        let v = stack as f32 / stacks as f32;
        let phi = v * std::f32::consts::PI;
        let sin_phi = phi.sin();
        let cos_phi = phi.cos();

        for slice in 0..=slices {
            let u = slice as f32 / slices as f32;
            let theta = u * std::f32::consts::TAU;
            let nx = theta.cos() * sin_phi;
            let ny = cos_phi;
            let nz = theta.sin() * sin_phi;
            verts.extend_from_slice(&[
                nx * radius,
                ny * radius,
                nz * radius,
                nx,
                ny,
                nz,
                1.0,
                1.0,
                1.0,
                1.0,
                u,
                v,
            ]);
        }
    }

    let ring = slices + 1;
    for stack in 0..stacks {
        for slice in 0..slices {
            let a = (stack * ring + slice) as u16;
            let b = ((stack + 1) * ring + slice) as u16;
            let c = ((stack + 1) * ring + slice + 1) as u16;
            let d = (stack * ring + slice + 1) as u16;
            indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }

    upload_mesh(gl, &verts, &indices, GL::TRIANGLES, true, false, true)
}

pub fn create_fullscreen_quad(gl: &GL) -> Result<GpuMesh, String> {
    let verts: [f32; 48] = [
        -1.0, -1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0,
         1.0, -1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
         1.0,  1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
        -1.0,  1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0,
    ];
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
    upload_mesh(gl, &verts, &indices, GL::TRIANGLES, false, false, true)
}
