use crate::ffi::{Document, VdColor, VdVec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub enum GlyphCmd {
    Line(f32, f32, f32, f32),
    Rect(f32, f32, f32, f32),
    Circle(f32, f32, f32),
}

#[derive(Clone, Debug)]
pub struct CodeFont {
    pub name: String,
    pub glyphs: HashMap<char, Vec<GlyphCmd>>,
}

#[derive(Clone)]
pub enum LoadedFont {
    Ttf {
        name: String,
        font: fontdue::Font,
    },
    Code(CodeFont),
}

impl LoadedFont {
    pub fn name(&self) -> &str {
        match self {
            LoadedFont::Ttf { name, .. } => name,
            LoadedFont::Code(cf) => &cf.name,
        }
    }
}

pub struct FontRegistry {
    pub fonts_dir: PathBuf,
    pub fonts: Vec<LoadedFont>,
}

impl FontRegistry {
    pub fn new(fonts_dir: PathBuf) -> Self {
        if !fonts_dir.exists() {
            let _ = std::fs::create_dir_all(&fonts_dir);
        }
        let sample_path = fonts_dir.join("cyber_tech.vdfont");
        if !sample_path.exists() {
            let _ = std::fs::write(&sample_path, DEFAULT_CODE_FONT);
        }

        let mut reg = Self {
            fonts_dir,
            fonts: Vec::new(),
        };
        reg.reload();
        reg
    }

    pub fn reload(&mut self) {
        self.fonts.clear();
        if let Ok(entries) = std::fs::read_dir(&self.fonts_dir) {
            let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for p in paths {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if ext == "ttf" || ext == "otf" {
                    let _ = self.import_ttf_file(&p);
                } else if ext == "vdfont" {
                    if let Ok(code) = std::fs::read_to_string(&p) {
                        if let Ok(cf) = parse_code_font(&code) {
                            self.fonts.push(LoadedFont::Code(cf));
                        }
                    }
                }
            }
        }
    }

    pub fn import_ttf_file(&mut self, path: &Path) -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Read failed: {}", e))?;
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
            .map_err(|e| format!("Invalid TTF/OTF: {}", e))?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("ImportedFont")
            .to_string();

        // Copy into ./fonts/ if imported from elsewhere
        let dest = self.fonts_dir.join(
            path.file_name()
                .unwrap_or_else(|| std::ffi::OsStr::new("imported.ttf")),
        );
        if path != dest && !dest.exists() {
            let _ = std::fs::copy(path, &dest);
        }

        self.fonts.push(LoadedFont::Ttf {
            name: name.clone(),
            font,
        });
        Ok(name)
    }

    pub fn save_and_register_code_font(&mut self, code: &str) -> Result<String, String> {
        let cf = parse_code_font(code)?;
        let fname = format!("{}.vdfont", cf.name.replace(' ', "_").to_lowercase());
        let path = self.fonts_dir.join(fname);
        std::fs::write(&path, code).map_err(|e| e.to_string())?;
        let name = cf.name.clone();
        if let Some(existing) = self
            .fonts
            .iter_mut()
            .find(|f| f.name().eq_ignore_ascii_case(&name))
        {
            *existing = LoadedFont::Code(cf);
        } else {
            self.fonts.push(LoadedFont::Code(cf));
        }
        Ok(name)
    }

    /// Stamps a text string using the selected CodeFont or TTF font into the vector document
    pub fn stamp_text_as_vectors(
        &self,
        doc: &mut Document,
        font_idx: usize,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color: VdColor,
    ) -> usize {
        let Some(font) = self.fonts.get(font_idx) else {
            return 0;
        };
        let mut created = 0;
        let mut cursor_x = x;
        let scale = font_size / 10.0;

        match font {
            LoadedFont::Code(cf) => {
                doc.push_undo();
                for ch in text.chars() {
                    if ch == ' ' {
                        cursor_x += font_size * 0.65;
                        continue;
                    }
                    let lookup = cf
                        .glyphs
                        .get(&ch)
                        .or_else(|| cf.glyphs.get(&ch.to_ascii_uppercase()));
                    if let Some(cmds) = lookup {
                        for cmd in cmds {
                            match *cmd {
                                GlyphCmd::Line(x0, y0, x1, y1) => {
                                    let pts = [
                                        VdVec2 {
                                            x: cursor_x + x0 * scale,
                                            y: y + y0 * scale,
                                        },
                                        VdVec2 {
                                            x: cursor_x + x1 * scale,
                                            y: y + y1 * scale,
                                        },
                                    ];
                                    if doc.add_path(&pts, false, VdColor::rgba(0, 0, 0, 0), color, (font_size * 0.1).max(1.5)) > 0 {
                                        created += 1;
                                    }
                                }
                                GlyphCmd::Rect(rx, ry, rw, rh) => {
                                    let pts = [
                                        VdVec2 { x: cursor_x + rx * scale, y: y + ry * scale },
                                        VdVec2 { x: cursor_x + (rx + rw) * scale, y: y + ry * scale },
                                        VdVec2 { x: cursor_x + (rx + rw) * scale, y: y + (ry + rh) * scale },
                                        VdVec2 { x: cursor_x + rx * scale, y: y + (ry + rh) * scale },
                                    ];
                                    if doc.add_path(&pts, true, VdColor::rgba(0, 0, 0, 0), color, (font_size * 0.1).max(1.5)) > 0 {
                                        created += 1;
                                    }
                                }
                                GlyphCmd::Circle(cx, cy, r) => {
                                    let mut pts = Vec::with_capacity(24);
                                    for i in 0..24 {
                                        let a = (i as f32 / 24.0) * std::f32::consts::TAU;
                                        pts.push(VdVec2 {
                                            x: cursor_x + (cx + a.cos() * r) * scale,
                                            y: y + (cy + a.sin() * r) * scale,
                                        });
                                    }
                                    if doc.add_path(&pts, true, VdColor::rgba(0, 0, 0, 0), color, (font_size * 0.1).max(1.5)) > 0 {
                                        created += 1;
                                    }
                                }
                            }
                        }
                    }
                    cursor_x += font_size * 1.15;
                }
            }
            LoadedFont::Ttf { font: ttf, .. } => {
                // Rasterize TTF glyphs into crisp vector pixel-contour blocks or bitmap-traced rects
                doc.push_undo();
                for ch in text.chars() {
                    let (metrics, bitmap) = ttf.rasterize(ch, font_size);
                    if metrics.width > 0 && metrics.height > 0 {
                        // Group horizontal runs per scanline into clean vector rectangles
                        let gy_base = y + font_size - metrics.height as f32 - metrics.ymin as f32;
                        for row in 0..metrics.height {
                            let mut col = 0;
                            while col < metrics.width {
                                if bitmap[row * metrics.width + col] >= 128 {
                                    let start = col;
                                    while col < metrics.width && bitmap[row * metrics.width + col] >= 128 {
                                        col += 1;
                                    }
                                    let rx = cursor_x + metrics.xmin as f32 + start as f32;
                                    let ry = gy_base + row as f32;
                                    let rw = (col - start) as f32;
                                    let pts = [
                                        VdVec2 { x: rx, y: ry },
                                        VdVec2 { x: rx + rw, y: ry },
                                        VdVec2 { x: rx + rw, y: ry + 1.0 },
                                        VdVec2 { x: rx, y: ry + 1.0 },
                                    ];
                                    if doc.add_path(&pts, true, color, VdColor::rgba(0, 0, 0, 0), 0.0) > 0 {
                                        created += 1;
                                    }
                                } else {
                                    col += 1;
                                }
                            }
                        }
                    }
                    cursor_x += metrics.advance_width;
                }
            }
        }

        created
    }
}

