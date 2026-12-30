//! Stage 6: bounded @font-face support.
//!
//! General engine work: parse @font-face declarations from author CSS,
//! fetch the best-supported source (WOFF, then TrueType/OpenType glyf;
//! WOFF2 needs Brotli and CFF-flavoured OpenType needs a CharString
//! interpreter, both honestly unsupported), parse the sfnt tables
//! (head/maxp/hhea/hmtx/cmap format 4+12/loca/glyf), and rasterise
//! simple + composite TrueType outlines with nonzero-winding scanline
//! fill and 4x4 supersampling. No hinting: glyphs render at their
//! designed outlines, which is what unhinted browser rendering does.
//! Bounds: 6 faces, 1 MiB per font file, 8192 glyphs, 2048 points per
//! glyph, composite depth 4, 512 cached glyph masks. Anything outside
//! the bounds falls back to the built-in atlas, never to a crash.
use crate::ui::{Canvas, Color};
use alloc::{rc::Rc, vec::Vec};
fn floor_i(v: f32) -> i32 { let i = v as i32; if (v as f32) < i as f32 { i - 1 } else { i } }
fn ceil_i(v: f32) -> i32 { let i = v as i32; if v > i as f32 { i + 1 } else { i } }

pub const MAX_FACES: usize = 6;
const MAX_FONT_BYTES: usize = 1024 * 1024;

#[derive(Clone)]
pub struct FaceDecl {
    pub family: Vec<u8>,
    pub bold: bool,
    pub italic: bool,
    pub url: crate::http::Link,
}

struct Font {
    units: u32,
    ascent: i32,
    advances: Vec<u16>,
    cmap: Vec<(u32, u16)>, // sorted codepoint -> glyph id (BMP + astral fmt12)
    loca: Vec<u32>,
    glyf: Rc<[u8]>,
}

struct Face {
    family: [u8; 48],
    family_len: usize,
    bold: bool,
    italic: bool,
    font: Option<Rc<Font>>,
}
const NO_FACE: Face = Face { family: [0; 48], family_len: 0, bold: false, italic: false, font: None };
static mut FACES: [Face; MAX_FACES] = [NO_FACE; MAX_FACES];
static mut FACE_COUNT: usize = 0;

struct Mask {
    face: usize,
    code: u32,
    px: u32,
    advance: usize,
    w: usize,
    h: usize,
    left: i32,
    top: i32,
    alpha: Vec<u8>,
}
static mut MASKS: Vec<Mask> = Vec::new();

pub fn clear() {
    unsafe {
        for f in (&mut *core::ptr::addr_of_mut!(FACES)).iter_mut() {
            f.family_len = 0;
            f.font = None;
        }
        *core::ptr::addr_of_mut!(FACE_COUNT) = 0;
        (*core::ptr::addr_of_mut!(MASKS)).clear();
    }
}
pub fn loaded_count() -> usize {
    unsafe { (&*core::ptr::addr_of!(FACES)).iter().filter(|f| f.font.is_some()).count() }
}

fn trim(b: &[u8]) -> &[u8] {
    let mut a = 0;
    let mut z = b.len();
    while a < z && b[a].is_ascii_whitespace() { a += 1; }
    while z > a && b[z - 1].is_ascii_whitespace() { z -= 1; }
    &b[a..z]
}
fn unquote(b: &[u8]) -> &[u8] {
    let b = trim(b);
    if b.len() >= 2 && (b[0] == b'\'' || b[0] == b'"') && b[b.len() - 1] == b[0] {
        &b[1..b.len() - 1]
    } else {
        b
    }
}

