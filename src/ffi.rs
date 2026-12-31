use std::ffi::CStr;
use std::os::raw::c_char;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Rect = 0,
    Ellipse = 1,
    Line = 2,
    Star = 3,
    Path = 4,
    Text = 5,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillKind {
    Solid = 0,
    LinearGradient = 1,
    RadialGradient = 2,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartPattern {
    Line = 0,
    Square = 1,
    Rect = 2,
    Circle = 3,
}

impl SmartPattern {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => SmartPattern::Line,
            1 => SmartPattern::Square,
            2 => SmartPattern::Rect,
            3 => SmartPattern::Circle,
            _ => SmartPattern::Rect,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            SmartPattern::Line => "Line (Палка)",
            SmartPattern::Square => "Square (Квадрат)",
            SmartPattern::Rect => "Rectangle (Прямоугольник)",
            SmartPattern::Circle => "Circle (Круг)",
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VdColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl VdColor {
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn to_egui(self) -> egui::Color32 {
        egui::Color32::from_rgba_unmultiplied(self.r, self.g, self.b, self.a)
    }

    pub fn from_egui(c: egui::Color32) -> Self {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        Self { r, g, b, a }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VdVec2 {
    pub x: f32,
    pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VdShapeInfo {
    pub id: u64,
    pub kind: i32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub rotation_deg: f32,
    pub fill: VdColor,
    pub fill_secondary: VdColor,
    pub fill_kind: i32,
    pub gradient_angle_deg: f32,
    pub stroke: VdColor,
    pub stroke_width: f32,
    pub opacity: f32,
    pub corner_radius: f32,
    pub points_count: i32,
    pub inner_ratio: f32,
    pub font_size: f32,
    pub visible: u8,
    pub locked: u8,
    pub closed: u8,
    pub name: [c_char; 64],
    pub text: [c_char; 128],
}

impl Default for VdShapeInfo {
    fn default() -> Self {
        Self {
            id: 0,
            kind: ShapeKind::Rect as i32,
            x: 100.0,
            y: 100.0,
            width: 120.0,
            height: 80.0,
            rotation_deg: 0.0,
            fill: VdColor::rgba(74, 144, 226, 255),
            fill_secondary: VdColor::rgba(255, 190, 60, 255),
            fill_kind: FillKind::Solid as i32,
            gradient_angle_deg: 0.0,
            stroke: VdColor::rgba(20, 30, 45, 255),
            stroke_width: 2.0,
            opacity: 1.0,
            corner_radius: 0.0,
            points_count: 5,
            inner_ratio: 0.45,
            font_size: 32.0,
            visible: 1,
            locked: 0,
            closed: 1,
            name: [0; 64],
            text: [0; 128],
        }
    }
}

impl VdShapeInfo {
    pub fn name_str(&self) -> String {
        let bytes: Vec<u8> = self
            .name
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        String::from_utf8_lossy(&bytes).to_string()
    }

    pub fn set_name(&mut self, s: &str) {
        self.name = [0; 64];
        for (i, b) in s.bytes().take(63).enumerate() {
            self.name[i] = b as c_char;
        }
    }

    pub fn text_str(&self) -> String {
        let bytes: Vec<u8> = self
            .text
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8)
            .collect();
        String::from_utf8_lossy(&bytes).to_string()
    }

    pub fn set_text(&mut self, s: &str) {
        self.text = [0; 128];
        for (i, b) in s.bytes().take(127).enumerate() {
            self.text[i] = b as c_char;
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VdRenderParams {
    pub view_offset_x: f32,
    pub view_offset_y: f32,
    pub zoom: f32,
    pub viewport_width: i32,
    pub viewport_height: i32,
    pub show_grid: u8,
    pub grid_size: f32,
    pub anti_alias: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct VdSmartResult {
    pub pattern: i32,
    pub confidence: f32,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[repr(C)]
pub struct VdDocument {
    _private: [u8; 0],
}

extern "C" {
    fn vd_doc_create(page_width: f32, page_height: f32) -> *mut VdDocument;
    fn vd_doc_destroy(doc: *mut VdDocument);
    fn vd_doc_set_page_size(doc: *mut VdDocument, width: f32, height: f32);
    fn vd_doc_get_page_size(doc: *const VdDocument, out_width: *mut f32, out_height: *mut f32);

    fn vd_doc_push_undo(doc: *mut VdDocument);
    fn vd_doc_undo(doc: *mut VdDocument) -> i32;
    fn vd_doc_redo(doc: *mut VdDocument) -> i32;
    fn vd_doc_can_undo(doc: *const VdDocument) -> i32;
    fn vd_doc_can_redo(doc: *const VdDocument) -> i32;

    fn vd_doc_add_shape(doc: *mut VdDocument, info: *const VdShapeInfo) -> u64;
    fn vd_doc_add_path(
        doc: *mut VdDocument,
        points: *const VdVec2,
        count: usize,
        closed: u8,
        fill: VdColor,
        stroke: VdColor,
        stroke_width: f32,
    ) -> u64;
    fn vd_doc_remove_shape(doc: *mut VdDocument, id: u64) -> i32;
    fn vd_doc_duplicate_shape(doc: *mut VdDocument, id: u64) -> u64;
    fn vd_doc_update_shape(doc: *mut VdDocument, info: *const VdShapeInfo) -> i32;
    fn vd_doc_get_shape(doc: *const VdDocument, id: u64, out_info: *mut VdShapeInfo) -> i32;

    fn vd_doc_get_path_node_count(doc: *const VdDocument, id: u64) -> usize;
    fn vd_doc_get_path_nodes(
        doc: *const VdDocument,
        id: u64,
        out_world_pts: *mut VdVec2,
        max_count: usize,
    ) -> i32;
    fn vd_doc_set_path_nodes(
        doc: *mut VdDocument,
        id: u64,
        world_pts: *const VdVec2,
        count: usize,
    ) -> i32;
    fn vd_doc_convert_to_curves(doc: *mut VdDocument, id: u64) -> i32;

    fn vd_doc_get_shape_count(doc: *const VdDocument) -> usize;
    fn vd_doc_get_shape_at_index(
        doc: *const VdDocument,
        index: usize,
        out_info: *mut VdShapeInfo,
    ) -> i32;

    fn vd_doc_bring_to_front(doc: *mut VdDocument, id: u64) -> i32;
    fn vd_doc_send_to_back(doc: *mut VdDocument, id: u64) -> i32;
    fn vd_doc_move_up(doc: *mut VdDocument, id: u64) -> i32;
    fn vd_doc_move_down(doc: *mut VdDocument, id: u64) -> i32;

    fn vd_doc_hit_test(doc: *const VdDocument, world_x: f32, world_y: f32, tolerance: f32) -> u64;
    fn vd_doc_query_rect(
        doc: *const VdDocument,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        out_ids: *mut u64,
        max_ids: usize,
    ) -> usize;

    fn vd_recognize_smart_stroke(points: *const VdVec2, count: usize) -> VdSmartResult;
    fn vd_doc_smart_fill(
        doc: *mut VdDocument,
        world_x: f32,
        world_y: f32,
        fill: VdColor,
        stroke: VdColor,
        stroke_width: f32,
    ) -> u64;

    fn vd_doc_render(
        doc: *const VdDocument,
        params: *const VdRenderParams,
        out_rgba: *mut u8,
        buffer_len: usize,
    );
    fn vd_doc_render_page(
        doc: *const VdDocument,
        out_rgba: *mut u8,
        width: i32,
        height: i32,
    );
    fn vd_doc_export_svg(doc: *const VdDocument) -> *mut c_char;
    fn vd_free_string(s: *mut c_char);
}

pub fn recognize_smart_stroke(points: &[VdVec2]) -> VdSmartResult {
    unsafe { vd_recognize_smart_stroke(points.as_ptr(), points.len()) }
}

pub struct Document {
    raw: *mut VdDocument,
}

impl Document {
    pub fn new(page_width: f32, page_height: f32) -> Self {
        let raw = unsafe { vd_doc_create(page_width, page_height) };
        assert!(!raw.is_null(), "Failed to create VdDocument");
        Self { raw }
    }

    pub fn set_page_size(&mut self, width: f32, height: f32) {
        unsafe { vd_doc_set_page_size(self.raw, width, height) };
    }

    pub fn page_size(&self) -> (f32, f32) {
        let mut w = 0.0;
        let mut h = 0.0;
        unsafe { vd_doc_get_page_size(self.raw, &mut w, &mut h) };
        (w, h)
    }

    pub fn push_undo(&mut self) {
        unsafe { vd_doc_push_undo(self.raw) };
    }

    pub fn undo(&mut self) -> bool {
        unsafe { vd_doc_undo(self.raw) != 0 }
    }

    pub fn redo(&mut self) -> bool {
        unsafe { vd_doc_redo(self.raw) != 0 }
    }

    pub fn can_undo(&self) -> bool {
        unsafe { vd_doc_can_undo(self.raw) != 0 }
    }

    pub fn can_redo(&self) -> bool {
        unsafe { vd_doc_can_redo(self.raw) != 0 }
    }

    pub fn add_shape(&mut self, info: &VdShapeInfo) -> u64 {
        unsafe { vd_doc_add_shape(self.raw, info) }
    }

    pub fn add_path(
        &mut self,
        points: &[VdVec2],
        closed: bool,
        fill: VdColor,
        stroke: VdColor,
        stroke_width: f32,
    ) -> u64 {
        unsafe {
            vd_doc_add_path(
                self.raw,
                points.as_ptr(),
                points.len(),
                if closed { 1 } else { 0 },
                fill,
                stroke,
                stroke_width,
            )
        }
    }

    pub fn remove_shape(&mut self, id: u64) -> bool {
        unsafe { vd_doc_remove_shape(self.raw, id) != 0 }
    }

    pub fn duplicate_shape(&mut self, id: u64) -> u64 {
        unsafe { vd_doc_duplicate_shape(self.raw, id) }
    }

    pub fn update_shape(&mut self, info: &VdShapeInfo) -> bool {
        unsafe { vd_doc_update_shape(self.raw, info) != 0 }
    }

    pub fn get_shape(&self, id: u64) -> Option<VdShapeInfo> {
        let mut out = VdShapeInfo::default();
        let ok = unsafe { vd_doc_get_shape(self.raw, id, &mut out) != 0 };
        if ok {
            Some(out)
        } else {
            None
        }
    }

    pub fn get_path_nodes(&self, id: u64) -> Vec<VdVec2> {
        let count = unsafe { vd_doc_get_path_node_count(self.raw, id) };
        if count == 0 {
            return Vec::new();
        }
        let mut pts = vec![VdVec2 { x: 0.0, y: 0.0 }; count];
        let got = unsafe { vd_doc_get_path_nodes(self.raw, id, pts.as_mut_ptr(), count) };
        if got > 0 {
            pts.truncate(got as usize);
            pts
        } else {
            Vec::new()
        }
    }

    pub fn set_path_nodes(&mut self, id: u64, pts: &[VdVec2]) -> bool {
        unsafe { vd_doc_set_path_nodes(self.raw, id, pts.as_ptr(), pts.len()) != 0 }
    }

    pub fn convert_to_curves(&mut self, id: u64) -> bool {
        unsafe { vd_doc_convert_to_curves(self.raw, id) != 0 }
    }

    pub fn shapes(&self) -> Vec<VdShapeInfo> {
        let count = unsafe { vd_doc_get_shape_count(self.raw) };
        let mut res = Vec::with_capacity(count);
        for i in 0..count {
            let mut info = VdShapeInfo::default();
            if unsafe { vd_doc_get_shape_at_index(self.raw, i, &mut info) != 0 } {
                res.push(info);
            }
        }
        res
    }

    pub fn bring_to_front(&mut self, id: u64) -> bool {
        unsafe { vd_doc_bring_to_front(self.raw, id) != 0 }
    }

    pub fn send_to_back(&mut self, id: u64) -> bool {
        unsafe { vd_doc_send_to_back(self.raw, id) != 0 }
    }

    pub fn move_up(&mut self, id: u64) -> bool {
        unsafe { vd_doc_move_up(self.raw, id) != 0 }
    }

    pub fn move_down(&mut self, id: u64) -> bool {
        unsafe { vd_doc_move_down(self.raw, id) != 0 }
    }

    pub fn hit_test(&self, world_x: f32, world_y: f32, tolerance: f32) -> Option<u64> {
        let id = unsafe { vd_doc_hit_test(self.raw, world_x, world_y, tolerance) };
        if id == 0 {
            None
        } else {
            Some(id)
        }
    }

    pub fn query_rect(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<u64> {
        let mut ids = vec![0u64; 256];
        let n = unsafe { vd_doc_query_rect(self.raw, x0, y0, x1, y1, ids.as_mut_ptr(), ids.len()) };
        ids.truncate(n);
        ids
    }

    pub fn smart_fill(
        &mut self,
        world_x: f32,
        world_y: f32,
        fill: VdColor,
        stroke: VdColor,
        stroke_width: f32,
    ) -> Option<u64> {
        let id = unsafe { vd_doc_smart_fill(self.raw, world_x, world_y, fill, stroke, stroke_width) };
        if id == 0 {
            None
        } else {
            Some(id)
        }
    }

    pub fn render(&self, params: &VdRenderParams, rgba_buffer: &mut [u8]) {
        unsafe {
            vd_doc_render(
                self.raw,
                params,
                rgba_buffer.as_mut_ptr(),
                rgba_buffer.len(),
            );
        }
    }

    pub fn render_page(&self, width: i32, height: i32) -> Vec<u8> {
        let mut buf = vec![0u8; (width * height * 4) as usize];
        unsafe { vd_doc_render_page(self.raw, buf.as_mut_ptr(), width, height) };
        buf
    }

    pub fn export_svg(&self) -> String {
        unsafe {
            let ptr = vd_doc_export_svg(self.raw);
            if ptr.is_null() {
                return String::new();
            }
            let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
            vd_free_string(ptr);
            s
        }
    }
}

impl Drop for Document {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { vd_doc_destroy(self.raw) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_hit_test_and_undo() {
        let mut doc = Document::new(800.0, 600.0);
        assert_eq!(doc.page_size(), (800.0, 600.0));

        doc.push_undo();
        let rect = VdShapeInfo {
            kind: ShapeKind::Rect as i32,
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 150.0,
            ..Default::default()
        };
        let id = doc.add_shape(&rect);
        assert!(id > 0);
        assert_eq!(doc.hit_test(150.0, 150.0, 4.0), Some(id));
        assert_eq!(doc.hit_test(50.0, 50.0, 4.0), None);
        assert_eq!(doc.query_rect(90.0, 90.0, 150.0, 150.0), vec![id]);

        assert!(doc.can_undo());
        assert!(doc.undo());
        assert_eq!(doc.shapes().len(), 0);
        assert!(doc.redo());
        assert_eq!(doc.shapes().len(), 1);
    }

    #[test]
    fn test_smart_pen_four_patterns() {
        // 1. Line (палка)
        let line_pts: Vec<VdVec2> = (0..20)
            .map(|i| VdVec2 {
                x: 10.0 + i as f32 * 10.0,
                y: 50.0 + i as f32 * 2.0,
            })
            .collect();
        let res_line = recognize_smart_stroke(&line_pts);
        assert_eq!(SmartPattern::from_i32(res_line.pattern), SmartPattern::Line);

        // 2. Circle (круг)
        let circle_pts: Vec<VdVec2> = (0..=40)
            .map(|i| {
                let a = (i as f32 / 40.0) * std::f32::consts::TAU;
                VdVec2 {
                    x: 200.0 + a.cos() * 60.0,
                    y: 200.0 + a.sin() * 60.0,
                }
            })
            .collect();
        let res_circle = recognize_smart_stroke(&circle_pts);
        assert_eq!(
            SmartPattern::from_i32(res_circle.pattern),
            SmartPattern::Circle
        );

        // 3. Square (квадрат)
        let mut sq_pts = Vec::new();
        for i in 0..10 { sq_pts.push(VdVec2 { x: 100.0 + i as f32 * 10.0, y: 100.0 }); }
        for i in 0..10 { sq_pts.push(VdVec2 { x: 200.0, y: 100.0 + i as f32 * 10.0 }); }
        for i in 0..10 { sq_pts.push(VdVec2 { x: 200.0 - i as f32 * 10.0, y: 200.0 }); }
        for i in 0..=10 { sq_pts.push(VdVec2 { x: 100.0, y: 200.0 - i as f32 * 10.0 }); }
        let res_sq = recognize_smart_stroke(&sq_pts);
        assert_eq!(SmartPattern::from_i32(res_sq.pattern), SmartPattern::Square);

        // 4. Rectangle (прямоугольник)
        let mut rect_pts = Vec::new();
        for i in 0..15 { rect_pts.push(VdVec2 { x: 100.0 + i as f32 * 20.0, y: 100.0 }); }
        for i in 0..10 { rect_pts.push(VdVec2 { x: 400.0, y: 100.0 + i as f32 * 10.0 }); }
        for i in 0..15 { rect_pts.push(VdVec2 { x: 400.0 - i as f32 * 20.0, y: 200.0 }); }
        for i in 0..=10 { rect_pts.push(VdVec2 { x: 100.0, y: 200.0 - i as f32 * 10.0 }); }
        let res_rect = recognize_smart_stroke(&rect_pts);
        assert_eq!(SmartPattern::from_i32(res_rect.pattern), SmartPattern::Rect);
    }

    #[test]
    fn test_smart_fill_and_node_editing() {
        let mut doc = Document::new(400.0, 400.0);
        let box_shape = VdShapeInfo {
            kind: ShapeKind::Rect as i32,
            x: 80.0,
            y: 80.0,
            width: 200.0,
            height: 200.0,
            fill: VdColor::rgba(0, 0, 0, 0),
            stroke: VdColor::rgba(0, 0, 0, 255),
            stroke_width: 2.0,
            ..Default::default()
        };
        let box_id = doc.add_shape(&box_shape);

        let fill_id = doc.smart_fill(
            180.0,
            180.0,
            VdColor::rgba(255, 0, 128, 255),
            VdColor::rgba(0, 0, 0, 255),
            1.0,
        );
        assert!(fill_id.is_some());
        let fid = fill_id.unwrap();
        assert!(doc.get_path_node_count_check(fid) >= 3);

        // Convert rect to curves and edit nodes
        assert!(doc.convert_to_curves(box_id));
        let nodes = doc.get_path_nodes(box_id);
        assert_eq!(nodes.len(), 4);
    }

    #[test]
    fn test_gradient_text_and_svg_export() {
        let mut doc = Document::new(400.0, 300.0);
        let grad_rect = VdShapeInfo {
            kind: ShapeKind::Rect as i32,
            x: 20.0,
            y: 20.0,
            width: 150.0,
            height: 100.0,
            fill_kind: FillKind::LinearGradient as i32,
            fill: VdColor::rgba(255, 0, 0, 255),
            fill_secondary: VdColor::rgba(0, 0, 255, 255),
            ..Default::default()
        };
        doc.add_shape(&grad_rect);

        let mut txt = VdShapeInfo {
            kind: ShapeKind::Text as i32,
            x: 40.0,
            y: 160.0,
            width: 200.0,
            height: 40.0,
            font_size: 28.0,
            ..Default::default()
        };
        txt.set_text("COREL RS");
        doc.add_shape(&txt);

        let buf = doc.render_page(400, 300);
        assert_eq!(buf.len(), 400 * 300 * 4);
        assert!(buf.iter().any(|&b| b != 255 && b != 0));

        let svg = doc.export_svg();
        assert!(svg.contains("<linearGradient"));
        assert!(svg.contains("<text"));
        assert!(svg.contains("COREL RS"));
    }
}

#[cfg(test)]
impl Document {
    fn get_path_node_count_check(&self, id: u64) -> usize {
        self.get_path_nodes(id).len()
    }
}
