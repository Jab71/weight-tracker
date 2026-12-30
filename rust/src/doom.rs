//! Мини-движок DOOM: читает WAD с устройства, рендерит уровень (MAP01
//! или E1M1) воксельным рейкастингом по секторам. Без монстров, дверей
//! и звука — это ради забавы, а не порт Chocolate Doom.

use jni::objects::{JIntArray, JObject, JString};
use jni::sys;
use jni::JNIEnv;
use std::collections::HashMap;
use std::sync::Mutex;

pub const INPUT_FWD: i32 = 1;
pub const INPUT_BACK: i32 = 2;
pub const INPUT_STRAFE_L: i32 = 4;
pub const INPUT_STRAFE_R: i32 = 8;
pub const INPUT_TURN_L: i32 = 16;
pub const INPUT_TURN_R: i32 = 32;
pub const INPUT_FIRE: i32 = 64;

#[derive(Clone)]
struct Image {
    w: usize,
    h: usize,
    px: Vec<u32>,
}

#[derive(Clone)]
struct Sector {
    floor: f32,
    ceil: f32,
    floor_pic: String,
    ceil_pic: String,
    light: i16,
    edges: Vec<(f32, f32, f32, f32)>,
}

#[derive(Clone)]
struct SideDef {
    tex_top: String,
    tex_mid: String,
    tex_bot: String,
    sector: usize,
}

#[derive(Clone)]
struct Segment {
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    front: Option<usize>,
    back: Option<usize>,
}

struct Level {
    sectors: Vec<Sector>,
    sides: Vec<SideDef>,
    segs: Vec<Segment>,
    textures: HashMap<String, Image>,
    flats: HashMap<String, Image>,
    player_start: (f32, f32, f32),
}

struct Game {
    level: Level,
    x: f32,
    y: f32,
    angle: f32,
    sector: usize,
    fire: f32,
}

static GAME: Mutex<Option<Game>> = Mutex::new(None);

fn i16le(d: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([d[o], d[o + 1]])
}

fn u16le(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}

fn i32le(d: &[u8], o: usize) -> i32 {
    i32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

fn name8(b: &[u8]) -> String {
    String::from_utf8_lossy(b)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

fn argb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn shade(px: u32, f: f32) -> u32 {
    if px >> 24 == 0 {
        return 0;
    }
    let f = f.clamp(0.0, 1.0);
    argb(
        (((px >> 16) & 0xFF) as f32 * f) as u8,
        (((px >> 8) & 0xFF) as f32 * f) as u8,
        ((px & 0xFF) as f32 * f) as u8,
    )
}

fn shade_factor(dist: f32, light: i16) -> f32 {
    let dl = (1.15 - dist / 1100.0).clamp(0.25, 1.0);
    let ll = (light as f32 / 255.0) * 0.65 + 0.35;
    (dl * ll).clamp(0.15, 1.0)
}

struct Lump {
    pos: usize,
    size: usize,
    name: String,
}

fn lump_data<'a>(data: &'a [u8], lumps: &[Lump], idx: usize) -> Option<&'a [u8]> {
    let l = lumps.get(idx)?;
    data.get(l.pos..l.pos + l.size)
}

fn decode_patch(data: &[u8], pal: &[[u8; 3]; 256]) -> Option<(usize, usize, Vec<u32>)> {
    if data.len() < 8 {
        return None;
    }
    let w = i16le(data, 0).max(0) as usize;
    let h = i16le(data, 2).max(0) as usize;
    if w == 0 || h == 0 || data.len() < 8 + w * 4 {
        return None;
    }
    let mut px = vec![0u32; w * h];
    for x in 0..w {
        let mut o = i32le(data, 8 + x * 4).max(0) as usize;
        while o < data.len() && data[o] != 0xFF {
            let top = data[o] as usize;
            let Some(&len) = data.get(o + 1) else { break };
            let len = len as usize;
            for i in 0..len {
                let yy = top + i;
                if yy < h {
                    if let Some(&idx) = data.get(o + 4 + i) {
                        let c = pal[idx as usize];
                        px[yy * w + x] = argb(c[0], c[1], c[2]);
                    }
                }
            }
            o += 4 + len + 1;
        }
    }
    Some((w, h, px))
}