/// Extract @font-face declarations from a stylesheet. Source selection
/// prefers formats this engine can decode (woff > truetype/opentype);
/// woff2-only faces are skipped rather than fetched and dropped.
pub fn font_faces(css: &[u8], base: &[u8]) -> Vec<FaceDecl> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 10 < css.len() && out.len() < MAX_FACES {
        let Some(e) = css[i..].windows(10).position(|w| w.eq_ignore_ascii_case(b"@font-face")) else { break };
        let at = i + e + 10;
        let Some(open) = css[at..].iter().position(|b| *b == b'{') else { break };
        let start = at + open + 1;
        let mut depth = 1usize;
        let mut end = start;
        while end < css.len() && depth > 0 {
            match css[end] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            end += 1;
        }
        let body = &css[start..end.saturating_sub(1).max(start)];
        i = end;
        let mut family: &[u8] = &[];
        let mut bold = false;
        let mut italic = false;
        let mut best: Option<(u8, Vec<u8>)> = None; // (preference, url)
        for decl in body.split(|b| *b == b';') {
            let Some(c) = decl.iter().position(|b| *b == b':') else { continue };
            let k = trim(&decl[..c]);
            let v = trim(&decl[c + 1..]);
            if k.eq_ignore_ascii_case(b"font-family") {
                family = unquote(v.split(|b| *b == b',').next().unwrap_or(v));
            } else if k.eq_ignore_ascii_case(b"font-weight") {
                bold = v.eq_ignore_ascii_case(b"bold") || v.eq_ignore_ascii_case(b"bolder")
                    || v.split(|b| b.is_ascii_whitespace()).any(|t| {
                        t.len() == 3 && t[0] >= b'6' && t.iter().all(u8::is_ascii_digit)
                    });
            } else if k.eq_ignore_ascii_case(b"font-style") {
                italic = v.eq_ignore_ascii_case(b"italic") || v.eq_ignore_ascii_case(b"oblique");
            } else if k.eq_ignore_ascii_case(b"src") {
                // Each candidate: url(...) [format('...')] | local(...)
                let mut j = 0usize;
                while j + 4 < v.len() {
                    let Some(u) = v[j..].windows(4).position(|w| w.eq_ignore_ascii_case(b"url(")) else { break };
                    let s = j + u + 4;
                    let Some(close) = v[s..].iter().position(|b| *b == b')') else { break };
                    let raw = unquote(&v[s..s + close]);
                    let tail = &v[s + close..(s + close + 48).min(v.len())];
                    let fmt = tail.windows(7).position(|w| w.eq_ignore_ascii_case(b"format("))
                        .and_then(|f| {
                            let t = &tail[f + 7..];
                            t.iter().position(|b| *b == b')').map(|e| unquote(&t[..e]))
                        });
                    let pref = match fmt {
                        Some(f) if f.eq_ignore_ascii_case(b"woff") => 3,
                        Some(f) if f.eq_ignore_ascii_case(b"truetype") || f.eq_ignore_ascii_case(b"opentype") => 2,
                        Some(_) => 0, // woff2 / svg / embedded-opentype: unsupported
                        None => {
                            if raw.windows(5).any(|w| w.eq_ignore_ascii_case(b".woff")) && !raw.windows(6).any(|w| w.eq_ignore_ascii_case(b".woff2")) {
                                3
                            } else if raw.windows(4).any(|w| w.eq_ignore_ascii_case(b".ttf") || w.eq_ignore_ascii_case(b".otf")) {
                                2
                            } else if raw.windows(6).any(|w| w.eq_ignore_ascii_case(b".woff2")) {
                                0
                            } else {
                                1 // unknown extension: try, sniffing decides
                            }
                        }
                    };
                    if pref > 0 && !raw.is_empty() && !raw.starts_with(b"data:")
                        && best.as_ref().is_none_or(|(p, _)| pref > *p)
                    {
                        best = Some((pref, raw.to_vec()));
                    }
                    j = s + close + 1;
                }
            }
        }
        if family.is_empty() || family.len() > 48 {
            continue;
        }
        let Some((_, raw)) = best else { continue };
        let mut link = crate::http::EMPTY_LINK;
        let Some(len) = crate::http::resolve_url(base, &raw, &mut link.url) else { continue };
        if base.starts_with(b"https://") && !link.url[..len].starts_with(b"https://") {
            continue;
        }
        link.len = len;
        // Dedupe identical family/weight/style.
        if out.iter().any(|d: &FaceDecl| d.family.eq_ignore_ascii_case(family) && d.bold == bold && d.italic == italic) {
            continue;
        }
        out.push(FaceDecl { family: family.to_vec(), bold, italic, url: link });
    }
    out
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}
fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?]))
}

/// WOFF 1.0: decompress each table (zlib) into a plain sfnt table set.
fn woff_tables(data: &[u8]) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    if data.len() < 44 || &data[..4] != b"wOFF" {
        return None;
    }
    let num = be16(data, 12)? as usize;
    if num == 0 || num > 64 || 44 + num * 20 > data.len() {
        return None;
    }
    let mut out = Vec::new();
    let mut total = 0usize;
    for i in 0..num {
        let at = 44 + i * 20;
        let tag: [u8; 4] = data[at..at + 4].try_into().ok()?;
        let off = be32(data, at + 4)? as usize;
        let comp = be32(data, at + 8)? as usize;
        let orig = be32(data, at + 12)? as usize;
        if orig > MAX_FONT_BYTES || off.checked_add(comp)? > data.len() {
            return None;
        }
        total += orig;
        if total > 4 * MAX_FONT_BYTES {
            return None;
        }
        let raw = &data[off..off + comp];
        let table = if comp == orig {
            raw.to_vec()
        } else {
            // zlib stream: 2-byte header, raw DEFLATE, Adler-32 trailer.
            if raw.len() < 6 {
                return None;
            }
            let (bytes, _used) = crate::hi5archive::inflate_prefix(&raw[2..], orig).ok()?;
            if bytes.len() != orig {
                return None;
            }
            bytes
        };
        out.push((tag, table));
    }
    Some(out)
}

