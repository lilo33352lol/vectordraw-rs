use crate::ffi::{Document, FillKind, ShapeKind, VdColor, VdShapeInfo, VdVec2};
use crate::fonts::rgb_to_cmyk;
use std::fmt::Write as _;

/// Exports the document as a real vector PDF 1.4 file.
/// Supports both RGB (`rg`/`RG`) and CMYK (`k`/`K`) print color modes.
pub fn export_pdf(doc: &Document, use_cmyk: bool) -> Vec<u8> {
    let (pw, ph) = doc.page_size();
    let mut stream = String::new();

    let color_op = |c: VdColor, stroke: bool| -> String {
        if use_cmyk {
            let [cy, mg, yl, bk] = rgb_to_cmyk(c.r, c.g, c.b);
            let op = if stroke { "K" } else { "k" };
            format!("{:.3} {:.3} {:.3} {:.3} {}", cy / 100.0, mg / 100.0, yl / 100.0, bk / 100.0, op)
        } else {
            let op = if stroke { "RG" } else { "rg" };
            format!(
                "{:.3} {:.3} {:.3} {}",
                c.r as f32 / 255.0,
                c.g as f32 / 255.0,
                c.b as f32 / 255.0,
                op
            )
        }
    };

    for s in doc.shapes() {
        if s.visible == 0 {
            continue;
        }
        let has_fill = s.fill.a > 0 || s.fill_kind != FillKind::Solid as i32;
        let has_stroke = s.stroke.a > 0 && s.stroke_width > 0.0;
        if !has_fill && !has_stroke && s.kind != ShapeKind::Text as i32 {
            continue;
        }

        let _ = writeln!(stream, "q");
        if has_fill {
            let _ = writeln!(stream, "{}", color_op(s.fill, false));
        }
        if has_stroke {
            let _ = writeln!(stream, "{}", color_op(s.stroke, true));
            let _ = writeln!(stream, "{:.2} w", s.stroke_width.max(0.2));
        }

        let paint_op = match (has_fill, has_stroke) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };

        if s.kind == ShapeKind::Text as i32 {
            let _ = writeln!(stream, "{}", color_op(s.fill, false));
            let py = ph - (s.y + s.font_size);
            let txt = s.text_str().replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)");
            let _ = writeln!(
                stream,
                "BT /F1 {:.2} Tf {:.2} {:.2} Td ({}) Tj ET",
                s.font_size.max(6.0),
                s.x,
                py,
                txt
            );
        } else if s.kind == ShapeKind::Rect as i32 {
            let py = ph - (s.y + s.height);
            let _ = writeln!(
                stream,
                "{:.2} {:.2} {:.2} {:.2} re {}",
                s.x, py, s.width, s.height, paint_op
            );
        } else if s.kind == ShapeKind::Ellipse as i32 {
            let cx = s.x + s.width * 0.5;
            let cy = ph - (s.y + s.height * 0.5);
            let rx = s.width * 0.5;
            let ry = s.height * 0.5;
            let k = 0.55228475_f32;
            let kx = rx * k;
            let ky = ry * k;
            let _ = writeln!(stream, "{:.2} {:.2} m", cx + rx, cy);
            let _ = writeln!(
                stream,
                "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
                cx + rx,
                cy + ky,
                cx + kx,
                cy + ry,
                cx,
                cy + ry
            );
            let _ = writeln!(
                stream,
                "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
                cx - kx,
                cy + ry,
                cx - rx,
                cy + ky,
                cx - rx,
                cy
            );
            let _ = writeln!(
                stream,
                "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c",
                cx - rx,
                cy - ky,
                cx - kx,
                cy - ry,
                cx,
                cy - ry
            );
            let _ = writeln!(
                stream,
                "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {}",
                cx + kx,
                cy - ry,
                cx + rx,
                cy - ky,
                cx + rx,
                cy,
                paint_op
            );
        } else if s.kind == ShapeKind::Line as i32 {
            let y0 = ph - s.y;
            let y1 = ph - (s.y + s.height);
            let _ = writeln!(
                stream,
                "{:.2} {:.2} m {:.2} {:.2} l S",
                s.x,
                y0,
                s.x + s.width,
                y1
            );
        } else if s.kind == ShapeKind::Star as i32 {
            let pts_n = s.points_count.clamp(3, 32) as usize;
            let cx = s.x + s.width * 0.5;
            let cy = s.y + s.height * 0.5;
            let rx = s.width * 0.5;
            let ry = s.height * 0.5;
            let total = pts_n * 2;
            for i in 0..total {
                let a = -std::f32::consts::FRAC_PI_2 + (std::f32::consts::PI * i as f32) / pts_n as f32;
                let m = if i % 2 == 0 { 1.0 } else { s.inner_ratio.clamp(0.1, 0.95) };
                let px = cx + a.cos() * rx * m;
                let py = ph - (cy + a.sin() * ry * m);
                if i == 0 {
                    let _ = writeln!(stream, "{:.2} {:.2} m", px, py);
                } else {
                    let _ = writeln!(stream, "{:.2} {:.2} l", px, py);
                }
            }
            let _ = writeln!(stream, "h {}", paint_op);
        } else if s.kind == ShapeKind::Path as i32 {
            let nodes = doc.get_path_nodes(s.id);
            if nodes.len() >= 2 {
                for (i, n) in nodes.iter().enumerate() {
                    let py = ph - n.y;
                    if i == 0 {
                        let _ = writeln!(stream, "{:.2} {:.2} m", n.x, py);
                    } else {
                        let _ = writeln!(stream, "{:.2} {:.2} l", n.x, py);
                    }
                }
                if s.closed != 0 {
                    let _ = writeln!(stream, "h {}", paint_op);
                } else {
                    let _ = writeln!(stream, "S");
                }
            }
        }
        let _ = writeln!(stream, "Q");
    }

    // Assemble PDF 1.4 objects
    let mut pdf = Vec::<u8>::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = vec![0usize; 6];

    offsets[1] = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    offsets[2] = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");

    offsets[3] = pdf.len();
    let page_obj = format!(
        "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>\nendobj\n",
        pw, ph
    );
    pdf.extend_from_slice(page_obj.as_bytes());

    offsets[4] = pdf.len();
    let stream_header = format!("4 0 obj\n<< /Length {} >>\nstream\n", stream.len());
    pdf.extend_from_slice(stream_header.as_bytes());
    pdf.extend_from_slice(stream.as_bytes());
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    offsets[5] = pdf.len();
    pdf.extend_from_slice(b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n");

    let xref_pos = pdf.len();
    let mut xref = format!("xref\n0 6\n0000000000 65535 f \n");
    for off in &offsets[1..=5] {
        let _ = writeln!(xref, "{:010} 00000 n ", off);
    }
    let _ = write!(
        xref,
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        xref_pos
    );
    pdf.extend_from_slice(xref.as_bytes());
    pdf
}