fn build_texture(
    data: &[u8],
    lumps: &[Lump],
    by_name: &HashMap<String, usize>,
    pal: &[[u8; 3]; 256],
    tex_name: &str,
) -> Option<Image> {
    let tex_idx = (*by_name.get("TEXTURE1")?).max(*by_name.get("TEXTURE2").unwrap_or(&0));
    let td = lump_data(data, lumps, tex_idx)?;
    if td.len() < 4 {
        return None;
    }
    let num = i32le(td, 0).max(0) as usize;
    let mut def_off = None;
    for i in 0..num {
        let oo = match td.get(4 + i * 4..8 + i * 4) {
            Some(b) => i32le(b, 0),
            None => break,
        };
        let oo = oo.max(0) as usize;
        if oo + 22 > td.len() {
            continue;
        }
        if name8(&td[oo..oo + 8]) == tex_name {
            def_off = Some(oo);
            break;
        }
    }
    let oo = def_off?;
    let w = i16le(td, oo + 12).max(0) as usize;
    let h = i16le(td, oo + 14).max(0) as usize;
    if w == 0 || h == 0 {
        return None;
    }
    let npat = i16le(td, oo + 20).max(0) as usize;
    let pd = lump_data(data, lumps, *by_name.get("PNAMES")?)?;
    if pd.len() < 4 {
        return None;
    }
    let mut img = Image {
        w,
        h,
        px: vec![0u32; w * h],
    };
    for p in 0..npat {
        let po = oo + 22 + p * 10;
        if po + 10 > td.len() || pd.len() < 6 {
            break;
        }
        // mappatch: originx, originy, patch (индекс в PNAMES), stepdir, colormap.
        let left = i16le(td, po) as i32;
        let top = i16le(td, po + 2) as i32;
        let pidx = i16le(td, po + 4).max(0) as usize;
        // PNAMES: заголовок + последовательный массив имён по 8 байт.
        let poff = 4 + pidx * 8;
        if poff + 8 > pd.len() {
            continue;
        }
        let pname = name8(&pd[poff..poff + 8]);
        let Some(&p) = by_name.get(&pname) else {
            continue;
        };
        let Some(pdata) = lump_data(data, lumps, p) else {
            continue;
        };
        let Some((pw, ph, ppx)) = decode_patch(pdata, pal) else {
            continue;
        };
        for yy in 0..ph {
            for xx in 0..pw {
                let c = ppx[yy * pw + xx];
                if c >> 24 == 0 {
                    continue;
                }
                let dx = left + xx as i32;
                let dy = top + yy as i32;
                if dx >= 0 && dy >= 0 && (dx as usize) < w && (dy as usize) < h {
                    img.px[dy as usize * w + dx as usize] = c;
                }
            }
        }
    }
    Some(img)
}

fn build_flat(
    data: &[u8],
    lumps: &[Lump],
    by_name: &HashMap<String, usize>,
    pal: &[[u8; 3]; 256],
    name: &str,
) -> Option<Image> {
    let &idx = by_name.get(name)?;
    let d = lump_data(data, lumps, idx)?;
    if d.len() < 4096 {
        return None;
    }
    let px = (0..4096)
        .map(|i| {
            let c = pal[d[i] as usize];
            argb(c[0], c[1], c[2])
        })
        .collect();
    Some(Image { w: 64, h: 64, px })
}