pub fn parse_code_font(code: &str) -> Result<CodeFont, String> {
    let mut name = "CustomFont".to_string();
    let mut glyphs: HashMap<char, Vec<GlyphCmd>> = HashMap::new();
    let mut current_char: Option<char> = None;
    let mut current_cmds: Vec<GlyphCmd> = Vec::new();

    for raw_line in code.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("font ") {
            name = rest.trim().trim_matches('"').to_string();
            continue;
        }
        if line.starts_with("glyph ") {
            let q1 = line.find('\'').ok_or("Expected 'c' in glyph")?;
            let q2 = line[q1 + 1..].find('\'').ok_or("Expected closing '")?;
            let ch = line[q1 + 1..q1 + 1 + q2]
                .chars()
                .next()
                .ok_or("Empty glyph char")?;
            current_char = Some(ch);
            current_cmds.clear();
            continue;
        }
        if line == "}" {
            if let Some(ch) = current_char.take() {
                glyphs.insert(ch, std::mem::take(&mut current_cmds));
            }
            continue;
        }
        if current_char.is_some() {
            let clean = line.trim_end_matches(';').trim();
            if let Some(args_str) = clean.strip_prefix("line(").and_then(|s| s.strip_suffix(')')) {
                let nums = parse_f32_list(args_str)?;
                if nums.len() != 4 {
                    return Err("line() expects 4 args".to_string());
                }
                current_cmds.push(GlyphCmd::Line(nums[0], nums[1], nums[2], nums[3]));
            } else if let Some(args_str) = clean.strip_prefix("rect(").and_then(|s| s.strip_suffix(')')) {
                let nums = parse_f32_list(args_str)?;
                if nums.len() != 4 {
                    return Err("rect() expects 4 args".to_string());
                }
                current_cmds.push(GlyphCmd::Rect(nums[0], nums[1], nums[2], nums[3]));
            } else if let Some(args_str) = clean.strip_prefix("circle(").and_then(|s| s.strip_suffix(')')) {
                let nums = parse_f32_list(args_str)?;
                if nums.len() != 3 {
                    return Err("circle() expects 3 args".to_string());
                }
                current_cmds.push(GlyphCmd::Circle(nums[0], nums[1], nums[2]));
            } else {
                return Err(format!("Unknown glyph command: {}", clean));
            }
        }
    }

    Ok(CodeFont { name, glyphs })
}