/// Exports RGBA buffer as a 24-bit Windows BMP file.
pub fn export_bmp(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row_stride = ((width * 3 + 3) / 4) * 4;
    let img_size = row_stride * height;
    let file_size = 54 + img_size;
    let mut out = Vec::with_capacity(file_size as usize);

    // BMP File Header (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&54u32.to_le_bytes());

    // DIB Header (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&img_size.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 8]);

    let pad = (row_stride - width * 3) as usize;
    for y in (0..height as usize).rev() {
        for x in 0..width as usize {
            let i = (y * width as usize + x) * 4;
            out.push(rgba[i + 2]); // B
            out.push(rgba[i + 1]); // G
            out.push(rgba[i]);     // R
        }
        for _ in 0..pad {
            out.push(0);
        }
    }
    out
}

/// Imports basic SVG elements (<rect>, <ellipse>, <circle>, <line>, <polygon>, <polyline>, <path>, <text>)
pub fn import_svg(doc: &mut Document, svg_str: &str) -> usize {
    doc.push_undo();
    let mut imported = 0usize;

    let mut pos = 0usize;
    while let Some(lt) = svg_str[pos..].find('<') {
        let start = pos + lt + 1;
        let Some(gt_rel) = svg_str[start..].find('>') else {
            break;
        };
        let end = start + gt_rel;
        let tag_content = svg_str[start..end].trim();
        pos = end + 1;

        if tag_content.starts_with('/') || tag_content.starts_with('!') || tag_content.starts_with('?') {
            continue;
        }

        let tag_name = tag_content
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/');

        let fill = parse_svg_color(attr(tag_content, "fill").unwrap_or("#4A90E2"), 255);
        let stroke = parse_svg_color(attr(tag_content, "stroke").unwrap_or("none"), 255);
        let stroke_w = attr_f32(tag_content, "stroke-width").unwrap_or(1.5);

        match tag_name {
            "rect" => {
                let info = VdShapeInfo {
                    kind: ShapeKind::Rect as i32,
                    x: attr_f32(tag_content, "x").unwrap_or(0.0),
                    y: attr_f32(tag_content, "y").unwrap_or(0.0),
                    width: attr_f32(tag_content, "width").unwrap_or(100.0).max(1.0),
                    height: attr_f32(tag_content, "height").unwrap_or(100.0).max(1.0),
                    corner_radius: attr_f32(tag_content, "rx").unwrap_or(0.0),
                    fill,
                    stroke,
                    stroke_width: stroke_w,
                    ..Default::default()
                };
                if doc.add_shape(&info) > 0 { imported += 1; }
            }
            "ellipse" => {
                let cx = attr_f32(tag_content, "cx").unwrap_or(50.0);
                let cy = attr_f32(tag_content, "cy").unwrap_or(50.0);
                let rx = attr_f32(tag_content, "rx").unwrap_or(40.0).max(1.0);
                let ry = attr_f32(tag_content, "ry").unwrap_or(40.0).max(1.0);
                let info = VdShapeInfo {
                    kind: ShapeKind::Ellipse as i32,
                    x: cx - rx,
                    y: cy - ry,
                    width: rx * 2.0,
                    height: ry * 2.0,
                    fill,
                    stroke,
                    stroke_width: stroke_w,
                    ..Default::default()
                };
                if doc.add_shape(&info) > 0 { imported += 1; }
            }
            "circle" => {
                let cx = attr_f32(tag_content, "cx").unwrap_or(50.0);
                let cy = attr_f32(tag_content, "cy").unwrap_or(50.0);
                let r = attr_f32(tag_content, "r").unwrap_or(40.0).max(1.0);
                let info = VdShapeInfo {
                    kind: ShapeKind::Ellipse as i32,
                    x: cx - r,
                    y: cy - r,
                    width: r * 2.0,
                    height: r * 2.0,
                    fill,
                    stroke,
                    stroke_width: stroke_w,
                    ..Default::default()
                };
                if doc.add_shape(&info) > 0 { imported += 1; }
            }
            "line" => {
                let x1 = attr_f32(tag_content, "x1").unwrap_or(0.0);
                let y1 = attr_f32(tag_content, "y1").unwrap_or(0.0);
                let x2 = attr_f32(tag_content, "x2").unwrap_or(100.0);
                let y2 = attr_f32(tag_content, "y2").unwrap_or(100.0);
                let info = VdShapeInfo {
                    kind: ShapeKind::Line as i32,
                    x: x1,
                    y: y1,
                    width: x2 - x1,
                    height: y2 - y1,
                    fill: VdColor::rgba(0, 0, 0, 0),
                    stroke: if stroke.a == 0 { VdColor::rgba(20, 20, 20, 255) } else { stroke },
                    stroke_width: stroke_w.max(1.0),
                    ..Default::default()
                };
                if doc.add_shape(&info) > 0 { imported += 1; }
            }
            "polygon" | "polyline" => {
                if let Some(pts_str) = attr(tag_content, "points") {
                    let pts = parse_points_list(pts_str);
                    if pts.len() >= 2 {
                        let closed = tag_name == "polygon";
                        if doc.add_path(&pts, closed, fill, stroke, stroke_w) > 0 {
                            imported += 1;
                        }
                    }
                }
            }
            "path" => {
                if let Some(d_str) = attr(tag_content, "d") {
                    let (pts, closed) = parse_svg_path_d(d_str);
                    if pts.len() >= 2 {
                        if doc.add_path(&pts, closed, fill, stroke, stroke_w) > 0 {
                            imported += 1;
                        }
                    }
                }
            }
            "text" => {
                if let Some(close_tag) = svg_str[pos..].find("</text>") {
                    let inner = svg_str[pos..pos + close_tag].trim();
                    let fs = attr_f32(tag_content, "font-size").unwrap_or(24.0);
                    let mut info = VdShapeInfo {
                        kind: ShapeKind::Text as i32,
                        x: attr_f32(tag_content, "x").unwrap_or(40.0),
                        y: (attr_f32(tag_content, "y").unwrap_or(40.0) - fs).max(0.0),
                        width: (inner.len() as f32) * fs * 0.8,
                        height: fs * 1.2,
                        font_size: fs,
                        fill,
                        ..Default::default()
                    };
                    info.set_name("SVG Text");
                    info.set_text(inner);
                    if doc.add_shape(&info) > 0 { imported += 1; }
                }
            }
            _ => {}
        }
    }

    imported
}

fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let pat1 = format!("{}=\"", key);
    if let Some(i) = tag.find(&pat1) {
        let rest = &tag[i + pat1.len()..];
        if let Some(end) = rest.find('"') {
            return Some(&rest[..end]);
        }
    }
    let pat2 = format!("{}='", key);
    if let Some(i) = tag.find(&pat2) {
        let rest = &tag[i + pat2.len()..];
        if let Some(end) = rest.find('\'') {
            return Some(&rest[..end]);
        }
    }
    None
}

fn attr_f32(tag: &str, key: &str) -> Option<f32> {
    attr(tag, key).and_then(|s| s.trim_end_matches("px").trim().parse::<f32>().ok())
}

fn parse_svg_color(s: &str, default_a: u8) -> VdColor {
    let t = s.trim();
    if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("transparent") {
        return VdColor::rgba(0, 0, 0, 0);
    }
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return VdColor::rgba(r, g, b, default_a);
            }
        } else if hex.len() == 3 {
            let r = u8::from_str_radix(&hex[0..1], 16).unwrap_or(0) * 17;
            let g = u8::from_str_radix(&hex[1..2], 16).unwrap_or(0) * 17;
            let b = u8::from_str_radix(&hex[2..3], 16).unwrap_or(0) * 17;
            return VdColor::rgba(r, g, b, default_a);
        }
    }
    if let Some(inner) = t.strip_prefix("rgb(").and_then(|x| x.strip_suffix(')')) {
        let nums: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<u8>().ok())
            .collect();
        if nums.len() == 3 {
            return VdColor::rgba(nums[0], nums[1], nums[2], default_a);
        }
    }
    VdColor::rgba(40, 40, 40, default_a)
}

