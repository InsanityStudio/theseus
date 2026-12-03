#!/usr/bin/env python3
"""
Extracts and converts Theseus assets (scene graphs, .xm meshes, .xbx textures,
materials, skins, audio, fonts) into web-ready formats for the Rust/WASM 240Hz renderer.
"""
import json
import os
import re
import shutil
import struct
import zlib
from pathlib import Path

THESEUS_DIR = Path(os.environ.get("THESEUS_DIR", "/tmp/Theseus"))
OUT_DIR = Path(__file__).resolve().parent.parent / "www" / "assets"


# ---------------------------------------------------------------------------
# 1. XAP Scene Graph Parser (VRML-like syntax used by mainmenu5/default.xap)
# ---------------------------------------------------------------------------
def tokenize_xap(text: str):
    tokens = []
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if c in " \t\r\n":
            i += 1
        elif c == "/" and i + 1 < n and text[i + 1] == "/":
            while i < n and text[i] != "\n":
                i += 1
        elif c == "#":
            while i < n and text[i] != "\n":
                i += 1
        elif c in "{}[]":
            tokens.append(c)
            i += 1
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                if text[j] == "\\" and j + 1 < n:
                    j += 2
                else:
                    j += 1
            tokens.append(text[i : j + 1])
            i = j + 1
        else:
            j = i
            while j < n and text[j] not in " \t\r\n{}[]\"":
                j += 1
            tokens.append(text[i:j])
            i = j
    return tokens


def parse_xap_node(tokens, idx, defs):
    def_name = None
    if tokens[idx] == "DEF":
        def_name = tokens[idx + 1]
        idx += 2
    elif tokens[idx] == "USE":
        use_name = tokens[idx + 1]
        return {"type": "USE", "name": use_name}, idx + 2

    node_type = tokens[idx]
    idx += 1
    if idx < len(tokens) and tokens[idx] == node_type:
        idx += 1
    if tokens[idx] != "{":
        ctx = " ".join(tokens[max(0, idx-10):min(len(tokens), idx+10)])
        raise ValueError(f"Expected '{{' after {node_type}, got {tokens[idx]} (context: {ctx})")
    idx += 1

    node = {"type": node_type}
    if def_name:
        node["def"] = def_name
        defs[def_name] = node

    while idx < len(tokens) and tokens[idx] != "}":
        key = tokens[idx]
        idx += 1

        if key == "children":
            if tokens[idx] != "[":
                raise ValueError(f"Expected '[' for children, got {tokens[idx]}")
            idx += 1
            children = []
            while idx < len(tokens) and tokens[idx] != "]":
                child, idx = parse_xap_node(tokens, idx, defs)
                children.append(child)
            idx += 1  # ']'
            node["children"] = children
        elif key in ("appearance", "material", "geometry", "texture"):
            child, idx = parse_xap_node(tokens, idx, defs)
            node[key] = child
        elif key in ("translation", "axis", "scale", "size", "center", "bboxCenter", "bboxSize"):
            node[key] = [float(tokens[idx]), float(tokens[idx + 1]), float(tokens[idx + 2])]
            idx += 3
        elif key in ("rotation", "scaleOrientation"):
            node[key] = [
                float(tokens[idx]),
                float(tokens[idx + 1]),
                float(tokens[idx + 2]),
                float(tokens[idx + 3]),
            ]
            idx += 4
        elif key in ("fade", "rpm", "radius", "param", "whichChoice", "transparency"):
            node[key] = float(tokens[idx])
            idx += 1
        elif key in ("visible", "alpha", "loop"):
            node[key] = tokens[idx] == "true"
            idx += 1
        elif key in ("url", "name", "text"):
            val = tokens[idx]
            if val.startswith('"') and val.endswith('"'):
                val = val[1:-1]
            node[key] = val
            idx += 1
        elif key == "DEF" or key == "USE":
            # Bare child node inside a group without `children [`? No, skip back
            idx -= 1
            child, idx = parse_xap_node(tokens, idx, defs)
            node.setdefault("children", []).append(child)
        else:
            # Fallback: single token
            node[key] = tokens[idx]
            idx += 1

    idx += 1  # '}'
    return node, idx


def extract_mainmenu5_scene():
    xap_path = THESEUS_DIR / "xips-source/mainmenu5/default.xap"
    text = xap_path.read_text(encoding="utf-8", errors="ignore")
    tokens = tokenize_xap(text)
    defs = {}
    root, _ = parse_xap_node(tokens, 0, defs)

    # Resolve USE references for materials/shapes
    def resolve_uses(n):
        if isinstance(n, dict):
            if n.get("type") == "USE":
                target = defs.get(n["name"])
                if target and target.get("type") == "MaxMaterial":
                    return {"type": "MaxMaterial", "name": target.get("name", "")}
                return n
            for k, v in list(n.items()):
                if k == "children":
                    n[k] = [resolve_uses(c) for c in v]
                elif isinstance(v, dict):
                    n[k] = resolve_uses(v)
        return n

    root = resolve_uses(root)
    out_file = OUT_DIR / "scene_mainmenu5.json"
    out_file.parent.mkdir(parents=True, exist_ok=True)
    out_file.write_text(json.dumps(root, indent=None))
    print(f"Wrote {out_file} ({out_file.stat().st_size} bytes)")