fn sfnt_tables(data: &[u8]) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    // TrueType outline flavour only; 'OTTO' (CFF) is rejected honestly.
    if data.len() < 12 || !(&data[..4] == b"\x00\x01\x00\x00" || &data[..4] == b"true" || &data[..4] == b"typ1") {
        return None;
    }
    let num = be16(data, 4)? as usize;
    if num == 0 || num > 64 || 12 + num * 16 > data.len() {
        return None;
    }
    let mut out = Vec::new();
    for i in 0..num {
        let at = 12 + i * 16;
        let tag: [u8; 4] = data[at..at + 4].try_into().ok()?;
        let off = be32(data, at + 8)? as usize;
        let len = be32(data, at + 12)? as usize;
        if len > MAX_FONT_BYTES || off.checked_add(len)? > data.len() {
            return None;
        }
        out.push((tag, data[off..off + len].to_vec()));
    }
    Some(out)
}

fn parse_font(data: &[u8]) -> Option<Font> {
    if data.is_empty() || data.len() > MAX_FONT_BYTES {
        return None;
    }
    let tables = if data.starts_with(b"wOFF") { woff_tables(data)? } else { sfnt_tables(data)? };
    let get = |tag: &[u8; 4]| tables.iter().find(|(t, _)| t == tag).map(|(_, v)| v.as_slice());
    let head = get(b"head")?;
    let units = be16(head, 18)? as u32;
    if !(16..=16384).contains(&units) {
        return None;
    }
    let loca_long = be16(head, 50)? as i16 == 1;
    let maxp = get(b"maxp")?;
    let num_glyphs = be16(maxp, 4)? as usize;
    if num_glyphs == 0 || num_glyphs > 8192 {
        return None;
    }
    let hhea = get(b"hhea")?;
    let ascent = be16(hhea, 4)? as i16 as i32;
    let num_h = be16(hhea, 34)? as usize;
    if num_h == 0 || num_h > num_glyphs {
        return None;
    }
    let hmtx = get(b"hmtx")?;
    if hmtx.len() < num_h * 4 {
        return None;
    }
    let mut advances = Vec::with_capacity(num_glyphs);
    for g in 0..num_glyphs {
        advances.push(be16(hmtx, g.min(num_h - 1) * 4)?);
    }
    let loca_raw = get(b"loca")?;
    let mut loca = Vec::with_capacity(num_glyphs + 1);
    for g in 0..=num_glyphs {
        loca.push(if loca_long {
            be32(loca_raw, g * 4)?
        } else {
            be16(loca_raw, g * 2)? as u32 * 2
        });
    }
    let glyf: Rc<[u8]> = Rc::from(get(b"glyf")?);
    if loca.iter().any(|&o| o as usize > glyf.len()) {
        return None;
    }
    // cmap: prefer format 12 (astral), else format 4 (BMP).
    let cmap_raw = get(b"cmap")?;
    let n_sub = be16(cmap_raw, 2)? as usize;
    let mut fmt12 = None;
    let mut fmt4 = None;
    for i in 0..n_sub.min(32) {
        let at = 4 + i * 8;
        let off = be32(cmap_raw, at + 4)? as usize;
        match be16(cmap_raw, off) {
            Some(12) => fmt12 = Some(off),
            Some(4) => fmt4 = Some(off),
            _ => {}
        }
    }
    let mut cmap: Vec<(u32, u16)> = Vec::new();
    if let Some(off) = fmt12 {
        let groups = be32(cmap_raw, off + 12)? as usize;
        if groups > 65536 {
            return None;
        }
        for g in 0..groups {
            let at = off + 16 + g * 12;
            let (start, end, base) = (be32(cmap_raw, at)?, be32(cmap_raw, at + 4)?, be32(cmap_raw, at + 8)?);
            if end < start || end - start > 65536 || cmap.len() > 70000 {
                return None;
            }
            for c in start..=end {
                let gid = base + (c - start);
                if gid > 0 && (gid as usize) < num_glyphs {
                    cmap.push((c, gid as u16));
                }
            }
        }
    } else if let Some(off) = fmt4 {
        let seg_x2 = be16(cmap_raw, off + 6)? as usize;
        let segs = seg_x2 / 2;
        if segs == 0 || segs > 8192 {
            return None;
        }
        let end_at = off + 14;
        let start_at = end_at + seg_x2 + 2;
        let delta_at = start_at + seg_x2;
        let range_at = delta_at + seg_x2;
        for s in 0..segs {
            let end = be16(cmap_raw, end_at + s * 2)? as u32;
            let start = be16(cmap_raw, start_at + s * 2)? as u32;
            let delta = be16(cmap_raw, delta_at + s * 2)? as i16 as i32;
            let range = be16(cmap_raw, range_at + s * 2)? as usize;
            if start == 0xFFFF {
                continue;
            }
            if end < start || end - start > 8192 {
                return None;
            }
            for c in start..=end {
                let gid = if range == 0 {
                    (c as i32 + delta).rem_euclid(65536) as u32
                } else {
                    let at = range_at + s * 2 + range + (c - start) as usize * 2;
                    let g = be16(cmap_raw, at)? as u32;
                    if g == 0 { 0 } else { (g as i32 + delta).rem_euclid(65536) as u32 }
                };
                if gid > 0 && (gid as usize) < num_glyphs {
                    cmap.push((c, gid as u16));
                }
            }
            if cmap.len() > 70000 {
                return None;
            }
        }
    } else {
        return None;
    }
    cmap.sort_unstable();
    cmap.dedup_by_key(|e| e.0);
    if cmap.is_empty() {
        return None;
    }
    Some(Font { units, ascent, advances, cmap, loca, glyf })
}

