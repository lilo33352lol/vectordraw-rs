use crate::ffi::{Document, FillKind, ShapeKind, VdColor, VdShapeInfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct PluginEntry {
    pub name: String,
    #[allow(dead_code)]
    pub path: PathBuf,
    pub code: String,
}

pub fn ensure_plugins_dir_and_samples(dir: &Path) -> Vec<PluginEntry> {
    if !dir.exists() {
        let _ = std::fs::create_dir_all(dir);
    }

    let samples: [(&str, &str); 3] = [
        (
            "spiral_stars.vdmod",
            "// Spiral Galaxy of Stars\n\
             cx = page_w * 0.5\n\
             cy = page_h * 0.5\n\
             for i in 0..24\n\
               ang = i * 0.45\n\
               rad = 25 + i * 11\n\
               x = cx + cos(ang) * rad - 18\n\
               y = cy + sin(ang) * rad - 18\n\
               r = 255 - i * 6\n\
               g = 120 + i * 5\n\
               b = 60 + i * 7\n\
               add_star(x, y, 36, 36, 5, 0.45, r, g, b, 230)\n\
             end\n",
        ),
        (
            "neon_frame.vdmod",
            "// Neon Gradient Frame + Title\n\
             add_rect_grad(40, 40, page_w - 80, page_h - 80, 20, 20, 40, 10, 80, 130, 45)\n\
             add_text(70, 70, 36, \"MODDED VECTORDRAW\", 0, 255, 220)\n",
        ),
        (
            "radial_rings.vdmod",
            "// Concentric Vector Rings\n\
             cx = page_w * 0.5\n\
             cy = page_h * 0.5\n\
             for i in 0..6\n\
               sz = 420 - i * 60\n\
               x = cx - sz * 0.5\n\
               y = cy - sz * 0.5\n\
               c = 50 + i * 32\n\
               add_ellipse(x, y, sz, sz, c, 140, 255, 180)\n\
             end\n",
        ),
    ];

    if let Ok(entries) = std::fs::read_dir(dir) {
        if entries.count() == 0 {
            for (fname, content) in &samples {
                let _ = std::fs::write(dir.join(fname), content);
            }
        }
    }

    load_plugins(dir)
}

pub fn load_plugins(dir: &Path) -> Vec<PluginEntry> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("vdmod") {
                if let Ok(code) = std::fs::read_to_string(&p) {
                    let name = p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("plugin")
                        .to_string();
                    out.push(PluginEntry { name, path: p, code });
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub fn execute_plugin_script(
    doc: &mut Document,
    selected_ids: &mut Vec<u64>,
    code: &str,
) -> Result<usize, String> {
    let (pw, ph) = doc.page_size();
    let mut vars: HashMap<String, f32> = HashMap::new();
    vars.insert("page_w".to_string(), pw);
    vars.insert("page_h".to_string(), ph);
    vars.insert("pi".to_string(), std::f32::consts::PI);
    vars.insert("sel_count".to_string(), selected_ids.len() as f32);

    let lines: Vec<&str> = code.lines().collect();
    doc.push_undo();
    let created = exec_block(doc, selected_ids, &lines, &mut vars)?;
    Ok(created)
}

fn exec_block(
    doc: &mut Document,
    selected_ids: &mut Vec<u64>,
    lines: &[&str],
    vars: &mut HashMap<String, f32>,
) -> Result<usize, String> {
    let mut created = 0usize;
    let mut idx = 0usize;

    while idx < lines.len() {
        let line = lines[idx].trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('#') {
            idx += 1;
            continue;
        }

        if line.starts_with("for ") {
            // Syntax: for var in start..end
            let rest = line.strip_prefix("for ").unwrap().trim();
            let parts: Vec<&str> = rest.split(" in ").collect();
            if parts.len() != 2 {
                return Err(format!("Invalid for-loop syntax: {}", line));
            }
            let var_name = parts[0].trim().to_string();
            let range_parts: Vec<&str> = parts[1].trim().split("..").collect();
            if range_parts.len() != 2 {
                return Err(format!("Invalid range in for-loop: {}", line));
            }
            let start = eval_expr(range_parts[0], vars)? as i32;
            let end = eval_expr(range_parts[1], vars)? as i32;

            // Find matching 'end'
            let mut depth = 1;
            let mut end_idx = idx + 1;
            while end_idx < lines.len() {
                let l = lines[end_idx].trim();
                if l.starts_with("for ") {
                    depth += 1;
                } else if l == "end" {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                end_idx += 1;
            }
            if depth != 0 {
                return Err("Missing 'end' for loop".to_string());
            }

            let body = &lines[idx + 1..end_idx];
            let iters = (end - start).clamp(0, 500);
            for v in start..(start + iters) {
                vars.insert(var_name.clone(), v as f32);
                created += exec_block(doc, selected_ids, body, vars)?;
            }
            idx = end_idx + 1;
            continue;
        }

        if line == "end" {
            idx += 1;
            continue;
        }

        // Function call vs assignment
        if let Some(paren_pos) = line.find('(') {
            let eq_pos = line.find('=');
            if eq_pos.map_or(true, |ep| paren_pos < ep) {
                created += exec_call(doc, selected_ids, line, vars)?;
                idx += 1;
                continue;
            }
        }

        if let Some(eq_pos) = line.find('=') {
            let name = line[..eq_pos].trim().to_string();
            let expr = line[eq_pos + 1..].trim();
            let val = eval_expr(expr, vars)?;
            vars.insert(name, val);
            idx += 1;
            continue;
        }

        return Err(format!("Unrecognized statement: {}", line));
    }

    Ok(created)
}

fn split_args(s: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut depth = 0i32;
    for ch in s.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            '(' if !in_quotes => {
                depth += 1;
                cur.push(ch);
            }
            ')' if !in_quotes => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if !in_quotes && depth == 0 => {
                args.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        args.push(cur.trim().to_string());
    }
    args
}

fn exec_call(
    doc: &mut Document,
    selected_ids: &mut Vec<u64>,
    line: &str,
    vars: &HashMap<String, f32>,
) -> Result<usize, String> {
    let open = line.find('(').ok_or("Missing '('")?;
    let close = line.rfind(')').ok_or("Missing ')'")?;
    let fn_name = line[..open].trim();
    let args = split_args(&line[open + 1..close]);

    let arg_f = |i: usize| -> Result<f32, String> {
        let s = args.get(i).ok_or_else(|| format!("Missing arg {} in {}", i, fn_name))?;
        eval_expr(s, vars)
    };
    let arg_u8 = |i: usize| -> Result<u8, String> { Ok(arg_f(i)?.clamp(0.0, 255.0) as u8) };

    match fn_name {
        "add_rect" => {
            let info = VdShapeInfo {
                kind: ShapeKind::Rect as i32,
                x: arg_f(0)?,
                y: arg_f(1)?,
                width: arg_f(2)?,
                height: arg_f(3)?,
                fill: VdColor::rgba(arg_u8(4)?, arg_u8(5)?, arg_u8(6)?, arg_u8(7).unwrap_or(255)),
                ..Default::default()
            };
            let id = doc.add_shape(&info);
            if id > 0 { selected_ids.push(id); }
            Ok(1)
        }
        "add_rect_grad" => {
            let info = VdShapeInfo {
                kind: ShapeKind::Rect as i32,
                x: arg_f(0)?,
                y: arg_f(1)?,
                width: arg_f(2)?,
                height: arg_f(3)?,
                fill_kind: FillKind::LinearGradient as i32,
                fill: VdColor::rgba(arg_u8(4)?, arg_u8(5)?, arg_u8(6)?, 255),
                fill_secondary: VdColor::rgba(arg_u8(7)?, arg_u8(8)?, arg_u8(9)?, 255),
                gradient_angle_deg: arg_f(10).unwrap_or(0.0),
                ..Default::default()
            };
            let id = doc.add_shape(&info);
            if id > 0 { selected_ids.push(id); }
            Ok(1)
        }
        "add_ellipse" => {
            let info = VdShapeInfo {
                kind: ShapeKind::Ellipse as i32,
                x: arg_f(0)?,
                y: arg_f(1)?,
                width: arg_f(2)?,
                height: arg_f(3)?,
                fill: VdColor::rgba(arg_u8(4)?, arg_u8(5)?, arg_u8(6)?, arg_u8(7).unwrap_or(255)),
                ..Default::default()
            };
            let id = doc.add_shape(&info);
            if id > 0 { selected_ids.push(id); }
            Ok(1)
        }
        "add_star" => {
            let info = VdShapeInfo {
                kind: ShapeKind::Star as i32,
                x: arg_f(0)?,
                y: arg_f(1)?,
                width: arg_f(2)?,
                height: arg_f(3)?,
                points_count: arg_f(4)?.clamp(3.0, 32.0) as i32,
                inner_ratio: arg_f(5)?.clamp(0.1, 0.95),
                fill: VdColor::rgba(arg_u8(6)?, arg_u8(7)?, arg_u8(8)?, arg_u8(9).unwrap_or(255)),
                ..Default::default()
            };
            let id = doc.add_shape(&info);
            if id > 0 { selected_ids.push(id); }
            Ok(1)
        }
        "add_line" => {
            let x0 = arg_f(0)?;
            let y0 = arg_f(1)?;
            let x1 = arg_f(2)?;
            let y1 = arg_f(3)?;
            let info = VdShapeInfo {
                kind: ShapeKind::Line as i32,
                x: x0,
                y: y0,
                width: x1 - x0,
                height: y1 - y0,
                fill: VdColor::rgba(0, 0, 0, 0),
                stroke: VdColor::rgba(arg_u8(4)?, arg_u8(5)?, arg_u8(6)?, 255),
                stroke_width: arg_f(7).unwrap_or(2.0),
                ..Default::default()
            };
            let id = doc.add_shape(&info);
            if id > 0 { selected_ids.push(id); }
            Ok(1)
        }
        "add_text" => {
            let x = arg_f(0)?;
            let y = arg_f(1)?;
            let size = arg_f(2)?;
            let raw_txt = args.get(3).ok_or("Missing text arg")?.trim();
            let txt = raw_txt.trim_matches('"');
            let mut info = VdShapeInfo {
                kind: ShapeKind::Text as i32,
                x,
                y,
                width: (txt.len() as f32) * size * 0.85,
                height: size * 1.2,
                font_size: size,
                fill: VdColor::rgba(arg_u8(4)?, arg_u8(5)?, arg_u8(6)?, 255),
                ..Default::default()
            };
            info.set_name("Mod Text");
            info.set_text(txt);
            let id = doc.add_shape(&info);
            if id > 0 { selected_ids.push(id); }
            Ok(1)
        }
        "rotate_selected" => {
            let deg = arg_f(0)?;
            for &id in selected_ids.iter() {
                if let Some(mut s) = doc.get_shape(id) {
                    s.rotation_deg += deg;
                    doc.update_shape(&s);
                }
            }
            Ok(0)
        }
        _ => Err(format!("Unknown plugin function: {}", fn_name)),
    }
}

// Simple recursive-descent expression evaluator (+, -, *, /, sin, cos, abs, sqrt)
fn eval_expr(input: &str, vars: &HashMap<String, f32>) -> Result<f32, String> {
    let tokens = tokenize(input)?;
    let mut pos = 0usize;
    let val = parse_add_sub(&tokens, &mut pos, vars)?;
    if pos != tokens.len() {
        return Err(format!("Unexpected token in expression: {}", input));
    }
    Ok(val)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f32),
    Ident(String),
    Plus,
    Minus,
    Mul,
    Div,
    LParen,
    RParen,
}

fn tokenize(s: &str) -> Result<Vec<Tok>, String> {
    let mut toks = Vec::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num: f32 = chars[start..i]
                .iter()
                .collect::<String>()
                .parse()
                .map_err(|_| "Invalid number".to_string())?;
            toks.push(Tok::Num(num));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let id: String = chars[start..i].iter().collect();
            toks.push(Tok::Ident(id));
        } else {
            match c {
                '+' => toks.push(Tok::Plus),
                '-' => toks.push(Tok::Minus),
                '*' => toks.push(Tok::Mul),
                '/' => toks.push(Tok::Div),
                '(' => toks.push(Tok::LParen),
                ')' => toks.push(Tok::RParen),
                _ => return Err(format!("Unexpected character '{}'", c)),
            }
            i += 1;
        }
    }
    Ok(toks)
}

fn parse_add_sub(toks: &[Tok], pos: &mut usize, vars: &HashMap<String, f32>) -> Result<f32, String> {
    let mut lhs = parse_mul_div(toks, pos, vars)?;
    while *pos < toks.len() {
        match toks[*pos] {
            Tok::Plus => {
                *pos += 1;
                lhs += parse_mul_div(toks, pos, vars)?;
            }
            Tok::Minus => {
                *pos += 1;
                lhs -= parse_mul_div(toks, pos, vars)?;
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_mul_div(toks: &[Tok], pos: &mut usize, vars: &HashMap<String, f32>) -> Result<f32, String> {
    let mut lhs = parse_unary(toks, pos, vars)?;
    while *pos < toks.len() {
        match toks[*pos] {
            Tok::Mul => {
                *pos += 1;
                lhs *= parse_unary(toks, pos, vars)?;
            }
            Tok::Div => {
                *pos += 1;
                let rhs = parse_unary(toks, pos, vars)?;
                lhs = if rhs.abs() < 1e-6 { 0.0 } else { lhs / rhs };
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_unary(toks: &[Tok], pos: &mut usize, vars: &HashMap<String, f32>) -> Result<f32, String> {
    if *pos < toks.len() && toks[*pos] == Tok::Minus {
        *pos += 1;
        return Ok(-parse_primary(toks, pos, vars)?);
    }
    parse_primary(toks, pos, vars)
}

fn parse_primary(toks: &[Tok], pos: &mut usize, vars: &HashMap<String, f32>) -> Result<f32, String> {
    if *pos >= toks.len() {
        return Err("Unexpected end of expression".to_string());
    }
    match &toks[*pos] {
        Tok::Num(n) => {
            *pos += 1;
            Ok(*n)
        }
        Tok::LParen => {
            *pos += 1;
            let v = parse_add_sub(toks, pos, vars)?;
            if *pos >= toks.len() || toks[*pos] != Tok::RParen {
                return Err("Missing ')'".to_string());
            }
            *pos += 1;
            Ok(v)
        }
        Tok::Ident(name) => {
            let id = name.clone();
            *pos += 1;
            if *pos < toks.len() && toks[*pos] == Tok::LParen {
                *pos += 1;
                let arg = parse_add_sub(toks, pos, vars)?;
                if *pos >= toks.len() || toks[*pos] != Tok::RParen {
                    return Err("Missing ')' in function call".to_string());
                }
                *pos += 1;
                match id.as_str() {
                    "sin" => Ok(arg.sin()),
                    "cos" => Ok(arg.cos()),
                    "abs" => Ok(arg.abs()),
                    "sqrt" => Ok(arg.max(0.0).sqrt()),
                    _ => Err(format!("Unknown math fn: {}", id)),
                }
            } else {
                vars.get(&id)
                    .copied()
                    .ok_or_else(|| format!("Unknown variable: {}", id))
            }
        }
        _ => Err("Invalid expression".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plugin_script_execution() {
        let mut doc = Document::new(800.0, 600.0);
        let mut sel = Vec::new();
        let script = r#"
            cx = page_w * 0.5
            for i in 0..5
              add_star(cx + i * 20, 100, 30, 30, 5, 0.45, 255, 200, 50, 255)
            end
            add_text(50, 50, 24, "MOD TEST", 255, 255, 255)
        "#;
        let count = execute_plugin_script(&mut doc, &mut sel, script).unwrap();
        assert_eq!(count, 6);
        assert_eq!(doc.shapes().len(), 6);
    }
}