# ---------------------------------------------------------------------------
# 2. Parse materials_retail.inl + Skins (*.xbx)
# ---------------------------------------------------------------------------
def parse_materials_and_skins():
    inl_path = THESEUS_DIR / "theseus/render/materials_retail.inl"
    text = inl_path.read_text(encoding="utf-8", errors="ignore")

    # Match entries like: { _T("Name"), MK_FALLOFF, FLAGS, RGBA(r,g,b,a), RGBA(r,g,b,a), ... }
    pattern = re.compile(
        r'\{\s*_T\("([^"]+)"\)\s*,\s*(MK_[A-Z0-9_]+)\s*,\s*([^,]+)\s*,\s*(RGBA\([^)]+\)|0)\s*,\s*(RGBA\([^)]+\)|0)'
    )

    def parse_rgba(s):
        if s == "0":
            return [0, 0, 0, 0]
        nums = re.findall(r"\d+", s)
        return [int(x) for x in nums[:4]]

    retail = {}
    for m in pattern.finditer(text):
        name, kind, flags, col_a, col_b = m.groups()
        retail[name] = {
            "kind": kind,
            "cullNone": "MATINFO_CULL_NONE" in flags,
            "colorA": parse_rgba(col_a),
            "colorB": parse_rgba(col_b),
        }

    # Parse skins
    skins = {"Stock": {}}
    skins_dir = THESEUS_DIR / "Data/Skins"
    for skin_folder in sorted(skins_dir.iterdir()):
        if not skin_folder.is_dir():
            continue
        skin_name = skin_folder.name
        if skin_name == "Stock":
            continue
        xbx_file = skin_folder / f"{skin_name}.xbx"
        if not xbx_file.exists():
            # Try finding any small .xbx text file
            cands = [f for f in skin_folder.glob("*.xbx") if f.stat().st_size < 20000]
            if not cands:
                continue
            xbx_file = cands[0]
        try:
            content = xbx_file.read_text(encoding="utf-8", errors="ignore")
        except Exception:
            continue

        overrides = {}
        cur_sec = None
        for line in content.splitlines():
            line = line.strip()
            if not line or line.startswith("#") or line.startswith(";"):
                continue
            if line.startswith("[") and line.endswith("]"):
                cur_sec = line[1:-1].strip()
            elif "=" in line and cur_sec:
                k, v = line.split("=", 1)
                k = k.strip()
                v = v.strip()
                if cur_sec in ("SkinInfo", "BGMesh"):
                    continue
                if k in ("Color", "ColorA", "ColorB"):
                    parts = [int(x.strip()) for x in v.split(",") if x.strip().isdigit()]
                    if len(parts) >= 3:
                        if len(parts) == 3:
                            parts.append(255)
                        entry = overrides.setdefault(cur_sec, {})
                        if k == "Color":
                            entry["colorA"] = parts[:4]
                        elif k == "ColorA":
                            entry["colorA"] = parts[:4]
                        elif k == "ColorB":
                            entry["colorB"] = parts[:4]
        if overrides:
            skins[skin_name] = overrides

    out_file = OUT_DIR / "materials.json"
    out_file.write_text(json.dumps({"retail": retail, "skins": skins}))
    print(f"Wrote {out_file}: {len(retail)} retail materials, {len(skins)} skins")


# ---------------------------------------------------------------------------
# 3. Copy Meshes (.xm) and pack into a single binary bundle for 1-fetch load
# ---------------------------------------------------------------------------
def pack_meshes():
    mesh_sources = {}
    for p in (THESEUS_DIR / "xips-source/mainmenu5").glob("*.xm"):
        mesh_sources[p.name] = p
    orb_xm = THESEUS_DIR / "Data/Orbs/xbox/xbox.xm"
    if orb_xm.exists():
        mesh_sources["xbox.xm"] = orb_xm
    cell_xm = THESEUS_DIR / "Data/Skins/Stock/cellwall.xm"
    if cell_xm.exists():
        mesh_sources["cellwall.xm"] = cell_xm

    # Pack into meshes.pack: u32 count, then for each: u16 name_len, name, u32 data_len, data
    mesh_dir = OUT_DIR / "meshes"
    mesh_dir.mkdir(parents=True, exist_ok=True)
    buf = bytearray()
    buf.extend(struct.pack("<I", len(mesh_sources)))
    for name, path in sorted(mesh_sources.items()):
        data = path.read_bytes()
        name_b = name.encode("utf-8")
        buf.extend(struct.pack("<H", len(name_b)))
        buf.extend(name_b)
        buf.extend(struct.pack("<I", len(data)))
        buf.extend(data)
    pack_path = OUT_DIR / "meshes.pack"
    pack_path.write_bytes(buf)
    print(f"Packed {len(mesh_sources)} meshes into {pack_path} ({len(buf)} bytes)")