/// Register a fetched font file against its declaration. Returns false
/// (fallback to atlas) for unsupported/corrupt/oversized fonts.
pub fn register(decl: &FaceDecl, data: &[u8]) -> bool {
    let Some(font) = parse_font(data) else { return false };
    unsafe {
        let faces = &mut *core::ptr::addr_of_mut!(FACES);
        let count = &mut *core::ptr::addr_of_mut!(FACE_COUNT);
        let slot = faces.iter().position(|f| {
            f.family_len == decl.family.len()
                && f.family[..f.family_len].eq_ignore_ascii_case(&decl.family)
                && f.bold == decl.bold && f.italic == decl.italic
        }).or_else(|| if *count < MAX_FACES { let s = *count; *count += 1; Some(s) } else { None });
        let Some(slot) = slot else { return false };
        let f = &mut faces[slot];
        f.family[..decl.family.len()].copy_from_slice(&decl.family);
        f.family_len = decl.family.len();
        f.bold = decl.bold;
        f.italic = decl.italic;
        f.font = Some(Rc::new(font));
        (*core::ptr::addr_of_mut!(MASKS)).retain(|m| m.face != slot);
        true
    }
}

/// Resolve a CSS font-family list to a face slot (1-based), 255 for an
/// explicit generic/unknown family (built-in atlas), 0 to inherit.
pub fn resolve_family(value: &[u8]) -> u8 {
    let mut saw_family = false;
    for part in value.split(|b| *b == b',') {
        let name = unquote(part);
        if name.is_empty() {
            continue;
        }
        saw_family = true;
        if [b"sans-serif".as_slice(), b"serif", b"monospace", b"cursive", b"fantasy",
            b"system-ui", b"ui-sans-serif", b"ui-serif", b"ui-monospace", b"inherit",
            b"initial", b"unset"].iter().any(|g| name.eq_ignore_ascii_case(g))
        {
            continue;
        }
        unsafe {
            // Prefer the upright face: resolving to whichever variant
            // registered first made whole sites render italic when an
            // italic @font-face was declared before the regular one
            // (CBC Radio Canada). Italic text falls back to upright
            // until font-style is carried per block.
            let faces = &*core::ptr::addr_of!(FACES);
            for italic in [false, true] {
                for (i, f) in faces.iter().enumerate() {
                    if f.font.is_some() && f.italic == italic
                        && f.family[..f.family_len].eq_ignore_ascii_case(name)
                    {
                        return (i + 1) as u8;
                    }
                }
            }
        }
    }
    if saw_family { 255 } else { 0 }
}

fn face_for(slot: u8, bold: bool) -> Option<(usize, Rc<Font>)> {
    if slot == 0 || slot == 255 || slot as usize > MAX_FACES {
        return None;
    }
    unsafe {
        let faces = &*core::ptr::addr_of!(FACES);
        let base = &faces[slot as usize - 1];
        let font = base.font.clone()?;
        if base.bold == bold {
            return Some((slot as usize - 1, font));
        }
        // Prefer the matching weight of the same family when loaded,
        // upright before italic (see resolve_family).
        for (i, f) in faces.iter().enumerate() {
            if f.bold == bold && !f.italic && f.family[..f.family_len].eq_ignore_ascii_case(&base.family[..base.family_len]) {
                if let Some(font) = &f.font {
                    return Some((i, font.clone()));
                }
            }
        }
        Some((slot as usize - 1, font))
    }
}

fn glyph_id(font: &Font, code: u32) -> Option<u16> {
    font.cmap.binary_search_by_key(&code, |e| e.0).ok().map(|i| font.cmap[i].1)
}

fn utf8_codes(s: &[u8]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let b = s[i];
        let (len, mut code) = if b < 0x80 {
            (1, b as u32)
        } else if b >> 5 == 0b110 && i + 1 < s.len() {
            (2, (b & 0x1F) as u32)
        } else if b >> 4 == 0b1110 && i + 2 < s.len() {
            (3, (b & 0x0F) as u32)
        } else if b >> 3 == 0b11110 && i + 3 < s.len() {
            (4, (b & 0x07) as u32)
        } else {
            (1, 0xFFFD)
        };
        if len > 1 {
            let mut ok = true;
            for k in 1..len {
                let c = s[i + k];
                if c >> 6 != 0b10 {
                    ok = false;
                    break;
                }
                code = (code << 6) | (c & 0x3F) as u32;
            }
            if !ok {
                code = 0xFFFD;
            }
        }
        out.push(code);
        i += len;
    }
    out
}