fn load_level(data: &[u8]) -> Option<Level> {
    if data.len() < 12 {
        return None;
    }
    let ident = &data[0..4];
    if ident != b"IWAD" && ident != b"PWAD" {
        return None;
    }
    let num = i32le(data, 4).max(0) as usize;
    let ofs = i32le(data, 8).max(0) as usize;
    if num == 0 || ofs + num * 16 > data.len() {
        return None;
    }
    let mut lumps: Vec<Lump> = Vec::with_capacity(num);
    for i in 0..num {
        let o = ofs + i * 16;
        lumps.push(Lump {
            pos: i32le(data, o).max(0) as usize,
            size: i32le(data, o + 4).max(0) as usize,
            name: name8(&data[o + 8..o + 16]),
        });
    }
    let mut by_name: HashMap<String, usize> = HashMap::new();
    for (i, l) in lumps.iter().enumerate() {
        by_name.insert(l.name.clone(), i);
    }
    let mut pal = [[0u8; 3]; 256];
    let pal_data = lump_data(data, &lumps, *by_name.get("PLAYPAL")?)?;
    if pal_data.len() < 768 {
        return None;
    }
    for i in 0..256 {
        pal[i] = [pal_data[i * 3], pal_data[i * 3 + 1], pal_data[i * 3 + 2]];
    }

    let marker: String = if by_name.contains_key("MAP01") {
        "MAP01".to_string()
    } else if by_name.contains_key("E1M1") {
        "E1M1".to_string()
    } else {
        let mut found: Option<String> = None;
        for i in 1..=32 {
            let cand = format!("MAP{:02}", i);
            if by_name.contains_key(&cand) {
                found = Some(cand);
                break;
            }
        }
        found?
    };
    let mi = *by_name.get(&marker)?;
    if mi + 8 >= lumps.len() {
        return None;
    }
    // Порядок lump'ов уровня: THINGS, LINEDEFS, SIDEDEFS, VERTEXES, SEGS,
    // SSECTORS, NODES, SECTORS, REJECT, BLOCKMAP.
    let things = lump_data(data, &lumps, mi + 1)?;
    let linedefs = lump_data(data, &lumps, mi + 2)?;
    let sidedefs = lump_data(data, &lumps, mi + 3)?;
    let vertexes = lump_data(data, &lumps, mi + 4)?;
    let sectors_raw = lump_data(data, &lumps, mi + 8)?;

    let verts: Vec<(f32, f32)> = vertexes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| (i16le(c, 0) as f32, i16le(c, 2) as f32))
        .collect();

    let mut sectors: Vec<Sector> = sectors_raw
        .as_chunks::<26>()
        .0
        .iter()
        .map(|c| Sector {
            floor: i16le(c, 0) as f32,
            ceil: i16le(c, 2) as f32,
            floor_pic: name8(&c[4..12]),
            ceil_pic: name8(&c[12..20]),
            light: i16le(c, 20),
            edges: Vec::new(),
        })
        .collect();
    if sectors.is_empty() {
        return None;
    }

    let sides: Vec<SideDef> = sidedefs
        .as_chunks::<30>()
        .0
        .iter()
        .map(|c| {
            let sec = i16le(c, 28);
            SideDef {
                // pagetop(2) и pagebottom(2) идут перед текстурами.
                tex_top: name8(&c[4..12]),
                tex_mid: name8(&c[12..20]),
                tex_bot: name8(&c[20..28]),
                sector: if sec >= 0 && (sec as usize) < sectors.len() {
                    sec as usize
                } else {
                    usize::MAX
                },
            }
        })
        .collect();

    let mut segs: Vec<Segment> = Vec::new();
    for c in linedefs.as_chunks::<14>().0 {
        let v1 = u16le(c, 0) as usize;
        let v2 = u16le(c, 2) as usize;
        if v1 >= verts.len() || v2 >= verts.len() {
            continue;
        }
        let s1 = u16le(c, 10);
        let s2 = u16le(c, 12);
        let front = if s1 != 0xFFFF && (s1 as usize) < sides.len() {
            Some(s1 as usize)
        } else {
            None
        };
        let back = if s2 != 0xFFFF && (s2 as usize) < sides.len() {
            Some(s2 as usize)
        } else {
            None
        };
        segs.push(Segment {
            x1: verts[v1].0,
            y1: verts[v1].1,
            x2: verts[v2].0,
            y2: verts[v2].1,
            front,
            back,
        });
    }

    for seg in &segs {
        for si in [seg.front, seg.back].into_iter().flatten() {
            let sec = sides[si].sector;
            if sec < sectors.len() {
                sectors[sec].edges.push((seg.x1, seg.y1, seg.x2, seg.y2));
            }
        }
    }

    let mut textures: HashMap<String, Image> = HashMap::new();
    for side in &sides {
        for tex in [&side.tex_top, &side.tex_mid, &side.tex_bot] {
            if !tex.is_empty() && tex != "-" && !textures.contains_key(tex) {
                if let Some(img) = build_texture(data, &lumps, &by_name, &pal, tex) {
                    textures.insert(tex.clone(), img);
                }
            }
        }
    }
    let mut flats: HashMap<String, Image> = HashMap::new();
    for sec in &sectors {
        for pic in [&sec.floor_pic, &sec.ceil_pic] {
            if !pic.is_empty() && pic != "-" && !flats.contains_key(pic) {
                if let Some(img) = build_flat(data, &lumps, &by_name, &pal, pic) {
                    flats.insert(pic.clone(), img);
                }
            }
        }
    }

    let mut player_start = (0.0f32, 0.0f32, 0.0f32);
    for c in things.as_chunks::<10>().0 {
        if u16le(c, 6) == 1 {
            player_start = (
                i16le(c, 0) as f32,
                i16le(c, 2) as f32,
                i16le(c, 4) as f32 * std::f32::consts::PI / 180.0,
            );
            break;
        }
    }

    Some(Level {
        sectors,
        sides,
        segs,
        textures,
        flats,
        player_start,
    })
}