# ---------------------------------------------------------------------------
# 4. Decode XBX (XPR0) textures to PNG
# ---------------------------------------------------------------------------
def write_png(path: Path, width: int, height: int, rgba: bytes):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])
    idat = zlib.compress(bytes(raw), 6)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")
    path.write_bytes(png)


def decode_xbx_to_png(xbx_path: Path, out_png: Path):
    data = xbx_path.read_bytes()
    if data[:4] != b"XPR0":
        return False
    total_size, header_size = struct.unpack_from("<II", data, 4)
    # Texture struct at offset 12: Common(4), Data(4), Lock(4), Format(4), Size(4)
    fmt_word, size_word = struct.unpack_from("<II", data, 12 + 12)
    fmt = (fmt_word >> 8) & 0xFF
    usize = (fmt_word >> 20) & 0xF
    vsize = (fmt_word >> 24) & 0xF

    if fmt >= 0x10:
        w = (size_word & 0xFFF) + 1
        h = ((size_word >> 12) & 0xFFF) + 1
    else:
        w = 1 << usize
        h = 1 << vsize

    pixels_data = data[header_size:]
    rgba = bytearray(w * h * 4)

    def rgb565_to_888(c):
        r = ((c >> 11) & 0x1F) * 255 // 31
        g = ((c >> 5) & 0x3F) * 255 // 63
        b = (c & 0x1F) * 255 // 31
        return r, g, b

    if fmt == 0x0C:  # DXT1
        bw, bh = max(1, w // 4), max(1, h // 4)
        off = 0
        for by in range(bh):
            for bx in range(bw):
                c0, c1, bits = struct.unpack_from("<HHI", pixels_data, off)
                off += 8
                r0, g0, b0 = rgb565_to_888(c0)
                r1, g1, b1 = rgb565_to_888(c1)
                cols = [(r0, g0, b0, 255), (r1, g1, b1, 255)]
                if c0 > c1:
                    cols.append(((2 * r0 + r1) // 3, (2 * g0 + g1) // 3, (2 * b0 + b1) // 3, 255))
                    cols.append(((r0 + 2 * r1) // 3, (g0 + 2 * g1) // 3, (b0 + 2 * b1) // 3, 255))
                else:
                    cols.append(((r0 + r1) // 2, (g0 + g1) // 2, (b0 + b1) // 2, 255))
                    cols.append((0, 0, 0, 0))
                for py in range(4):
                    for px in range(4):
                        idx = (bits >> (2 * (py * 4 + px))) & 3
                        x = bx * 4 + px
                        y = by * 4 + py
                        if x < w and y < h:
                            p = (y * w + x) * 4
                            rgba[p : p + 4] = bytes(cols[idx])
    elif fmt in (0x0E, 0x0F):  # DXT3 / DXT5
        bw, bh = max(1, w // 4), max(1, h // 4)
        off = 0
        for by in range(bh):
            for bx in range(bw):
                alpha_block = pixels_data[off : off + 8]
                c0, c1, bits = struct.unpack_from("<HHI", pixels_data, off + 8)
                off += 16
                r0, g0, b0 = rgb565_to_888(c0)
                r1, g1, b1 = rgb565_to_888(c1)
                cols = [
                    (r0, g0, b0),
                    (r1, g1, b1),
                    ((2 * r0 + r1) // 3, (2 * g0 + g1) // 3, (2 * b0 + b1) // 3),
                    ((r0 + 2 * r1) // 3, (g0 + 2 * g1) // 3, (b0 + 2 * b1) // 3),
                ]
                if fmt == 0x0E:
                    a64 = struct.unpack_from("<Q", alpha_block, 0)[0]
                else:
                    a0, a1 = alpha_block[0], alpha_block[1]
                    abits = int.from_bytes(alpha_block[2:8], "little")
                    apal = [a0, a1]
                    if a0 > a1:
                        for k in range(1, 7):
                            apal.append(((7 - k) * a0 + k * a1) // 7)
                    else:
                        for k in range(1, 5):
                            apal.append(((5 - k) * a0 + k * a1) // 5)
                        apal.extend([0, 255])

                for py in range(4):
                    for px in range(4):
                        i = py * 4 + px
                        cidx = (bits >> (2 * i)) & 3
                        if fmt == 0x0E:
                            a = ((a64 >> (4 * i)) & 0xF) * 17
                        else:
                            a = apal[(abits >> (3 * i)) & 7]
                        x = bx * 4 + px
                        y = by * 4 + py
                        if x < w and y < h:
                            p = (y * w + x) * 4
                            r, g, b = cols[cidx]
                            rgba[p : p + 4] = bytes((r, g, b, a))
    elif fmt in (0x06, 0x07):  # Swizzled A8R8G8B8 / X8R8G8B8
        mask_u, mask_v = 0, 0
        i, j = 1, 1
        while True:
            k = 0
            if i < w:
                mask_u |= j
                j <<= 1
                k = j
            if i < h:
                mask_v |= j
                j <<= 1
                k = j
            i <<= 1
            if not k:
                break
        for swiz in range(w * h):
            u, v = 0, 0
            su, sv = swiz, swiz
            bit = 1
            m = 1
            while m <= mask_u:
                if mask_u & m:
                    u |= su & bit
                    bit <<= 1
                else:
                    su >>= 1
                m <<= 1
            bit = 1
            m = 1
            while m <= mask_v:
                if mask_v & m:
                    v |= sv & bit
                    bit <<= 1
                else:
                    sv >>= 1
                m <<= 1
            if u < w and v < h and swiz * 4 + 4 <= len(pixels_data):
                b, g, r, a = pixels_data[swiz * 4 : swiz * 4 + 4]
                if fmt == 0x07:
                    a = 255
                p = (v * w + u) * 4
                rgba[p : p + 4] = bytes((r, g, b, a))
    else:
        return False

    out_png.parent.mkdir(parents=True, exist_ok=True)
    write_png(out_png, w, h, bytes(rgba))
    print(f"Decoded {xbx_path.name} ({w}x{h}, fmt=0x{fmt:02x}) -> {out_png.name}")
    return True


def extract_textures():
    tex_list = [
        (THESEUS_DIR / "xips-source/mainmenu5/orbcellwall.xbx", OUT_DIR / "textures/orbcellwall.png"),
        (THESEUS_DIR / "xips-source/default-desktop/cellwall.xbx", OUT_DIR / "textures/cellwall.png"),
        (THESEUS_DIR / "Data/Skins/Stock/xboxlogo.xbx", OUT_DIR / "textures/xboxlogo.png"),
        (THESEUS_DIR / "Data/Skins/Stock/xbox4.xbx", OUT_DIR / "textures/xbox4.png"),
        (THESEUS_DIR / "Data/Skins/Stock/GameHilite_01.xbx", OUT_DIR / "textures/gamehilite.png"),
        (THESEUS_DIR / "Data/Skins/Stock/outline.xbx", OUT_DIR / "textures/outline.png"),
    ]
    for src, dst in tex_list:
        if src.exists():
            decode_xbx_to_png(src, dst)


# ---------------------------------------------------------------------------
# 5. Copy Audio & Fonts
# ---------------------------------------------------------------------------
def copy_audio_and_fonts():
    audio_dst = OUT_DIR / "audio"
    audio_dst.mkdir(parents=True, exist_ok=True)
    audio_files = [
        ("MainAudio/Global A Button Select.wav", "a_select.wav"),
        ("MainAudio/Global B Button Back.wav", "b_back.wav"),
        ("MainAudio/Global Scroll Beep.wav", "scroll.wav"),
        ("MainAudio/Global Main MenuFwd3ver2.wav", "menu_fwd.wav"),
        ("MainAudio/Global Main MenuBack3ver2.wav", "menu_back.wav"),
        ("MainAudio/Global Error Message B.wav", "error.wav"),
        ("MainAudio/Global Completion Beep.wav", "complete.wav"),
        ("AmbientAudio/Control Room Loop.wav", "ambient_loop.wav"),
    ]
    for rel, dst_name in audio_files:
        src = THESEUS_DIR / "Data/Audio" / rel
        if src.exists():
            shutil.copy2(src, audio_dst / dst_name)

    music_dst = OUT_DIR / "music"
    music_dst.mkdir(parents=True, exist_ok=True)
    for mp3 in (THESEUS_DIR / "Data/Music").rglob("*.mp3"):
        shutil.copy2(mp3, music_dst / mp3.name)

    fonts_dst = OUT_DIR / "fonts"
    fonts_dst.mkdir(parents=True, exist_ok=True)
    for ttf in ["NotoSans-Bold.ttf", "NotoSans-Regular.ttf"]:
        src = THESEUS_DIR / "Data/Fonts" / ttf
        if src.exists():
            shutil.copy2(src, fonts_dst / ttf)
    print("Copied audio, music, and fonts.")


if __name__ == "__main__":
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    extract_mainmenu5_scene()
    parse_materials_and_skins()
    pack_meshes()
    extract_textures()
    copy_audio_and_fonts()
    print("Asset extraction complete!")