fn parse_points_list(s: &str) -> Vec<VdVec2> {
    let nums: Vec<f32> = s
        .replace(',', " ")
        .split_whitespace()
        .filter_map(|t| t.parse::<f32>().ok())
        .collect();
    nums.chunks_exact(2)
        .map(|c| VdVec2 { x: c[0], y: c[1] })
        .collect()
}

fn parse_svg_path_d(d: &str) -> (Vec<VdVec2>, bool) {
    let mut pts = Vec::new();
    let mut closed = false;
    let mut tokens = Vec::new();
    let mut cur = String::new();

    for ch in d.chars() {
        if ch.is_ascii_alphabetic() {
            if !cur.trim().is_empty() {
                tokens.push(cur.trim().to_string());
                cur.clear();
            }
            tokens.push(ch.to_string());
        } else if ch == ',' || ch.is_whitespace() {
            if !cur.trim().is_empty() {
                tokens.push(cur.trim().to_string());
                cur.clear();
            }
        } else if ch == '-' && !cur.is_empty() {
            tokens.push(cur.trim().to_string());
            cur.clear();
            cur.push(ch);
        } else {
            cur.push(ch);
        }
    }
    if !cur.trim().is_empty() {
        tokens.push(cur.trim().to_string());
    }

    let mut i = 0;
    let mut cx = 0.0_f32;
    let mut cy = 0.0_f32;
    let mut cmd = 'M';
    while i < tokens.len() {
        let t = &tokens[i];
        if t.len() == 1 && t.chars().next().unwrap().is_ascii_alphabetic() {
            cmd = t.chars().next().unwrap();
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                closed = true;
            }
            continue;
        }
        match cmd {
            'M' | 'L' => {
                if i + 1 < tokens.len() {
                    cx = tokens[i].parse().unwrap_or(cx);
                    cy = tokens[i + 1].parse().unwrap_or(cy);
                    pts.push(VdVec2 { x: cx, y: cy });
                    i += 2;
                    if cmd == 'M' { cmd = 'L'; }
                } else { i += 1; }
            }
            'm' | 'l' => {
                if i + 1 < tokens.len() {
                    cx += tokens[i].parse::<f32>().unwrap_or(0.0);
                    cy += tokens[i + 1].parse::<f32>().unwrap_or(0.0);
                    pts.push(VdVec2 { x: cx, y: cy });
                    i += 2;
                    if cmd == 'm' { cmd = 'l'; }
                } else { i += 1; }
            }
            'H' => {
                cx = tokens[i].parse().unwrap_or(cx);
                pts.push(VdVec2 { x: cx, y: cy });
                i += 1;
            }
            'V' => {
                cy = tokens[i].parse().unwrap_or(cy);
                pts.push(VdVec2 { x: cx, y: cy });
                i += 1;
            }
            'C' => {
                if i + 5 < tokens.len() {
                    cx = tokens[i + 4].parse().unwrap_or(cx);
                    cy = tokens[i + 5].parse().unwrap_or(cy);
                    pts.push(VdVec2 { x: cx, y: cy });
                    i += 6;
                } else { i += 1; }
            }
            _ => { i += 1; }
        }
    }
    (pts, closed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pdf_cmyk_and_svg_import() {
        let mut doc = Document::new(800.0, 600.0);
        let svg = r##"<svg width="800" height="600">
            <rect x="10" y="20" width="100" height="50" fill="#FF0000" />
            <circle cx="200" cy="200" r="40" fill="#00FF00" />
            <path d="M 10 10 L 50 10 L 50 50 Z" fill="#0000FF" />
        </svg>"##;
        let n = import_svg(&mut doc, svg);
        assert_eq!(n, 3);
        assert_eq!(doc.shapes().len(), 3);

        let pdf_cmyk = export_pdf(&doc, true);
        let pdf_str = String::from_utf8_lossy(&pdf_cmyk);
        assert!(pdf_str.starts_with("%PDF-1.4"));
        assert!(pdf_str.contains(" k\n"));
        assert!(pdf_str.contains("%%EOF"));

        let bmp = export_bmp(10, 10, &vec![255u8; 10 * 10 * 4]);
        assert_eq!(&bmp[0..2], b"BM");
    }
}