fn cross(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    ax * by - ay * bx
}

/// Сторона игрока относительно линии: front в DOOM лежит справа по ходу
/// v1->v2, поэтому cross < 0 — это front, cross > 0 — back.
fn sidedef_on_side(seg: &Segment, x: f32, y: f32) -> Option<(usize, bool)> {
    let c = cross(seg.x2 - seg.x1, seg.y2 - seg.y1, x - seg.x1, y - seg.y1);
    if c < 0.0 {
        seg.front
            .map(|i| (i, true))
            .or_else(|| seg.back.map(|i| (i, false)))
    } else {
        seg.back
            .map(|i| (i, false))
            .or_else(|| seg.front.map(|i| (i, true)))
    }
}

fn pick_tex(a: &str, b: &str) -> String {
    if !a.is_empty() && a != "-" {
        a.to_string()
    } else {
        b.to_string()
    }
}

#[derive(Clone, Debug)]
struct Span {
    bot: f32,
    top: f32,
    tex: String,
    light: i16,
}

fn spans_for(level: &Level, seg: &Segment, px: f32, py: f32) -> Vec<Span> {
    let Some((side_a_idx, _)) = sidedef_on_side(seg, px, py) else {
        return Vec::new();
    };
    let side_a = &level.sides[side_a_idx];
    if side_a.sector >= level.sectors.len() {
        return Vec::new();
    }
    let sec_a = &level.sectors[side_a.sector];
    let other_idx = if seg.front == Some(side_a_idx) {
        seg.back
    } else {
        seg.front
    };
    let side_b = other_idx.and_then(|i| level.sides.get(i));
    let sec_b = side_b.and_then(|s| level.sectors.get(s.sector));

    match sec_b {
        None => vec![Span {
            bot: sec_a.floor,
            top: sec_a.ceil,
            tex: pick_tex(&side_a.tex_mid, &side_a.tex_top),
            light: sec_a.light,
        }],
        Some(sec_b) => {
            let side_b = side_b.unwrap();
            let mut v = Vec::new();
            if sec_a.ceil != sec_b.ceil {
                let (owner_side, owner_sec) = if sec_a.ceil > sec_b.ceil {
                    (side_a, sec_a)
                } else {
                    (side_b, sec_b)
                };
                v.push(Span {
                    bot: sec_a.ceil.min(sec_b.ceil),
                    top: sec_a.ceil.max(sec_b.ceil),
                    tex: pick_tex(&owner_side.tex_top, &owner_side.tex_mid),
                    light: owner_sec.light,
                });
            }
            if sec_a.floor != sec_b.floor {
                let (owner_side, owner_sec) = if sec_a.floor < sec_b.floor {
                    (side_a, sec_a)
                } else {
                    (side_b, sec_b)
                };
                v.push(Span {
                    bot: sec_a.floor.min(sec_b.floor),
                    top: sec_a.floor.max(sec_b.floor),
                    tex: pick_tex(&owner_side.tex_bot, &owner_side.tex_mid),
                    light: owner_sec.light,
                });
            }
            v
        }
    }
}