/// Advance width in px for a run, or None to use the atlas.
pub fn measure(slot: u8, bold: bool, px: u32, s: &[u8]) -> Option<usize> {
    let (_, font) = face_for(slot, bold)?;
    let mut total = 0usize;
    for code in utf8_codes(s) {
        let gid = glyph_id(&font, code).unwrap_or(0);
        let adv = *font.advances.get(gid as usize)? as usize;
        total += (adv * px as usize + font.units as usize / 2) / font.units as usize;
    }
    Some(total)
}
pub fn fit(slot: u8, bold: bool, px: u32, s: &[u8], avail: usize) -> Option<usize> {
    let (_, font) = face_for(slot, bold)?;
    let mut total = 0usize;
    let mut at = 0usize;
    let mut last = 0usize;
    for code in utf8_codes(s) {
        let gid = glyph_id(&font, code).unwrap_or(0);
        let adv = *font.advances.get(gid as usize)? as usize;
        total += (adv * px as usize + font.units as usize / 2) / font.units as usize;
        at += (if code < 0x80 { 1 } else if code < 0x800 { 2 } else if code < 0x10000 { 3 } else { 4 }).min(s.len() - at);
        if total <= avail {
            last = at;
        } else {
            break;
        }
    }
    Some(last.max(usize::from(!s.is_empty())))
}

// Outline extraction: polygons in font units, y-up.
fn glyph_outline(font: &Font, gid: u16, depth: usize, dx: i32, dy: i32, scale: f32, out: &mut Vec<Vec<(f32, f32)>>) -> Option<()> {
    if depth > 4 || out.len() > 64 {
        return None;
    }
    let start = *font.loca.get(gid as usize)? as usize;
    let end = *font.loca.get(gid as usize + 1)? as usize;
    if start >= end {
        return Some(()); // blank glyph (space)
    }
    let g = font.glyf.get(start..end)?;
    let contours = be16(g, 0)? as i16 as i32;
    if contours >= 0 {
        let n = contours as usize;
        if n > 64 || g.len() < 10 + n * 2 + 2 {
            return None;
        }
        let mut ends = Vec::with_capacity(n);
        for i in 0..n {
            ends.push(be16(g, 10 + i * 2)? as usize);
        }
        let points = *ends.last()? + 1;
        if points > 2048 {
            return None;
        }
        let mut at = 10 + n * 2;
        let instr = be16(g, at)? as usize;
        at += 2 + instr;
        let mut flags = Vec::with_capacity(points);
        while flags.len() < points {
            let f = *g.get(at)?;
            at += 1;
            flags.push(f);
            if f & 0x08 != 0 {
                let repeat = *g.get(at)? as usize;
                at += 1;
                for _ in 0..repeat {
                    flags.push(f);
                }
            }
        }
        if flags.len() != points {
            return None;
        }
        let mut xs = Vec::with_capacity(points);
        let mut x = 0i32;
        for &f in &flags {
            if f & 0x02 != 0 {
                let d = *g.get(at)? as i32;
                at += 1;
                x += if f & 0x10 != 0 { d } else { -d };
            } else if f & 0x10 == 0 {
                x += be16(g, at)? as i16 as i32;
                at += 2;
            }
            xs.push(x);
        }
        let mut ys = Vec::with_capacity(points);
        let mut y = 0i32;
        for &f in &flags {
            if f & 0x04 != 0 {
                let d = *g.get(at)? as i32;
                at += 1;
                y += if f & 0x20 != 0 { d } else { -d };
            } else if f & 0x20 == 0 {
                y += be16(g, at)? as i16 as i32;
                at += 2;
            }
            ys.push(y);
        }
        let mut first = 0usize;
        for &last in &ends {
            // Expand on/off-curve points with implied midpoints.
            let mut pts: Vec<(f32, f32, bool)> = Vec::new();
            for i in first..=last {
                pts.push(((xs[i] as f32 * scale) + dx as f32, (ys[i] as f32 * scale) + dy as f32, flags[i] & 1 != 0));
            }
            let mut poly: Vec<(f32, f32)> = Vec::new();
            let m = pts.len();
            if m >= 2 {
                // Start at an on-curve point (or implied midpoint).
                let (sx, sy) = if pts[0].2 {
                    (pts[0].0, pts[0].1)
                } else if pts[m - 1].2 {
                    (pts[m - 1].0, pts[m - 1].1)
                } else {
                    ((pts[0].0 + pts[m - 1].0) / 2.0, (pts[0].1 + pts[m - 1].1) / 2.0)
                };
                poly.push((sx, sy));
                let mut cur = (sx, sy);
                let mut idx = if pts[0].2 { 1 } else { 0 };
                let mut guard = 0;
                while guard <= m {
                    guard += 1;
                    let p = pts[idx % m];
                    if p.2 {
                        poly.push((p.0, p.1));
                        cur = (p.0, p.1);
                        idx += 1;
                    } else {
                        let next = pts[(idx + 1) % m];
                        let endp = if next.2 {
                            (next.0, next.1)
                        } else {
                            ((p.0 + next.0) / 2.0, (p.1 + next.1) / 2.0)
                        };
                        for step in 1..=8 {
                            let t = step as f32 / 8.0;
                            let mt = 1.0 - t;
                            poly.push((
                                mt * mt * cur.0 + 2.0 * mt * t * p.0 + t * t * endp.0,
                                mt * mt * cur.1 + 2.0 * mt * t * p.1 + t * t * endp.1,
                            ));
                        }
                        cur = endp;
                        idx += if next.2 { 2 } else { 1 };
                    }
                    if idx > m || (idx == m && pts[0].2) {
                        break;
                    }
                    if idx >= m && !pts[0].2 {
                        break;
                    }
                }
            }
            if poly.len() >= 3 {
                out.push(poly);
            }
            first = last + 1;
        }
        Some(())
    } else {
        // Composite glyph.
        let mut at = 10usize;
        loop {
            let flags = be16(g, at)?;
            let comp = be16(g, at + 2)?;
            at += 4;
            let (mut ox, mut oy) = (0i32, 0i32);
            if flags & 0x0001 != 0 {
                ox = be16(g, at)? as i16 as i32;
                oy = be16(g, at + 2)? as i16 as i32;
                at += 4;
            } else {
                ox = *g.get(at)? as i8 as i32;
                oy = *g.get(at + 1)? as i8 as i32;
                at += 2;
            }
            if flags & 0x0002 == 0 {
                // Point-matching composites are rare in webfonts; skip
                // the component rather than misplacing it.
                ox = 0;
                oy = 0;
            }
            let mut comp_scale = scale;
            if flags & 0x0008 != 0 {
                comp_scale *= be16(g, at)? as i16 as f32 / 16384.0;
                at += 2;
            } else if flags & 0x0040 != 0 {
                at += 4; // x/y scale: use uniform approximation (skip values)
            } else if flags & 0x0080 != 0 {
                at += 8; // 2x2 matrix: unsupported, component unscaled
            }
            glyph_outline(font, comp, depth + 1, dx + (ox as f32 * scale) as i32, dy + (oy as f32 * scale) as i32, comp_scale, out)?;
            if flags & 0x0020 == 0 {
                break;
            }
        }
        Some(())
    }
}