fn parse_f32_list(s: &str) -> Result<Vec<f32>, String> {
    s.split(',')
        .map(|p| {
            p.trim()
                .parse::<f32>()
                .map_err(|_| format!("Invalid number: {}", p))
        })
        .collect()
}

pub fn rgb_to_cmyk(r: u8, g: u8, b: u8) -> [f32; 4] {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let k = 1.0 - rf.max(gf).max(bf);
    if (1.0 - k) < 1e-5 {
        return [0.0, 0.0, 0.0, 100.0];
    }
    let c = ((1.0 - rf - k) / (1.0 - k)) * 100.0;
    let m = ((1.0 - gf - k) / (1.0 - k)) * 100.0;
    let y = ((1.0 - bf - k) / (1.0 - k)) * 100.0;
    [c, m, y, k * 100.0]
}

pub fn cmyk_to_rgb(c: f32, m: f32, y: f32, k: f32) -> (u8, u8, u8) {
    let cf = (c / 100.0).clamp(0.0, 1.0);
    let mf = (m / 100.0).clamp(0.0, 1.0);
    let yf = (y / 100.0).clamp(0.0, 1.0);
    let kf = (k / 100.0).clamp(0.0, 1.0);
    let r = (255.0 * (1.0 - cf) * (1.0 - kf)).round() as u8;
    let g = (255.0 * (1.0 - mf) * (1.0 - kf)).round() as u8;
    let b = (255.0 * (1.0 - yf) * (1.0 - kf)).round() as u8;
    (r, g, b)
}

pub const DEFAULT_CODE_FONT: &str = r#"// VectorDraw Custom Font (Rust-like DSL)
font "CyberTech"

glyph 'A' {
    line(0, 10, 4.5, 0);
    line(4.5, 0, 9, 10);
    line(1.8, 6.5, 7.2, 6.5);
}
glyph 'B' {
    rect(0, 0, 8, 10);
    line(0, 5, 8, 5);
}
glyph 'C' {
    line(8, 0, 0, 0);
    line(0, 0, 0, 10);
    line(0, 10, 8, 10);
}
glyph 'D' {
    line(0, 0, 0, 10);
    line(0, 0, 6, 0);
    line(6, 0, 8, 3);
    line(8, 3, 8, 7);
    line(8, 7, 6, 10);
    line(6, 10, 0, 10);
}
glyph 'E' {
    line(8, 0, 0, 0);
    line(0, 0, 0, 10);
    line(0, 5, 6, 5);
    line(0, 10, 8, 10);
}
glyph 'O' {
    circle(4.5, 5, 4.5);
}
glyph 'R' {
    line(0, 0, 0, 10);
    rect(0, 0, 7, 5);
    line(3.5, 5, 8, 10);
}
glyph 'S' {
    line(8, 0, 0, 0);
    line(0, 0, 0, 5);
    line(0, 5, 8, 5);
    line(8, 5, 8, 10);
    line(8, 10, 0, 10);
}
glyph 'T' {
    line(0, 0, 9, 0);
    line(4.5, 0, 4.5, 10);
}
glyph 'V' {
    line(0, 0, 4.5, 10);
    line(4.5, 10, 9, 0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cmyk_roundtrip_and_code_font() {
        let cmyk = rgb_to_cmyk(0, 174, 239);
        let (r, g, b) = cmyk_to_rgb(cmyk[0], cmyk[1], cmyk[2], cmyk[3]);
        assert!((r as i32 - 0).abs() <= 1);
        assert!((g as i32 - 174).abs() <= 1);
        assert!((b as i32 - 239).abs() <= 1);

        let cf = parse_code_font(DEFAULT_CODE_FONT).unwrap();
        assert_eq!(cf.name, "CyberTech");
        assert!(cf.glyphs.contains_key(&'A'));
        assert!(cf.glyphs.contains_key(&'O'));
    }
}