fn cast_ray(level: &Level, ox: f32, oy: f32, dx: f32, dy: f32) -> Option<(f32, f32, usize)> {
    let mut best: Option<(f32, f32, usize)> = None;
    let mut best_t = f32::MAX;
    for (i, s) in level.segs.iter().enumerate() {
        let sx = s.x2 - s.x1;
        let sy = s.y2 - s.y1;
        let denom = cross(dx, dy, sx, sy);
        if denom.abs() < 1e-6 {
            continue;
        }
        let wx = s.x1 - ox;
        let wy = s.y1 - oy;
        let t = cross(wx, wy, sx, sy) / denom;
        if t <= 0.05 || t >= best_t {
            continue;
        }
        let u = cross(wx, wy, dx, dy) / denom;
        if !(0.0..1.0).contains(&u) {
            continue;
        }
        best = Some((t, u, i));
        best_t = t;
    }
    best
}

fn point_in_sector(level: &Level, x: f32, y: f32) -> Option<usize> {
    for (idx, sec) in level.sectors.iter().enumerate() {
        let mut inside = false;
        for &(x1, y1, x2, y2) in &sec.edges {
            if (y1 > y) != (y2 > y) {
                let xint = x1 + (y - y1) * (x2 - x1) / (y2 - y1);
                if xint > x {
                    inside = !inside;
                }
            }
        }
        if inside {
            return Some(idx);
        }
    }
    None
}

fn seg_distance(seg: &Segment, x: f32, y: f32) -> f32 {
    let vx = seg.x2 - seg.x1;
    let vy = seg.y2 - seg.y1;
    let len2 = vx * vx + vy * vy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((x - seg.x1) * vx + (y - seg.y1) * vy) / len2).clamp(0.0, 1.0)
    };
    let dx = x - (seg.x1 + t * vx);
    let dy = y - (seg.y1 + t * vy);
    (dx * dx + dy * dy).sqrt()
}

fn blocked(level: &Level, x: f32, y: f32, cur_floor: f32) -> bool {
    let body_lo = cur_floor;
    let body_hi = cur_floor + 56.0;
    for seg in &level.segs {
        let spans = spans_for(level, seg, x, y);
        if spans.is_empty() {
            continue;
        }
        if !spans.iter().any(|s| s.top > body_lo && s.bot < body_hi) {
            continue;
        }
        if seg_distance(seg, x, y) < 16.0 {
            return true;
        }
    }
    false
}

fn update(game: &mut Game, input: i32, dt: f32) {
    if input & INPUT_TURN_L != 0 {
        game.angle += 2.6 * dt;
    }
    if input & INPUT_TURN_R != 0 {
        game.angle -= 2.6 * dt;
    }
    if input & INPUT_FIRE != 0 {
        game.fire = 0.09;
    }
    game.fire = (game.fire - dt).max(0.0);

    let fwd_in = (if input & INPUT_FWD != 0 { 1.0 } else { 0.0 })
        - (if input & INPUT_BACK != 0 { 1.0 } else { 0.0 });
    let strafe_in = (if input & INPUT_STRAFE_R != 0 {
        1.0
    } else {
        0.0
    }) - (if input & INPUT_STRAFE_L != 0 {
        1.0
    } else {
        0.0
    });
    if fwd_in == 0.0 && strafe_in == 0.0 {
        if let Some(s) = point_in_sector(&game.level, game.x, game.y) {
            game.sector = s;
        }
        return;
    }
    let (sin, cos) = game.angle.sin_cos();
    let (fx, fy) = (cos, sin);
    let (rx, ry) = (sin, -cos);
    let mut mx = fx * fwd_in + rx * strafe_in;
    let mut my = fy * fwd_in + ry * strafe_in;
    let len = (mx * mx + my * my).sqrt();
    if len > 0.0 {
        mx /= len;
        my /= len;
    }
    let step = 190.0 * dt;
    let dx = mx * step;
    let dy = my * step;
    let cur_floor = game.level.sectors[game.sector.min(game.level.sectors.len() - 1)].floor;
    if !blocked(&game.level, game.x + dx, game.y, cur_floor) {
        game.x += dx;
    }
    if !blocked(&game.level, game.x, game.y + dy, cur_floor) {
        game.y += dy;
    }
    if let Some(s) = point_in_sector(&game.level, game.x, game.y) {
        game.sector = s;
    }
}