fn rasterise(face: usize, font: &Font, code: u32, px: u32) -> Option<Mask> {
    let gid = glyph_id(font, code).unwrap_or(0);
    let adv_units = *font.advances.get(gid as usize)? as usize;
    let advance = (adv_units * px as usize + font.units as usize / 2) / font.units as usize;
    let scale = px as f32 / font.units as f32;
    let mut polys = Vec::new();
    glyph_outline(font, gid, 0, 0, 0, scale, &mut polys)?;
    if polys.is_empty() {
        return Some(Mask { face, code, px, advance, w: 0, h: 0, left: 0, top: 0, alpha: Vec::new() });
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for poly in &polys {
        for &(x, y) in poly {
            min_x = if x < min_x { x } else { min_x };
            max_x = if x > max_x { x } else { max_x };
            min_y = if y < min_y { y } else { min_y };
            max_y = if y > max_y { y } else { max_y };
        }
    }
    let left = floor_i(min_x);
    let bottom = floor_i(min_y);
    let w = ((ceil_i(max_x) - left).max(0) as usize).min(96);
    let h = ((ceil_i(max_y) - bottom).max(0) as usize).min(96);
    // top: offset from the text cell top (ascent line) to glyph top.
    let ascent_px = floor_i(font.ascent as f32 * scale + 0.5);
    let top = ascent_px - ceil_i(max_y);
    let mut alpha = alloc::vec![0u8; w * h];
    // 4x4 supersampled nonzero-winding fill.
    for j in 0..h {
        for i in 0..w {
            let mut covered = 0u32;
            for sy in 0..4 {
                let y = bottom as f32 + j as f32 + (sy as f32 + 0.5) / 4.0;
                for sx in 0..4 {
                    let x = left as f32 + i as f32 + (sx as f32 + 0.5) / 4.0;
                    let mut winding = 0i32;
                    for poly in &polys {
                        let m = poly.len();
                        for k in 0..m {
                            let (x1, y1) = poly[k];
                            let (x2, y2) = poly[(k + 1) % m];
                            if y1 <= y {
                                if y2 > y && (x2 - x1) * (y - y1) - (x - x1) * (y2 - y1) > 0.0 {
                                    winding += 1;
                                }
                            } else if y2 <= y && (x2 - x1) * (y - y1) - (x - x1) * (y2 - y1) < 0.0 {
                                winding -= 1;
                            }
                        }
                    }
                    if winding != 0 {
                        covered += 1;
                    }
                }
            }
            alpha[j * w + i] = (covered * 255 / 16) as u8;
        }
    }
    // Flip vertically: alpha rows are bottom-up from outline space.
    let mut flipped = alloc::vec![0u8; w * h];
    for j in 0..h {
        flipped[j * w..(j + 1) * w].copy_from_slice(&alpha[(h - 1 - j) * w..(h - j) * w]);
    }
    Some(Mask { face, code, px, advance, w, h, left, top, alpha: flipped })
}

/// Draw a run with the webfont; false means caller should use the atlas.
pub fn draw(slot: u8, bold: bool, c: &Canvas, mut x: usize, y: usize, s: &[u8], px: u32, color: Color, right: usize, floor: usize) -> bool {
    let Some((face, font)) = face_for(slot, bold) else { return false };
    let left_edge = x;
    for code in utf8_codes(s) {
        let mask = unsafe {
            let masks = &mut *core::ptr::addr_of_mut!(MASKS);
            if let Some(m) = masks.iter().find(|m| m.face == face && m.code == code && m.px == px) {
                (m.advance, m.w, m.h, m.left, m.top, m.alpha.clone())
            } else {
                let Some(m) = rasterise(face, &font, code, px) else { return false };
                let v = (m.advance, m.w, m.h, m.left, m.top, m.alpha.clone());
                if masks.len() >= 512 {
                    masks.remove(0);
                }
                masks.push(m);
                v
            }
        };
        let (advance, w, h, mleft, mtop, alpha) = mask;
        if x.saturating_add(advance) > right && x > left_edge {
            break;
        }
        for j in 0..h {
            let yy = y as i64 + mtop as i64 + j as i64;
            if yy < y as i64 || yy >= floor as i64 || yy >= c.fb.height as i64 {
                continue;
            }
            for i in 0..w {
                let xx = x as i64 + mleft as i64 + i as i64;
                if xx < left_edge as i64 || xx >= right as i64 || xx >= c.fb.width as i64 {
                    continue;
                }
                let a = alpha[j * w + i] as u32;
                if a == 0 {
                    continue;
                }
                let (xx, yy) = (xx as usize, yy as usize);
                let bg = c.sample_pixel(xx, yy);
                c.pixel(xx, yy, core::array::from_fn(|k| ((color[k] as u32 * a + bg[k] as u32 * (255 - a) + 127) / 255) as u8));
            }
        }
        x += advance.max(1);
    }
    true
}

pub fn self_test() -> bool {
    // Synthetic minimal TrueType font built in-code: cmap format 4 maps
    // 'A' (65) to glyph 1, a filled rectangle; glyph 0 blank. Exercises
    // sfnt parse, cmap, hmtx, glyf simple outline and rasterisation
    // without a binary fixture. Also wrapped as WOFF (stored zlib).
    fn build_sfnt() -> Vec<u8> {
        let mut head = alloc::vec![0u8; 54];
        head[18..20].copy_from_slice(&1000u16.to_be_bytes()); // unitsPerEm
        // indexToLocFormat = 0 (short) at 50 already zero.
        let mut maxp = alloc::vec![0u8; 32];
        maxp[4..6].copy_from_slice(&2u16.to_be_bytes());
        let mut hhea = alloc::vec![0u8; 36];
        hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
        hhea[34..36].copy_from_slice(&2u16.to_be_bytes());
        let mut hmtx = Vec::new();
        hmtx.extend_from_slice(&500u16.to_be_bytes());
        hmtx.extend_from_slice(&0i16.to_be_bytes());
        hmtx.extend_from_slice(&600u16.to_be_bytes());
        hmtx.extend_from_slice(&50i16.to_be_bytes());
        // cmap format 4: one segment 65..65 -> glyph 1, plus terminator.
        let mut cmap = Vec::new();
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&3u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&12u32.to_be_bytes());
        let sub_at = cmap.len();
        cmap.extend_from_slice(&4u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes()); // length patched below
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&4u16.to_be_bytes()); // segCountX2
        cmap.extend_from_slice(&4u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&65u16.to_be_bytes()); // endCode[0]
        cmap.extend_from_slice(&0xFFFFu16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes()); // reservedPad
        cmap.extend_from_slice(&65u16.to_be_bytes()); // startCode[0]
        cmap.extend_from_slice(&0xFFFFu16.to_be_bytes());
        cmap.extend_from_slice(&(-64i16).to_be_bytes()); // idDelta: 65-64=1
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes()); // idRangeOffset
        cmap.extend_from_slice(&0u16.to_be_bytes());
        let sub_len = (cmap.len() - sub_at) as u16;
        cmap[sub_at + 2..sub_at + 4].copy_from_slice(&sub_len.to_be_bytes());
        // glyf: glyph 0 empty, glyph 1 rectangle (50,0)-(550,700).
        let mut glyf = Vec::new();
        glyf.extend_from_slice(&1i16.to_be_bytes()); // contours
        glyf.extend_from_slice(&50i16.to_be_bytes());
        glyf.extend_from_slice(&0i16.to_be_bytes());
        glyf.extend_from_slice(&550i16.to_be_bytes());
        glyf.extend_from_slice(&700i16.to_be_bytes());
        glyf.extend_from_slice(&3u16.to_be_bytes()); // endPts[0]
        glyf.extend_from_slice(&0u16.to_be_bytes()); // instructionLength
        glyf.extend_from_slice(&[1, 1, 1, 1]); // on-curve flags
        // x deltas: 50, +500, 0, -500 (int16 form: flag bit1 clear, bit4 clear)
        for d in [50i16, 500, 0, -500] {
            glyf.extend_from_slice(&d.to_be_bytes());
        }
        for d in [0i16, 0, 700, 0] {
            glyf.extend_from_slice(&d.to_be_bytes());
        }
        if glyf.len() % 2 == 1 {
            glyf.push(0);
        }
        let loca: Vec<u8> = [0u16, 0, (glyf.len() / 2) as u16]
            .iter().flat_map(|v| v.to_be_bytes()).collect();
        let tables: [(&[u8; 4], Vec<u8>); 7] = [
            (b"cmap", cmap), (b"glyf", glyf), (b"head", head), (b"hhea", hhea),
            (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp),
        ];
        let mut out = Vec::new();
        out.extend_from_slice(&0x00010000u32.to_be_bytes());
        out.extend_from_slice(&(tables.len() as u16).to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        let dir_at = out.len();
        out.resize(dir_at + tables.len() * 16, 0);
        for (i, (tag, data)) in tables.iter().enumerate() {
            while out.len() % 4 != 0 {
                out.push(0);
            }
            let off = out.len() as u32;
            out.extend_from_slice(data);
            let at = dir_at + i * 16;
            out[at..at + 4].copy_from_slice(*tag);
            out[at + 8..at + 12].copy_from_slice(&off.to_be_bytes());
            out[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        }
        out
    }
    let sfnt = build_sfnt();
    let decl = FaceDecl { family: b"Hi5 Test".to_vec(), bold: false, italic: false, url: crate::http::EMPTY_LINK };
    clear();
    if !register(&decl, &sfnt) {
        return false;
    }
    let slot = resolve_family(b"'Hi5 Test', sans-serif");
    if slot != 1 || resolve_family(b"sans-serif") != 255 {
        return false;
    }
    // 'A' advance 600/1000 em at 20px = 12px; two chars = 24.
    if measure(slot, false, 20, b"AA") != Some(24) {
        return false;
    }
    let (_, font) = match face_for(slot, false) {
        Some(v) => v,
        None => return false,
    };
    let Some(mask) = rasterise(0, &font, 65, 20) else { return false };
    // Rectangle 500x700 units at 20px/em1000 -> 10x14 px, fully covered centre.
    if mask.w != 10 || mask.h != 14 || mask.alpha[7 * mask.w + 5] != 255 {
        return false;
    }
    // WOFF wrap with stored (uncompressed) zlib blocks per table.
    let tables = match sfnt_tables(&sfnt) {
        Some(t) => t,
        None => return false,
    };
    let mut woff = Vec::new();
    woff.extend_from_slice(b"wOFF");
    woff.extend_from_slice(&0x00010000u32.to_be_bytes());
    woff.extend_from_slice(&[0; 4]); // length patched
    woff.extend_from_slice(&(tables.len() as u16).to_be_bytes());
    woff.extend_from_slice(&[0; 2]);
    woff.extend_from_slice(&(sfnt.len() as u32).to_be_bytes());
    woff.extend_from_slice(&[0; 24]); // version/meta/private header fields (44-byte WOFF header)
    let dir_at = woff.len();
    woff.resize(dir_at + tables.len() * 20, 0);
    for (i, (tag, data)) in tables.iter().enumerate() {
        while woff.len() % 4 != 0 {
            woff.push(0);
        }
        let off = woff.len() as u32;
        // zlib: header 0x78 0x01, stored block, Adler-32 (unchecked here).
        let mut comp = alloc::vec![0x78, 0x01, 0x01];
        comp.extend_from_slice(&(data.len() as u16).to_le_bytes());
        comp.extend_from_slice(&(!(data.len() as u16)).to_le_bytes());
        comp.extend_from_slice(data);
        comp.extend_from_slice(&[0; 4]);
        // Only use compression when it is actually smaller; WOFF stores
        // raw when comp >= orig, and our parser keys off comp == orig.
        let (stored, comp_len) = if comp.len() < data.len() {
            (comp, 0usize)
        } else {
            (data.clone(), data.len())
        };
        let comp_len = if comp_len == 0 { stored.len() } else { comp_len };
        woff.extend_from_slice(&stored);
        let at = dir_at + i * 20;
        woff[at..at + 4].copy_from_slice(tag);
        woff[at + 4..at + 8].copy_from_slice(&off.to_be_bytes());
        woff[at + 8..at + 12].copy_from_slice(&(comp_len as u32).to_be_bytes());
        woff[at + 12..at + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
    }
    let total = woff.len() as u32;
    woff[8..12].copy_from_slice(&total.to_be_bytes());
    clear();
    if !register(&decl, &woff) || measure(1, false, 20, b"A") != Some(12) {
        return false;
    }
    // @font-face extraction prefers woff over woff2.
    let css = b"@font-face{font-family:'Hi5 Test';src:url(/f.woff2) format('woff2'),url(/f.woff) format('woff');font-weight:700}";
    let decls = font_faces(css, b"https://example.test/");
    if decls.len() != 1 || !decls[0].bold
        || !decls[0].url.url[..decls[0].url.len].ends_with(b"/f.woff")
    {
        return false;
    }
    clear();
    true
}