struct ColSpan {
    y0: f32,
    y1: f32,
    span: Span,
    u: f32,
}

fn wall_pixel(
    level: &Level,
    cs: &ColSpan,
    perp: f32,
    focal: f32,
    horizon: f32,
    eye: f32,
    row: usize,
) -> u32 {
    let magenta = argb(255, 0, 255);
    let Some(tex) = level.textures.get(&cs.span.tex) else {
        return shade(magenta, shade_factor(perp, cs.span.light));
    };
    let world_z = eye + (horizon - (row as f32 + 0.5)) * perp / focal;
    let vfrac = if cs.span.top > cs.span.bot {
        ((cs.span.top - world_z) / (cs.span.top - cs.span.bot)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let tx = ((cs.u * tex.w as f32) as usize) % tex.w;
    let ty = ((vfrac * tex.h as f32) as usize).min(tex.h - 1);
    let c = tex.px[ty * tex.w + tx];
    if c >> 24 == 0 {
        return 0xFF000000;
    }
    shade(c, shade_factor(perp, cs.span.light))
}

fn render(game: &Game, w: usize, h: usize, out: &mut [i32]) {
    let level = &game.level;
    if level.sectors.is_empty() {
        out.fill(0xFF000000u32 as i32);
        return;
    }
    let sec_idx = game.sector.min(level.sectors.len() - 1);
    let sec = &level.sectors[sec_idx];
    let eye = sec.floor + 41.0;
    let horizon = h as f32 * 0.5;
    let tan = (1.153f32 / 2.0).tan();
    let focal = horizon / tan;
    let (sin, cos) = game.angle.sin_cos();
    let (dirx, diry) = (cos, sin);
    let (planex, planey) = (-sin * tan, cos * tan);

    for x in 0..w {
        let cam = 2.0 * ((x as f32 + 0.5) / w as f32) - 1.0;
        let dx = dirx + planex * cam;
        let dy = diry + planey * cam;
        let hit = cast_ray(level, game.x, game.y, dx, dy);

        let mut colspans: Vec<ColSpan> = Vec::new();
        let mut far_sector: Option<usize> = None;
        let mut perp = 0.0f32;
        if let Some((t, u, si)) = hit {
            perp = t;
            let seg = &level.segs[si];
            if let Some((side_idx, _)) = sidedef_on_side(seg, game.x, game.y) {
                let other = if seg.front == Some(side_idx) {
                    seg.back
                } else {
                    seg.front
                };
                if let Some(oi) = other {
                    if let Some(os) = level.sides.get(oi) {
                        if os.sector < level.sectors.len() {
                            far_sector = Some(os.sector);
                        }
                    }
                }
            }
            for span in spans_for(level, seg, game.x, game.y) {
                let y0 = horizon - ((span.top - eye) * focal / perp);
                let y1 = horizon - ((span.bot - eye) * focal / perp);
                colspans.push(ColSpan { y0, y1, span, u });
            }
        }

        for y in 0..h {
            let yf = y as f32 + 0.5;
            let wall = colspans.iter().find(|cs| yf >= cs.y0 && yf < cs.y1);
            let px: u32 = if let Some(cs) = wall {
                wall_pixel(level, cs, perp, focal, horizon, eye, y)
            } else {
                let above = yf < horizon;
                let sidx = if above {
                    far_sector.unwrap_or(sec_idx)
                } else {
                    sec_idx
                };
                let s = &level.sectors[sidx];
                let (plane_z, pic) = if above {
                    (s.ceil, &s.ceil_pic)
                } else {
                    (s.floor, &s.floor_pic)
                };
                let p = (yf - horizon) / focal;
                if p.abs() < 1e-6 {
                    0xFF000000
                } else {
                    let t = (eye - plane_z) / p;
                    if !t.is_finite() || t <= 0.0 {
                        0xFF000000
                    } else {
                        let wx = game.x + dx * t;
                        let wy = game.y + dy * t;
                        let euclid = t * (dx * dx + dy * dy).sqrt();
                        match level.flats.get(pic) {
                            Some(img) => {
                                let tx = wx.rem_euclid(img.w as f32) as usize % img.w;
                                let ty = wy.rem_euclid(img.h as f32) as usize % img.h;
                                shade(img.px[ty * img.w + tx], shade_factor(euclid, s.light))
                            }
                            None => shade(argb(48, 48, 48), shade_factor(euclid, s.light)),
                        }
                    }
                }
            };
            out[y * w + x] = px as i32;
        }
    }

    if game.fire > 0.0 {
        let cx = (w / 2) as i32;
        let cy = h as i32 - 8;
        let rad = (h as f32 * 0.30) as i32;
        for yy in (cy - rad).max(0)..(h as i32).min(cy + rad) {
            for xx in (cx - rad).max(0)..(cx + rad).min(w as i32) {
                let ddx = (xx - cx) as f32;
                let ddy = (yy - cy) as f32;
                let d = (ddx * ddx + ddy * ddy).sqrt() / rad.max(1) as f32;
                if d < 1.0 {
                    let idx = yy as usize * w + xx as usize;
                    let cur = out[idx] as u32;
                    let add = 1.0 - d;
                    let r = (((cur >> 16) & 0xFF) as f32 + 255.0 * add).min(255.0) as u32;
                    let g = (((cur >> 8) & 0xFF) as f32 + 170.0 * add).min(255.0) as u32;
                    let b = ((cur & 0xFF) as f32 + 30.0 * add).min(255.0) as u32;
                    out[idx] = argb(r as u8, g as u8, b as u8) as i32;
                }
            }
        }
    }

    let cx = (w / 2) as i32;
    let cy = (h / 2) as i32;
    for d in -7..=7 {
        for (xx, yy) in [(cx + d, cy), (cx, cy + d)] {
            if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                out[yy as usize * w + xx as usize] = 0xFFFFFFFFu32 as i32;
            }
        }
    }
}

/// # Safety
/// Вызывается только виртуальной машиной JNI с валидными ссылками на строки.
#[no_mangle]
pub unsafe extern "system" fn Java_com_example_weighttracker_DoomActivity_nativeLoadWad(
    mut env: JNIEnv,
    _this: JObject,
    path: JString,
) -> sys::jboolean {
    let Some(path) = crate::to_string(&mut env, &path) else {
        return sys::JNI_FALSE;
    };
    let Ok(data) = std::fs::read(&path) else {
        return sys::JNI_FALSE;
    };
    let Some(level) = load_level(&data) else {
        return sys::JNI_FALSE;
    };
    let (x, y, angle) = level.player_start;
    let sector = point_in_sector(&level, x, y).unwrap_or(0);
    let mut guard = GAME.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(Game {
        level,
        x,
        y,
        angle,
        sector,
        fire: 0.0,
    });
    sys::JNI_TRUE
}

/// # Safety
/// Вызывается только виртуальной машиной JNI; массив пикселей — валидный
/// jint-массив размером не меньше w*h.
#[no_mangle]
pub unsafe extern "system" fn Java_com_example_weighttracker_DoomActivity_nativeFrame(
    env: JNIEnv,
    _this: JObject,
    w: sys::jint,
    h: sys::jint,
    pixels: JIntArray,
    input: sys::jint,
    dt: sys::jfloat,
) -> sys::jboolean {
    if w <= 0 || h <= 0 {
        return sys::JNI_FALSE;
    }
    let len = (w as usize) * (h as usize);
    let Ok(orig_len) = env.get_array_length(&pixels) else {
        return sys::JNI_FALSE;
    };
    if (orig_len as usize) < len {
        return sys::JNI_FALSE;
    }
    let mut buf = vec![0i32; len];
    if env.get_int_array_region(&pixels, 0, &mut buf).is_err() {
        return sys::JNI_FALSE;
    }
    let mut guard = GAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(game) = guard.as_mut() else {
        return sys::JNI_FALSE;
    };
    update(game, input, dt.clamp(0.0, 0.05));
    render(game, w as usize, h as usize, &mut buf);
    if env.set_int_array_region(&pixels, 0, &buf).is_err() {
        return sys::JNI_FALSE;
    }
    sys::JNI_TRUE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square_level() -> Level {
        let sector = Sector {
            floor: 0.0,
            ceil: 128.0,
            floor_pic: String::new(),
            ceil_pic: String::new(),
            light: 255,
            edges: vec![
                (0.0, 0.0, 100.0, 0.0),
                (100.0, 0.0, 100.0, 100.0),
                (100.0, 100.0, 0.0, 100.0),
                (0.0, 100.0, 0.0, 0.0),
            ],
        };
        Level {
            sectors: vec![sector],
            sides: Vec::new(),
            segs: vec![
                Segment {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 100.0,
                    y2: 0.0,
                    front: None,
                    back: None,
                },
                Segment {
                    x1: 100.0,
                    y1: 0.0,
                    x2: 100.0,
                    y2: 100.0,
                    front: None,
                    back: None,
                },
                Segment {
                    x1: 100.0,
                    y1: 100.0,
                    x2: 0.0,
                    y2: 100.0,
                    front: None,
                    back: None,
                },
                Segment {
                    x1: 0.0,
                    y1: 100.0,
                    x2: 0.0,
                    y2: 0.0,
                    front: None,
                    back: None,
                },
            ],
            textures: HashMap::new(),
            flats: HashMap::new(),
            player_start: (50.0, 50.0, 0.0),
        }
    }

    #[test]
    fn cast_ray_hits_square_walls() {
        let l = square_level();
        let (t, u, _) = cast_ray(&l, 50.0, 50.0, 1.0, 0.0).expect("east hit");
        assert!((t - 50.0).abs() < 0.01, "t={t}");
        assert!((u - 0.5).abs() < 0.01, "u={u}");
        let (t, _, _) = cast_ray(&l, 50.0, 50.0, 0.0, 1.0).expect("north hit");
        assert!((t - 50.0).abs() < 0.01, "t={t}");
        let d = 1.0 / (2.0f32).sqrt();
        let (t, u, _) = cast_ray(&l, 50.0, 50.0, d, d).expect("diagonal hit");
        assert!((t - 70.71).abs() < 0.1, "t={t}");
        assert!((0.0..=1.0).contains(&u), "u={u}");
    }

    #[test]
    fn point_in_sector_finds_square() {
        let l = square_level();
        assert_eq!(point_in_sector(&l, 50.0, 50.0), Some(0));
        assert_eq!(point_in_sector(&l, 150.0, 50.0), None);
        assert_eq!(point_in_sector(&l, 50.0, -5.0), None);
    }

    #[test]
    fn one_sided_span_is_full_height() {
        let mut l = square_level();
        l.sides = vec![SideDef {
            tex_top: String::new(),
            tex_mid: "WALL".to_string(),
            tex_bot: String::new(),
            sector: 0,
        }];
        let seg = Segment {
            x1: 0.0,
            y1: 0.0,
            x2: 100.0,
            y2: 0.0,
            front: Some(0),
            back: None,
        };
        let spans = spans_for(&l, &seg, 50.0, -10.0);
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].bot, 0.0);
        assert_eq!(spans[0].top, 128.0);
        assert_eq!(spans[0].tex, "WALL");
    }

    #[test]
    fn real_wad_loads_and_renders_when_provided() {
        let Ok(path) = std::env::var("WT_DOOM_WAD") else {
            return;
        };
        let data = std::fs::read(&path).expect("read wad");
        let level = load_level(&data).expect("parse wad");
        assert!(!level.segs.is_empty(), "segments parsed");
        assert!(!level.sectors.is_empty(), "sectors parsed");
        assert!(!level.textures.is_empty(), "textures parsed");
        assert!(!level.flats.is_empty(), "flats parsed");
        let (x, y, angle) = level.player_start;
        let sector = point_in_sector(&level, x, y).expect("player start in a sector");
        let game = Game {
            level,
            x,
            y,
            angle,
            sector,
            fire: 0.0,
        };
        let mut px = vec![0i32; 480 * 360];
        render(&game, 480, 360, &mut px);
        let nonblack = px.iter().filter(|&&p| p != 0).count();
        assert!(nonblack > 10_000, "rendered pixels: {nonblack}");
        let distinct: std::collections::HashSet<&i32> = px.iter().collect();
        assert!(distinct.len() > 50, "distinct colors: {}", distinct.len());
    }
}
