use crate::ffi::{
    recognize_smart_stroke, Document, FillKind, ShapeKind, SmartPattern, VdColor, VdRenderParams,
    VdShapeInfo, VdVec2,
};
use crate::fonts::{cmyk_to_rgb, rgb_to_cmyk, FontRegistry, DEFAULT_CODE_FONT};
use crate::io::{export_bmp, export_pdf, import_svg};
use crate::plugins::{
    ensure_plugins_dir_and_samples, execute_plugin_script, load_plugins, PluginEntry,
};
use eframe::egui;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    NodeEdit,
    SmartPen,
    Pen,
    Rect,
    Ellipse,
    Star,
    Line,
    Text,
    SmartFill,
    FillBucket,
    Eyedropper,
    Pan,
}

impl Tool {
    fn label(self) -> &'static str {
        match self {
            Tool::Select => "Pick / Select (V) — Shift+Click or Drag Box",
            Tool::NodeEdit => "Shape / Node Edit (N)",
            Tool::SmartPen => "Smart Pen (I) — Square / Rect / Circle / Line",
            Tool::Pen => "Pen / Polyline (P)",
            Tool::Rect => "Rectangle (R)",
            Tool::Ellipse => "Ellipse (E)",
            Tool::Star => "Star / Polygon (S)",
            Tool::Line => "Line (L)",
            Tool::Text => "Text (T)",
            Tool::SmartFill => "Smart Fill (F)",
            Tool::FillBucket => "Fill Bucket (G)",
            Tool::Eyedropper => "Eyedropper (D)",
            Tool::Pan => "Pan (H)",
        }
    }

    fn short_icon(self) -> &'static str {
        match self {
            Tool::Select => "Pick",
            Tool::NodeEdit => "Node",
            Tool::SmartPen => "Smart",
            Tool::Pen => "Pen",
            Tool::Rect => "Rect",
            Tool::Ellipse => "Oval",
            Tool::Star => "Star",
            Tool::Line => "Line",
            Tool::Text => "Text",
            Tool::SmartFill => "SmFill",
            Tool::FillBucket => "Fill",
            Tool::Eyedropper => "Drop",
            Tool::Pan => "Pan",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    None,
    Panning,
    MarqueeSelect,
    MovingShape,
    ResizingHandle(usize),
    RotatingShape,
    DraggingNode(usize),
    DrawingShape,
    SmartDrawing,
}

pub struct VectorDrawApp {
    doc: Document,
    tool: Tool,
    selected_ids: Vec<u64>,

    // Camera & View
    view_offset: egui::Vec2,
    zoom: f32,
    show_grid: bool,
    snap_to_grid: bool,
    show_rulers: bool,
    anti_alias: bool,
    grid_size: f32,

    // Active style for new shapes & fills
    default_fill: egui::Color32,
    default_fill_secondary: egui::Color32,
    default_fill_kind: FillKind,
    default_stroke: egui::Color32,
    default_stroke_width: f32,

    // Interaction state
    drag_mode: DragMode,
    drag_start_world: egui::Pos2,
    drag_current_world: egui::Pos2,
    drag_start_shapes: Vec<VdShapeInfo>,
    pen_points: Vec<VdVec2>,
    smart_points: Vec<VdVec2>,
    editing_nodes: Vec<VdVec2>,

    // Render cache
    canvas_texture: Option<egui::TextureHandle>,
    rgba_buffer: Vec<u8>,
    last_vp_size: (i32, i32),
    dirty: bool,

    // Export / Status
    export_path: String,
    status_msg: String,
    cursor_world: egui::Pos2,

    // Plugins & Mods
    plugins_open: bool,
    plugins_dir: PathBuf,
    plugins_list: Vec<PluginEntry>,
    plugin_editor_name: String,
    plugin_editor_code: String,

    // CMYK, Fonts & Import
    use_cmyk: bool,
    import_svg_path: String,
    fonts_open: bool,
    font_registry: FontRegistry,
    selected_font_idx: usize,
    font_import_path: String,
    font_stamp_text: String,
    font_stamp_size: f32,
    font_code_editor: String,
}

impl VectorDrawApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let mut doc = Document::new(1280.0, 720.0);

        let mut bg_card = VdShapeInfo {
            kind: ShapeKind::Rect as i32,
            x: 160.0,
            y: 100.0,
            width: 960.0,
            height: 520.0,
            corner_radius: 24.0,
            fill_kind: FillKind::LinearGradient as i32,
            fill: VdColor::rgba(240, 246, 255, 255),
            fill_secondary: VdColor::rgba(220, 232, 250, 255),
            gradient_angle_deg: 35.0,
            stroke: VdColor::rgba(180, 195, 220, 255),
            stroke_width: 2.0,
            ..Default::default()
        };
        bg_card.set_name("Artboard Card");
        doc.add_shape(&bg_card);

        let mut circle = VdShapeInfo {
            kind: ShapeKind::Ellipse as i32,
            x: 240.0,
            y: 180.0,
            width: 250.0,
            height: 250.0,
            fill_kind: FillKind::RadialGradient as i32,
            fill: VdColor::rgba(90, 170, 255, 235),
            fill_secondary: VdColor::rgba(35, 85, 200, 235),
            stroke: VdColor::rgba(20, 50, 120, 255),
            stroke_width: 3.5,
            ..Default::default()
        };
        circle.set_name("Radial Circle");
        doc.add_shape(&circle);

        let mut star = VdShapeInfo {
            kind: ShapeKind::Star as i32,
            x: 720.0,
            y: 170.0,
            width: 260.0,
            height: 260.0,
            points_count: 7,
            inner_ratio: 0.45,
            fill: VdColor::rgba(255, 175, 45, 245),
            stroke: VdColor::rgba(160, 85, 10, 255),
            stroke_width: 3.0,
            ..Default::default()
        };
        star.set_name("Vector Star");
        doc.add_shape(&star);

        let mut title = VdShapeInfo {
            kind: ShapeKind::Text as i32,
            x: 250.0,
            y: 480.0,
            width: 420.0,
            height: 52.0,
            font_size: 42.0,
            fill: VdColor::rgba(30, 45, 75, 255),
            ..Default::default()
        };
        title.set_name("Title Text");
        title.set_text("VECTORDRAW COREL EDITION");
        doc.add_shape(&title);

        let plugins_dir = PathBuf::from("plugins");
        let plugins_list = ensure_plugins_dir_and_samples(&plugins_dir);
        let first_code = plugins_list
            .first()
            .map(|p| p.code.clone())
            .unwrap_or_else(|| "add_star(200, 200, 120, 120, 5, 0.45, 255, 200, 50, 255)\n".to_string());

        Self {
            doc,
            tool: Tool::Select,
            selected_ids: Vec::new(),
            view_offset: egui::vec2(640.0, 360.0),
            zoom: 0.72,
            show_grid: true,
            snap_to_grid: false,
            show_rulers: true,
            anti_alias: true,
            grid_size: 40.0,
            default_fill: egui::Color32::from_rgb(74, 144, 226),
            default_fill_secondary: egui::Color32::from_rgb(255, 190, 60),
            default_fill_kind: FillKind::Solid,
            default_stroke: egui::Color32::from_rgb(20, 30, 45),
            default_stroke_width: 2.5,
            drag_mode: DragMode::None,
            drag_start_world: egui::Pos2::ZERO,
            drag_current_world: egui::Pos2::ZERO,
            drag_start_shapes: Vec::new(),
            pen_points: Vec::new(),
            smart_points: Vec::new(),
            editing_nodes: Vec::new(),
            canvas_texture: None,
            rgba_buffer: Vec::new(),
            last_vp_size: (0, 0),
            dirty: true,
            export_path: "vectordraw_export.svg".to_string(),
            status_msg: "Ready — C++ Engine + Rust egui (Corel Edition)".to_string(),
            cursor_world: egui::Pos2::ZERO,
            plugins_open: false,
            plugins_dir,
            plugins_list,
            plugin_editor_name: "my_mod".to_string(),
            plugin_editor_code: first_code,
            use_cmyk: false,
            import_svg_path: "input.svg".to_string(),
            fonts_open: false,
            font_registry: FontRegistry::new(PathBuf::from("fonts")),
            selected_font_idx: 0,
            font_import_path: "C:/Windows/Fonts/arial.ttf".to_string(),
            font_stamp_text: "VECTOR FONT".to_string(),
            font_stamp_size: 48.0,
            font_code_editor: DEFAULT_CODE_FONT.to_string(),
        }
    }

    fn primary_selected(&self) -> Option<u64> {
        self.selected_ids.first().copied()
    }

    fn snap(&self, v: f32) -> f32 {
        if self.snap_to_grid && self.grid_size > 1.0 {
            (v / self.grid_size).round() * self.grid_size
        } else {
            v
        }
    }

    fn snap_pos(&self, p: egui::Pos2) -> egui::Pos2 {
        egui::pos2(self.snap(p.x), self.snap(p.y))
    }

    fn screen_to_world(&self, rect: egui::Rect, screen: egui::Pos2) -> egui::Pos2 {
        let center = rect.center();
        egui::pos2(
            (screen.x - center.x) / self.zoom + self.view_offset.x,
            (screen.y - center.y) / self.zoom + self.view_offset.y,
        )
    }

    fn world_to_screen(&self, rect: egui::Rect, world: egui::Pos2) -> egui::Pos2 {
        let center = rect.center();
        egui::pos2(
            (world.x - self.view_offset.x) * self.zoom + center.x,
            (world.y - self.view_offset.y) * self.zoom + center.y,
        )
    }

    fn refresh_editing_nodes(&mut self) {
        if let Some(id) = self.primary_selected() {
            self.editing_nodes = self.doc.get_path_nodes(id);
        } else {
            self.editing_nodes.clear();
        }
    }

    fn finish_pen_path(&mut self) {
        if self.pen_points.len() >= 2 {
            self.doc.push_undo();
            let id = self.doc.add_path(
                &self.pen_points,
                false,
                VdColor::rgba(0, 0, 0, 0),
                VdColor::from_egui(self.default_stroke),
                self.default_stroke_width.max(2.0),
            );
            self.selected_ids = if id > 0 { vec![id] } else { Vec::new() };
            self.dirty = true;
            self.status_msg = "Created vector curve".to_string();
        }
        self.pen_points.clear();
    }

    fn apply_palette_color(&mut self, color: egui::Color32, is_stroke: bool) {
        if is_stroke {
            self.default_stroke = color;
        } else {
            self.default_fill = color;
        }
        if !self.selected_ids.is_empty() {
            self.doc.push_undo();
            for &id in &self.selected_ids {
                if let Some(mut s) = self.doc.get_shape(id) {
                    if is_stroke {
                        s.stroke = VdColor::from_egui(color);
                    } else {
                        s.fill = VdColor::from_egui(color);
                        s.fill_kind = FillKind::Solid as i32;
                    }
                    self.doc.update_shape(&s);
                }
            }
            self.dirty = true;
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Z) && self.doc.undo() {
                self.dirty = true;
                self.status_msg = "Undo".to_string();
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Y) && self.doc.redo() {
                self.dirty = true;
                self.status_msg = "Redo".to_string();
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::A) {
                self.selected_ids = self.doc.shapes().into_iter().map(|s| s.id).collect();
                self.status_msg = format!("Selected {} objects", self.selected_ids.len());
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::D) && !self.selected_ids.is_empty() {
                self.doc.push_undo();
                let mut new_ids = Vec::new();
                for &id in &self.selected_ids {
                    let nid = self.doc.duplicate_shape(id);
                    if nid > 0 {
                        new_ids.push(nid);
                    }
                }
                if !new_ids.is_empty() {
                    self.selected_ids = new_ids;
                    self.dirty = true;
                    self.status_msg = "Duplicated selection".to_string();
                }
            }
            if (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
                && !self.selected_ids.is_empty()
            {
                self.doc.push_undo();
                for &id in &self.selected_ids {
                    self.doc.remove_shape(id);
                }
                self.selected_ids.clear();
                self.editing_nodes.clear();
                self.dirty = true;
                self.status_msg = "Deleted selection".to_string();
            }
            if i.key_pressed(egui::Key::V) {
                self.tool = Tool::Select;
            } else if i.key_pressed(egui::Key::N) {
                self.tool = Tool::NodeEdit;
            } else if i.key_pressed(egui::Key::I) {
                self.tool = Tool::SmartPen;
            } else if i.key_pressed(egui::Key::P) {
                self.tool = Tool::Pen;
            } else if i.key_pressed(egui::Key::R) {
                self.tool = Tool::Rect;
            } else if i.key_pressed(egui::Key::E) {
                self.tool = Tool::Ellipse;
            } else if i.key_pressed(egui::Key::S) && !i.modifiers.ctrl {
                self.tool = Tool::Star;
            } else if i.key_pressed(egui::Key::L) {
                self.tool = Tool::Line;
            } else if i.key_pressed(egui::Key::T) {
                self.tool = Tool::Text;
            } else if i.key_pressed(egui::Key::F) {
                self.tool = Tool::SmartFill;
            } else if i.key_pressed(egui::Key::G) {
                self.tool = Tool::FillBucket;
            } else if i.key_pressed(egui::Key::D) && !i.modifiers.ctrl {
                self.tool = Tool::Eyedropper;
            } else if i.key_pressed(egui::Key::H) {
                self.tool = Tool::Pan;
            } else if i.key_pressed(egui::Key::Escape) {
                self.pen_points.clear();
                self.smart_points.clear();
                self.drag_mode = DragMode::None;
            }
        });

        if self.tool == Tool::Pen && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.finish_pen_path();
        }
        if self.tool == Tool::NodeEdit {
            self.refresh_editing_nodes();
        }
    }

    fn export_png(&mut self, path: &str) -> Result<(), String> {
        let (pw, ph) = self.doc.page_size();
        let w = pw.round().max(1.0) as i32;
        let h = ph.round().max(1.0) as i32;
        let rgba = self.doc.render_page(w, h);
        let png_bytes = encode_uncompressed_png(w as u32, h as u32, &rgba);
        std::fs::write(path, png_bytes).map_err(|e| e.to_string())
    }
}

impl eframe::App for VectorDrawApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_shortcuts(ctx);

        // Top menu & toolbar
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("VectorDraw");
                ui.separator();

                if ui.button("New").clicked() {
                    let (pw, ph) = self.doc.page_size();
                    self.doc = Document::new(pw, ph);
                    self.selected_ids.clear();
                    self.pen_points.clear();
                    self.editing_nodes.clear();
                    self.dirty = true;
                    self.status_msg = "New document".to_string();
                }

                ui.menu_button("Page", |ui| {
                    if ui.button("HD 1280x720").clicked() {
                        self.doc.set_page_size(1280.0, 720.0);
                        self.dirty = true;
                        ui.close_menu();
                    }
                    if ui.button("FullHD 1920x1080").clicked() {
                        self.doc.set_page_size(1920.0, 1080.0);
                        self.dirty = true;
                        ui.close_menu();
                    }
                    if ui.button("A4 Portrait (794x1123)").clicked() {
                        self.doc.set_page_size(794.0, 1123.0);
                        self.dirty = true;
                        ui.close_menu();
                    }
                    if ui.button("Square 1024x1024").clicked() {
                        self.doc.set_page_size(1024.0, 1024.0);
                        self.dirty = true;
                        ui.close_menu();
                    }
                });

                ui.separator();
                if ui.add_enabled(self.doc.can_undo(), egui::Button::new("Undo")).clicked() {
                    self.doc.undo();
                    self.dirty = true;
                }
                if ui.add_enabled(self.doc.can_redo(), egui::Button::new("Redo")).clicked() {
                    self.doc.redo();
                    self.dirty = true;
                }

                ui.separator();
                if ui.button("-").clicked() {
                    self.zoom = (self.zoom / 1.25).clamp(0.1, 8.0);
                    self.dirty = true;
                }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.button("+").clicked() {
                    self.zoom = (self.zoom * 1.25).clamp(0.1, 8.0);
                    self.dirty = true;
                }
                if ui.button("100%").clicked() {
                    self.zoom = 1.0;
                    self.dirty = true;
                }

                ui.separator();
                if ui.checkbox(&mut self.show_grid, "Grid").changed() {
                    self.dirty = true;
                }
                ui.checkbox(&mut self.snap_to_grid, "Snap");
                ui.checkbox(&mut self.show_rulers, "Rulers");
                if ui.checkbox(&mut self.anti_alias, "AA").changed() {
                    self.dirty = true;
                }

                ui.separator();
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path)
                        .desired_width(130.0)
                        .hint_text("export.svg"),
                );
                ui.menu_button("Export", |ui| {
                    let base = self
                        .export_path
                        .trim_end_matches(".svg")
                        .trim_end_matches(".pdf")
                        .trim_end_matches(".png")
                        .trim_end_matches(".bmp")
                        .to_string();
                    if ui.button("Vector PDF (CMYK/RGB)").clicked() {
                        let p = format!("{}.pdf", base);
                        let bytes = export_pdf(&self.doc, self.use_cmyk);
                        match std::fs::write(&p, bytes) {
                            Ok(_) => self.status_msg = format!("Exported PDF ({}): {}", if self.use_cmyk { "CMYK" } else { "RGB" }, p),
                            Err(e) => self.status_msg = format!("PDF error: {}", e),
                        }
                        ui.close_menu();
                    }
                    if ui.button("SVG Vector").clicked() {
                        let p = format!("{}.svg", base);
                        match std::fs::write(&p, self.doc.export_svg()) {
                            Ok(_) => self.status_msg = format!("Exported SVG: {}", p),
                            Err(e) => self.status_msg = format!("SVG error: {}", e),
                        }
                        ui.close_menu();
                    }
                    if ui.button("PNG Image").clicked() {
                        let p = format!("{}.png", base);
                        match self.export_png(&p) {
                            Ok(_) => self.status_msg = format!("Exported PNG: {}", p),
                            Err(e) => self.status_msg = format!("PNG error: {}", e),
                        }
                        ui.close_menu();
                    }
                    if ui.button("BMP Image").clicked() {
                        let p = format!("{}.bmp", base);
                        let (pw, ph) = self.doc.page_size();
                        let w = pw.round().max(1.0) as u32;
                        let h = ph.round().max(1.0) as u32;
                        let rgba = self.doc.render_page(w as i32, h as i32);
                        match std::fs::write(&p, export_bmp(w, h, &rgba)) {
                            Ok(_) => self.status_msg = format!("Exported BMP: {}", p),
                            Err(e) => self.status_msg = format!("BMP error: {}", e),
                        }
                        ui.close_menu();
                    }
                });

                ui.menu_button("Import", |ui| {
                    ui.label("SVG file path:");
                    ui.text_edit_singleline(&mut self.import_svg_path);
                    if ui.button("Import SVG onto Canvas").clicked() {
                        match std::fs::read_to_string(&self.import_svg_path) {
                            Ok(svg_txt) => {
                                let n = import_svg(&mut self.doc, &svg_txt);
                                self.dirty = true;
                                self.status_msg = format!("Imported {} SVG shapes", n);
                            }
                            Err(e) => self.status_msg = format!("Import SVG error: {}", e),
                        }
                        ui.close_menu();
                    }
                });

                ui.separator();
                ui.checkbox(&mut self.use_cmyk, "CMYK");
                if ui.selectable_label(self.fonts_open, "Fonts").clicked() {
                    self.fonts_open = !self.fonts_open;
                }
                if ui.selectable_label(self.plugins_open, "Plugins / Mods").clicked() {
                    self.plugins_open = !self.plugins_open;
                    if self.plugins_open {
                        self.plugins_list = load_plugins(&self.plugins_dir);
                    }
                }
            });
        });

        // Bottom status bar
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "X: {:.1}  Y: {:.1}",
                    self.cursor_world.x, self.cursor_world.y
                ));
                ui.separator();
                ui.label(format!("Tool: {}", self.tool.label()));
                ui.separator();
                ui.label(format!(
                    "Selected: {} / {}",
                    self.selected_ids.len(),
                    self.doc.shapes().len()
                ));
                ui.separator();
                ui.label(&self.status_msg);
            });
        });

        // Left tool dock
        egui::SidePanel::left("tool_dock")
            .resizable(false)
            .default_width(66.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(4.0);
                        let tools = [
                            Tool::Select,
                            Tool::NodeEdit,
                            Tool::SmartPen,
                            Tool::Pen,
                            Tool::Rect,
                            Tool::Ellipse,
                            Tool::Star,
                            Tool::Line,
                            Tool::Text,
                            Tool::SmartFill,
                            Tool::FillBucket,
                            Tool::Eyedropper,
                            Tool::Pan,
                        ];
                        for t in tools {
                            let selected = self.tool == t;
                            let btn = egui::Button::new(t.short_icon())
                                .min_size(egui::vec2(54.0, 28.0))
                                .selected(selected);
                            if ui.add(btn).on_hover_text(t.label()).clicked() {
                                if self.tool == Tool::Pen && t != Tool::Pen {
                                    self.finish_pen_path();
                                }
                                self.tool = t;
                                if t == Tool::NodeEdit {
                                    self.refresh_editing_nodes();
                                }
                            }
                            ui.add_space(2.0);
                        }

                        ui.separator();
                        ui.label("Fill");
                        ui.color_edit_button_srgba(&mut self.default_fill);
                        ui.label("Stroke");
                        ui.color_edit_button_srgba(&mut self.default_stroke);
                    });
                });
            });

        // Far-right CorelDRAW Color Palette strip
        egui::SidePanel::right("color_palette")
            .resizable(false)
            .default_width(32.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(2.0);
                        let no_col_resp = ui
                            .add(egui::Button::new("X").min_size(egui::vec2(22.0, 18.0)))
                            .on_hover_text("L-Click: No Fill | R-Click: No Stroke");
                        if no_col_resp.clicked() {
                            self.apply_palette_color(egui::Color32::TRANSPARENT, false);
                        }
                        if no_col_resp.secondary_clicked() {
                            self.apply_palette_color(egui::Color32::TRANSPARENT, true);
                        }

                        let swatches = [
                            egui::Color32::BLACK,
                            egui::Color32::from_gray(64),
                            egui::Color32::from_gray(128),
                            egui::Color32::from_gray(192),
                            egui::Color32::WHITE,
                            egui::Color32::from_rgb(220, 38, 38),
                            egui::Color32::from_rgb(249, 115, 22),
                            egui::Color32::from_rgb(250, 204, 21),
                            egui::Color32::from_rgb(34, 197, 94),
                            egui::Color32::from_rgb(20, 184, 166),
                            egui::Color32::from_rgb(59, 130, 246),
                            egui::Color32::from_rgb(99, 102, 241),
                            egui::Color32::from_rgb(168, 85, 247),
                            egui::Color32::from_rgb(236, 72, 153),
                            egui::Color32::from_rgb(120, 53, 15),
                            egui::Color32::from_rgb(147, 197, 253),
                            egui::Color32::from_rgb(134, 239, 172),
                            egui::Color32::from_rgb(253, 224, 71),
                            egui::Color32::from_rgb(252, 165, 165),
                        ];
                        for c in swatches {
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(22.0, 18.0),
                                egui::Sense::click(),
                            );
                            ui.painter().rect_filled(rect, 2.0, c);
                            ui.painter().rect_stroke(
                                rect,
                                2.0,
                                egui::Stroke::new(1.0_f32, egui::Color32::from_gray(70)),
                            );
                            let resp = resp.on_hover_text("L-Click: Fill | R-Click: Stroke");
                            if resp.clicked() {
                                self.apply_palette_color(c, false);
                            }
                            if resp.secondary_clicked() {
                                self.apply_palette_color(c, true);
                            }
                            ui.add_space(1.0);
                        }
                    });
                });
            });

        // Right inspector + Object Manager
        egui::SidePanel::right("inspector")
            .default_width(270.0)
            .show(ctx, |ui| {
                ui.heading("Properties");
                ui.separator();

                if let Some(sel_id) = self.primary_selected() {
                    if let Some(mut shape) = self.doc.get_shape(sel_id) {
                        let mut changed = false;
                        let mut name = shape.name_str();
                        ui.horizontal(|ui| {
                            ui.label("Name:");
                            if ui.text_edit_singleline(&mut name).changed() {
                                shape.set_name(&name);
                                changed = true;
                            }
                        });

                        if shape.kind == ShapeKind::Text as i32 {
                            let mut txt = shape.text_str();
                            ui.horizontal(|ui| {
                                ui.label("Text:");
                                if ui.text_edit_singleline(&mut txt).changed() {
                                    shape.set_text(&txt);
                                    changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Font Size:");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut shape.font_size)
                                            .speed(0.5)
                                            .range(8.0..=200.0),
                                    )
                                    .changed();
                            });
                        }

                        egui::Grid::new("transform_grid")
                            .num_columns(4)
                            .spacing([6.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("X:");
                                changed |= ui
                                    .add(egui::DragValue::new(&mut shape.x).speed(1.0))
                                    .changed();
                                ui.label("Y:");
                                changed |= ui
                                    .add(egui::DragValue::new(&mut shape.y).speed(1.0))
                                    .changed();
                                ui.end_row();

                                ui.label("W:");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut shape.width)
                                            .speed(1.0)
                                            .range(1.0..=10000.0),
                                    )
                                    .changed();
                                ui.label("H:");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut shape.height)
                                            .speed(1.0)
                                            .range(1.0..=10000.0),
                                    )
                                    .changed();
                                ui.end_row();
                            });

                        ui.horizontal(|ui| {
                            ui.label("Rotation:");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut shape.rotation_deg)
                                        .speed(1.0)
                                        .suffix("°"),
                                )
                                .changed();
                        });

                        ui.horizontal(|ui| {
                            ui.label("Opacity:");
                            changed |= ui
                                .add(egui::Slider::new(&mut shape.opacity, 0.0..=1.0))
                                .changed();
                        });

                        if shape.kind == ShapeKind::Rect as i32 {
                            ui.horizontal(|ui| {
                                ui.label("Corner R:");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut shape.corner_radius)
                                            .speed(0.5)
                                            .range(0.0..=500.0),
                                    )
                                    .changed();
                            });
                        }

                        if shape.kind == ShapeKind::Star as i32 {
                            ui.horizontal(|ui| {
                                ui.label("Points:");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut shape.points_count)
                                            .range(3..=32),
                                    )
                                    .changed();
                                ui.label("Inner:");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut shape.inner_ratio)
                                            .speed(0.01)
                                            .range(0.1..=0.95),
                                    )
                                    .changed();
                            });
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("Fill Mode:");
                            let mut fk = shape.fill_kind;
                            egui::ComboBox::from_id_salt("fill_kind_cb")
                                .selected_text(match fk {
                                    1 => "Linear",
                                    2 => "Radial",
                                    _ => "Solid",
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut fk, 0, "Solid");
                                    ui.selectable_value(&mut fk, 1, "Linear");
                                    ui.selectable_value(&mut fk, 2, "Radial");
                                });
                            if fk != shape.fill_kind {
                                shape.fill_kind = fk;
                                changed = true;
                            }
                        });

                        let mut fill_col = shape.fill.to_egui();
                        let mut fill2_col = shape.fill_secondary.to_egui();
                        let mut stroke_col = shape.stroke.to_egui();
                        ui.horizontal(|ui| {
                            ui.label("Fill:");
                            if ui.color_edit_button_srgba(&mut fill_col).changed() {
                                shape.fill = VdColor::from_egui(fill_col);
                                changed = true;
                            }
                            if shape.fill_kind != 0 {
                                ui.label("To:");
                                if ui.color_edit_button_srgba(&mut fill2_col).changed() {
                                    shape.fill_secondary = VdColor::from_egui(fill2_col);
                                    changed = true;
                                }
                            }
                            ui.label("Stroke:");
                            if ui.color_edit_button_srgba(&mut stroke_col).changed() {
                                shape.stroke = VdColor::from_egui(stroke_col);
                                changed = true;
                            }
                        });

                        if self.use_cmyk {
                            let [mut c, mut m, mut y, mut k] =
                                rgb_to_cmyk(shape.fill.r, shape.fill.g, shape.fill.b);
                            let mut cmyk_changed = false;
                            ui.horizontal(|ui| {
                                ui.label("CMYK:");
                                cmyk_changed |= ui.add(egui::DragValue::new(&mut c).range(0.0..=100.0).prefix("C:").suffix("%")).changed();
                                cmyk_changed |= ui.add(egui::DragValue::new(&mut m).range(0.0..=100.0).prefix("M:").suffix("%")).changed();
                                cmyk_changed |= ui.add(egui::DragValue::new(&mut y).range(0.0..=100.0).prefix("Y:").suffix("%")).changed();
                                cmyk_changed |= ui.add(egui::DragValue::new(&mut k).range(0.0..=100.0).prefix("K:").suffix("%")).changed();
                            });
                            if cmyk_changed {
                                let (r, g, b) = cmyk_to_rgb(c, m, y, k);
                                shape.fill.r = r;
                                shape.fill.g = g;
                                shape.fill.b = b;
                                changed = true;
                            }
                        } else {
                            let mut r = shape.fill.r;
                            let mut g = shape.fill.g;
                            let mut b = shape.fill.b;
                            let mut rgb_changed = false;
                            ui.horizontal(|ui| {
                                ui.label("RGB:");
                                rgb_changed |= ui.add(egui::DragValue::new(&mut r).prefix("R:")).changed();
                                rgb_changed |= ui.add(egui::DragValue::new(&mut g).prefix("G:")).changed();
                                rgb_changed |= ui.add(egui::DragValue::new(&mut b).prefix("B:")).changed();
                            });
                            if rgb_changed {
                                shape.fill.r = r;
                                shape.fill.g = g;
                                shape.fill.b = b;
                                changed = true;
                            }
                        }

                        if shape.fill_kind == FillKind::LinearGradient as i32 {
                            ui.horizontal(|ui| {
                                ui.label("Grad Angle:");
                                changed |= ui
                                    .add(
                                        egui::DragValue::new(&mut shape.gradient_angle_deg)
                                            .speed(1.0)
                                            .suffix("°"),
                                    )
                                    .changed();
                            });
                        }

                        ui.horizontal(|ui| {
                            ui.label("Stroke W:");
                            changed |= ui
                                .add(
                                    egui::DragValue::new(&mut shape.stroke_width)
                                        .speed(0.2)
                                        .range(0.0..=100.0),
                                )
                                .changed();
                        });

                        if changed {
                            self.doc.update_shape(&shape);
                            self.dirty = true;
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Center Page").clicked() {
                                let (pw, ph) = self.doc.page_size();
                                self.doc.push_undo();
                                shape.x = (pw - shape.width) * 0.5;
                                shape.y = (ph - shape.height) * 0.5;
                                self.doc.update_shape(&shape);
                                self.dirty = true;
                            }
                            if shape.kind != ShapeKind::Path as i32
                                && shape.kind != ShapeKind::Text as i32
                                && ui.button("To Curves").clicked()
                            {
                                self.doc.push_undo();
                                if self.doc.convert_to_curves(sel_id) {
                                    self.tool = Tool::NodeEdit;
                                    self.refresh_editing_nodes();
                                    self.dirty = true;
                                    self.status_msg = "Converted to editable curves".to_string();
                                }
                            }
                        });

                        ui.horizontal(|ui| {
                            if ui.button("Front").clicked() {
                                self.doc.push_undo();
                                self.doc.bring_to_front(sel_id);
                                self.dirty = true;
                            }
                            if ui.button("Up").clicked() {
                                self.doc.push_undo();
                                self.doc.move_up(sel_id);
                                self.dirty = true;
                            }
                            if ui.button("Down").clicked() {
                                self.doc.push_undo();
                                self.doc.move_down(sel_id);
                                self.dirty = true;
                            }
                            if ui.button("Back").clicked() {
                                self.doc.push_undo();
                                self.doc.send_to_back(sel_id);
                                self.dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Duplicate").clicked() {
                                self.doc.push_undo();
                                let nid = self.doc.duplicate_shape(sel_id);
                                if nid > 0 {
                                    self.selected_ids = vec![nid];
                                    self.dirty = true;
                                }
                            }
                            if ui.button("Delete").clicked() {
                                self.doc.push_undo();
                                self.doc.remove_shape(sel_id);
                                self.selected_ids.retain(|&id| id != sel_id);
                                self.dirty = true;
                            }
                        });
                    }
                } else {
                    ui.label("Select an object or draw with Smart Pen (I).");
                }

                ui.add_space(8.0);
                ui.heading("Object Manager");
                ui.separator();

                let shapes = self.doc.shapes();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for mut s in shapes.into_iter().rev() {
                        let is_sel = self.selected_ids.contains(&s.id);
                        ui.horizontal(|ui| {
                            let vis_label = if s.visible != 0 { "V" } else { "-" };
                            if ui.small_button(vis_label).clicked() {
                                s.visible = if s.visible != 0 { 0 } else { 1 };
                                self.doc.update_shape(&s);
                                self.dirty = true;
                            }
                            let lock_label = if s.locked != 0 { "L" } else { "U" };
                            if ui.small_button(lock_label).clicked() {
                                s.locked = if s.locked != 0 { 0 } else { 1 };
                                self.doc.update_shape(&s);
                                self.dirty = true;
                            }
                            if ui.selectable_label(is_sel, s.name_str()).clicked() {
                                self.selected_ids = vec![s.id];
                                if self.tool == Tool::NodeEdit {
                                    self.refresh_editing_nodes();
                                }
                            }
                        });
                    }
                });
            });

        // Center vector canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let full_rect = ui.available_rect_before_wrap();
                let ruler_sz = if self.show_rulers { 20.0 } else { 0.0 };
                let rect = egui::Rect::from_min_max(
                    full_rect.min + egui::vec2(ruler_sz, ruler_sz),
                    full_rect.max,
                );

                let vp_w = (rect.width().max(1.0) as i32).max(1);
                let vp_h = (rect.height().max(1.0) as i32).max(1);

                if (vp_w, vp_h) != self.last_vp_size {
                    self.last_vp_size = (vp_w, vp_h);
                    self.rgba_buffer.resize((vp_w * vp_h * 4) as usize, 0);
                    self.dirty = true;
                }

                if self.dirty {
                    let params = VdRenderParams {
                        view_offset_x: self.view_offset.x,
                        view_offset_y: self.view_offset.y,
                        zoom: self.zoom,
                        viewport_width: vp_w,
                        viewport_height: vp_h,
                        show_grid: if self.show_grid { 1 } else { 0 },
                        grid_size: self.grid_size,
                        anti_alias: if self.anti_alias { 1 } else { 0 },
                    };
                    self.doc.render(&params, &mut self.rgba_buffer);

                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [vp_w as usize, vp_h as usize],
                        &self.rgba_buffer,
                    );
                    if let Some(tex) = &mut self.canvas_texture {
                        tex.set(image, egui::TextureOptions::LINEAR);
                    } else {
                        self.canvas_texture = Some(ctx.load_texture(
                            "vd_canvas",
                            image,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    self.dirty = false;
                }

                if let Some(tex) = &self.canvas_texture {
                    ui.painter().image(
                        tex.id(),
                        rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                }

                let response = ui.interact(
                    rect,
                    ui.id().with("canvas_interact"),
                    egui::Sense::click_and_drag(),
                );

                // Pointer hover & wheel zoom
                if let Some(pos) = response.hover_pos() {
                    self.cursor_world = self.screen_to_world(rect, pos);
                    let scroll = ctx.input(|i| i.raw_scroll_delta.y);
                    if scroll.abs() > 0.1 {
                        let before = self.screen_to_world(rect, pos);
                        let factor = if scroll > 0.0 { 1.12 } else { 1.0 / 1.12 };
                        self.zoom = (self.zoom * factor).clamp(0.1, 8.0);
                        let after = self.screen_to_world(rect, pos);
                        self.view_offset += before - after;
                        self.dirty = true;
                    }
                }

                // Middle-click pan
                if ctx.input(|i| i.pointer.middle_down()) {
                    let delta = ctx.input(|i| i.pointer.delta());
                    if delta != egui::Vec2::ZERO {
                        self.view_offset -= delta / self.zoom;
                        self.dirty = true;
                    }
                }

                // Single click tools (Text, SmartFill, FillBucket, Eyedropper, Pen)
                if response.clicked_by(egui::PointerButton::Primary) {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let wp = self.screen_to_world(rect, pos);
                        match self.tool {
                            Tool::Pen => {
                                let sp = self.snap_pos(wp);
                                self.pen_points.push(VdVec2 { x: sp.x, y: sp.y });
                            }
                            Tool::Text => {
                                self.doc.push_undo();
                                let mut t = VdShapeInfo {
                                    kind: ShapeKind::Text as i32,
                                    x: wp.x,
                                    y: wp.y,
                                    width: 240.0,
                                    height: 44.0,
                                    font_size: 32.0,
                                    fill: VdColor::from_egui(self.default_fill),
                                    ..Default::default()
                                };
                                t.set_name("Text");
                                t.set_text("NEW TEXT");
                                let id = self.doc.add_shape(&t);
                                self.selected_ids = vec![id];
                                self.dirty = true;
                                self.status_msg = "Added text (edit in Properties)".to_string();
                            }
                            Tool::SmartFill => {
                                if let Some(id) = self.doc.smart_fill(
                                    wp.x,
                                    wp.y,
                                    VdColor::from_egui(self.default_fill),
                                    VdColor::from_egui(self.default_stroke),
                                    self.default_stroke_width,
                                ) {
                                    self.selected_ids = vec![id];
                                    self.dirty = true;
                                    self.status_msg = "Smart Fill created vector region".to_string();
                                } else {
                                    self.status_msg = "Smart Fill: click inside artboard/region".to_string();
                                }
                            }
                            Tool::FillBucket => {
                                if let Some(hit) = self.doc.hit_test(wp.x, wp.y, 6.0 / self.zoom) {
                                    if let Some(mut s) = self.doc.get_shape(hit) {
                                        self.doc.push_undo();
                                        s.fill = VdColor::from_egui(self.default_fill);
                                        s.fill_secondary = VdColor::from_egui(self.default_fill_secondary);
                                        s.fill_kind = self.default_fill_kind as i32;
                                        self.doc.update_shape(&s);
                                        self.selected_ids = vec![hit];
                                        self.dirty = true;
                                        self.status_msg = "Applied fill".to_string();
                                    }
                                }
                            }
                            Tool::Eyedropper => {
                                if let Some(hit) = self.doc.hit_test(wp.x, wp.y, 6.0 / self.zoom) {
                                    if let Some(s) = self.doc.get_shape(hit) {
                                        self.default_fill = s.fill.to_egui();
                                        self.default_stroke = s.stroke.to_egui();
                                        self.status_msg = "Sampled color from object".to_string();
                                    }
                                }
                            }
                            Tool::Select => {
                                let shift = ctx.input(|i| i.modifiers.shift);
                                let hit = self.doc.hit_test(wp.x, wp.y, 6.0 / self.zoom);
                                if let Some(id) = hit {
                                    if shift {
                                        if let Some(idx) = self.selected_ids.iter().position(|&x| x == id) {
                                            self.selected_ids.remove(idx);
                                        } else {
                                            self.selected_ids.push(id);
                                        }
                                    } else {
                                        self.selected_ids = vec![id];
                                    }
                                } else if !shift {
                                    self.selected_ids.clear();
                                }
                            }
                            _ => {}
                        }
                    }
                }

                if self.tool == Tool::Pen && (response.secondary_clicked() || response.double_clicked()) {
                    self.finish_pen_path();
                }

                // Drag start
                if response.drag_started_by(egui::PointerButton::Primary) {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let wp = self.screen_to_world(rect, pos);
                        self.drag_start_world = self.snap_pos(wp);
                        self.drag_current_world = self.drag_start_world;

                        match self.tool {
                            Tool::Pan => self.drag_mode = DragMode::Panning,
                            Tool::SmartPen => {
                                self.drag_mode = DragMode::SmartDrawing;
                                self.smart_points.clear();
                                self.smart_points.push(VdVec2 { x: wp.x, y: wp.y });
                            }
                            Tool::NodeEdit => {
                                let mut hit_node = None;
                                for (idx, np) in self.editing_nodes.iter().enumerate() {
                                    let sp = self.world_to_screen(rect, egui::pos2(np.x, np.y));
                                    if pos.distance(sp) <= 9.0 {
                                        hit_node = Some(idx);
                                        break;
                                    }
                                }
                                if let Some(idx) = hit_node {
                                    self.drag_mode = DragMode::DraggingNode(idx);
                                    if let Some(id) = self.primary_selected() {
                                        if let Some(s) = self.doc.get_shape(id) {
                                            self.drag_start_shapes = vec![s];
                                        }
                                    }
                                } else if let Some(hit) = self.doc.hit_test(wp.x, wp.y, 6.0 / self.zoom) {
                                    self.selected_ids = vec![hit];
                                    self.refresh_editing_nodes();
                                }
                            }
                            Tool::Select => {
                                let mut handle_hit = None;
                                if self.selected_ids.len() == 1 {
                                    if let Some(shape) = self.doc.get_shape(self.selected_ids[0]) {
                                        let sx0 = shape.x;
                                        let sy0 = shape.y;
                                        let sx1 = shape.x + shape.width;
                                        let sy1 = shape.y + shape.height;
                                        let cx = (sx0 + sx1) * 0.5;
                                        let cy = (sy0 + sy1) * 0.5;
                                        let rot_handle = self.world_to_screen(
                                            rect,
                                            egui::pos2(cx, sy0 - 24.0 / self.zoom),
                                        );
                                        if pos.distance(rot_handle) <= 9.0 {
                                            self.drag_mode = DragMode::RotatingShape;
                                            self.drag_start_shapes = vec![shape];
                                            handle_hit = Some(99);
                                        } else {
                                            let pts = [
                                                egui::pos2(sx0, sy0),
                                                egui::pos2(cx, sy0),
                                                egui::pos2(sx1, sy0),
                                                egui::pos2(sx1, cy),
                                                egui::pos2(sx1, sy1),
                                                egui::pos2(cx, sy1),
                                                egui::pos2(sx0, sy1),
                                                egui::pos2(sx0, cy),
                                            ];
                                            for (idx, p) in pts.iter().enumerate() {
                                                let sp = self.world_to_screen(rect, *p);
                                                if pos.distance(sp) <= 8.0 {
                                                    self.drag_mode = DragMode::ResizingHandle(idx);
                                                    self.drag_start_shapes = vec![shape];
                                                    handle_hit = Some(idx);
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }

                                if handle_hit.is_none() {
                                    let hit = self.doc.hit_test(wp.x, wp.y, 6.0 / self.zoom);
                                    if let Some(id) = hit {
                                        if !self.selected_ids.contains(&id) {
                                            self.selected_ids = vec![id];
                                        }
                                        self.drag_start_shapes = self
                                            .selected_ids
                                            .iter()
                                            .filter_map(|&sid| self.doc.get_shape(sid))
                                            .collect();
                                        self.drag_mode = DragMode::MovingShape;
                                    } else {
                                        self.selected_ids.clear();
                                        self.drag_mode = DragMode::MarqueeSelect;
                                    }
                                }
                            }
                            Tool::Rect | Tool::Ellipse | Tool::Star | Tool::Line => {
                                self.drag_mode = DragMode::DrawingShape;
                            }
                            _ => {}
                        }
                    }
                }

                // Dragging
                if response.dragged_by(egui::PointerButton::Primary) {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let raw_wp = self.screen_to_world(rect, pos);
                        let wp = self.snap_pos(raw_wp);
                        self.drag_current_world = wp;
                        let delta = wp - self.drag_start_world;

                        match self.drag_mode {
                            DragMode::Panning => {
                                let sdelta = response.drag_delta();
                                self.view_offset -= sdelta / self.zoom;
                                self.dirty = true;
                            }
                            DragMode::SmartDrawing => {
                                let add = self.smart_points.last().map_or(true, |last| {
                                    (last.x - raw_wp.x).hypot(last.y - raw_wp.y) >= 3.0
                                });
                                if add {
                                    self.smart_points.push(VdVec2 {
                                        x: raw_wp.x,
                                        y: raw_wp.y,
                                    });
                                }
                            }
                            DragMode::MovingShape => {
                                for s_orig in &self.drag_start_shapes {
                                    let mut s = *s_orig;
                                    s.x += delta.x;
                                    s.y += delta.y;
                                    self.doc.update_shape(&s);
                                }
                                self.dirty = true;
                            }
                            DragMode::ResizingHandle(idx) => {
                                if let Some(s_orig) = self.drag_start_shapes.first() {
                                    let mut s = *s_orig;
                                    let mut x0 = s.x;
                                    let mut y0 = s.y;
                                    let mut x1 = s.x + s.width;
                                    let mut y1 = s.y + s.height;
                                    match idx {
                                        0 => { x0 += delta.x; y0 += delta.y; }
                                        1 => { y0 += delta.y; }
                                        2 => { x1 += delta.x; y0 += delta.y; }
                                        3 => { x1 += delta.x; }
                                        4 => { x1 += delta.x; y1 += delta.y; }
                                        5 => { y1 += delta.y; }
                                        6 => { x0 += delta.x; y1 += delta.y; }
                                        7 => { x0 += delta.x; }
                                        _ => {}
                                    }
                                    s.x = x0.min(x1);
                                    s.y = y0.min(y1);
                                    s.width = (x1 - x0).abs().max(4.0);
                                    s.height = (y1 - y0).abs().max(4.0);
                                    self.doc.update_shape(&s);
                                    self.dirty = true;
                                }
                            }
                            DragMode::RotatingShape => {
                                if let Some(s_orig) = self.drag_start_shapes.first() {
                                    let mut s = *s_orig;
                                    let cx = s.x + s.width * 0.5;
                                    let cy = s.y + s.height * 0.5;
                                    s.rotation_deg = (wp.y - cy).atan2(wp.x - cx).to_degrees() + 90.0;
                                    self.doc.update_shape(&s);
                                    self.dirty = true;
                                }
                            }
                            DragMode::DraggingNode(nidx) => {
                                if let Some(id) = self.primary_selected() {
                                    if nidx < self.editing_nodes.len() {
                                        self.editing_nodes[nidx] = VdVec2 { x: wp.x, y: wp.y };
                                        self.doc.set_path_nodes(id, &self.editing_nodes);
                                        self.dirty = true;
                                    }
                                }
                            }
                            DragMode::MarqueeSelect | DragMode::DrawingShape | DragMode::None => {}
                        }
                    }
                }

                // Drag stop
                if response.drag_stopped() {
                    match self.drag_mode {
                        DragMode::MovingShape
                        | DragMode::ResizingHandle(_)
                        | DragMode::RotatingShape
                        | DragMode::DraggingNode(_) => {
                            if !self.drag_start_shapes.is_empty() {
                                let cur_shapes: Vec<VdShapeInfo> = self
                                    .drag_start_shapes
                                    .iter()
                                    .filter_map(|s| self.doc.get_shape(s.id))
                                    .collect();
                                for orig in &self.drag_start_shapes {
                                    self.doc.update_shape(orig);
                                }
                                self.doc.push_undo();
                                for cur in &cur_shapes {
                                    self.doc.update_shape(cur);
                                }
                            }
                        }
                        DragMode::MarqueeSelect => {
                            let a = self.drag_start_world;
                            let b = self.drag_current_world;
                            self.selected_ids = self.doc.query_rect(a.x, a.y, b.x, b.y);
                            self.status_msg = format!("Selected {} objects", self.selected_ids.len());
                        }
                        DragMode::SmartDrawing => {
                            if self.smart_points.len() >= 2 {
                                let res = recognize_smart_stroke(&self.smart_points);
                                let pat = SmartPattern::from_i32(res.pattern);
                                self.doc.push_undo();
                                let mut info = VdShapeInfo {
                                    x: res.x,
                                    y: res.y,
                                    width: res.width,
                                    height: res.height,
                                    fill: VdColor::from_egui(self.default_fill),
                                    fill_secondary: VdColor::from_egui(self.default_fill_secondary),
                                    fill_kind: self.default_fill_kind as i32,
                                    stroke: VdColor::from_egui(self.default_stroke),
                                    stroke_width: self.default_stroke_width,
                                    ..Default::default()
                                };
                                match pat {
                                    SmartPattern::Line => {
                                        info.kind = ShapeKind::Line as i32;
                                        info.fill = VdColor::rgba(0, 0, 0, 0);
                                        info.fill_kind = FillKind::Solid as i32;
                                        info.stroke_width = self.default_stroke_width.max(2.5);
                                        info.set_name("Smart Line");
                                    }
                                    SmartPattern::Square => {
                                        info.kind = ShapeKind::Rect as i32;
                                        info.set_name("Smart Square");
                                    }
                                    SmartPattern::Rect => {
                                        info.kind = ShapeKind::Rect as i32;
                                        info.set_name("Smart Rect");
                                    }
                                    SmartPattern::Circle => {
                                        info.kind = ShapeKind::Ellipse as i32;
                                        info.set_name("Smart Circle");
                                    }
                                }
                                let id = self.doc.add_shape(&info);
                                self.selected_ids = vec![id];
                                self.dirty = true;
                                self.status_msg = format!(
                                    "Smart Pen: {} ({:.0}%)",
                                    pat.display_name(),
                                    res.confidence * 100.0
                                );
                            }
                            self.smart_points.clear();
                        }
                        DragMode::DrawingShape => {
                            let a = self.drag_start_world;
                            let b = self.drag_current_world;
                            let w = (b.x - a.x).abs();
                            let h = (b.y - a.y).abs();
                            if w > 3.0 || h > 3.0 {
                                self.doc.push_undo();
                                let kind = match self.tool {
                                    Tool::Rect => ShapeKind::Rect,
                                    Tool::Ellipse => ShapeKind::Ellipse,
                                    Tool::Star => ShapeKind::Star,
                                    Tool::Line => ShapeKind::Line,
                                    _ => ShapeKind::Rect,
                                };
                                let info = if kind == ShapeKind::Line {
                                    VdShapeInfo {
                                        kind: kind as i32,
                                        x: a.x,
                                        y: a.y,
                                        width: b.x - a.x,
                                        height: b.y - a.y,
                                        fill: VdColor::rgba(0, 0, 0, 0),
                                        stroke: VdColor::from_egui(self.default_stroke),
                                        stroke_width: self.default_stroke_width.max(2.0),
                                        ..Default::default()
                                    }
                                } else {
                                    VdShapeInfo {
                                        kind: kind as i32,
                                        x: a.x.min(b.x),
                                        y: a.y.min(b.y),
                                        width: w.max(4.0),
                                        height: h.max(4.0),
                                        fill: VdColor::from_egui(self.default_fill),
                                        fill_secondary: VdColor::from_egui(self.default_fill_secondary),
                                        fill_kind: self.default_fill_kind as i32,
                                        stroke: VdColor::from_egui(self.default_stroke),
                                        stroke_width: self.default_stroke_width,
                                        ..Default::default()
                                    }
                                };
                                let id = self.doc.add_shape(&info);
                                self.selected_ids = vec![id];
                                self.dirty = true;
                            }
                        }
                        _ => {}
                    }
                    self.drag_mode = DragMode::None;
                    self.drag_start_shapes.clear();
                }

                // Canvas Overlays
                let painter = ui.painter_at(rect);

                if self.drag_mode == DragMode::DrawingShape || self.drag_mode == DragMode::MarqueeSelect {
                    let p0 = self.world_to_screen(rect, self.drag_start_world);
                    let p1 = self.world_to_screen(rect, self.drag_current_world);
                    let preview_rect = egui::Rect::from_two_pos(p0, p1);
                    let col = if self.drag_mode == DragMode::MarqueeSelect {
                        egui::Color32::from_rgba_unmultiplied(0, 145, 255, 35)
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    if col != egui::Color32::TRANSPARENT {
                        painter.rect_filled(preview_rect, 0.0, col);
                    }
                    painter.rect_stroke(
                        preview_rect,
                        0.0,
                        egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(0, 170, 255)),
                    );
                }

                if !self.smart_points.is_empty() {
                    let pts: Vec<egui::Pos2> = self
                        .smart_points
                        .iter()
                        .map(|p| self.world_to_screen(rect, egui::pos2(p.x, p.y)))
                        .collect();
                    for w in pts.windows(2) {
                        painter.line_segment(
                            [w[0], w[1]],
                            egui::Stroke::new(2.5_f32, egui::Color32::from_rgb(255, 140, 0)),
                        );
                    }
                }

                if !self.pen_points.is_empty() {
                    let screen_pts: Vec<egui::Pos2> = self
                        .pen_points
                        .iter()
                        .map(|p| self.world_to_screen(rect, egui::pos2(p.x, p.y)))
                        .collect();
                    for w in screen_pts.windows(2) {
                        painter.line_segment(
                            [w[0], w[1]],
                            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(0, 180, 255)),
                        );
                    }
                    for p in &screen_pts {
                        painter.circle_filled(*p, 4.0, egui::Color32::WHITE);
                        painter.circle_stroke(
                            *p,
                            4.0,
                            egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(0, 120, 220)),
                        );
                    }
                }

                // Node editor overlay
                if self.tool == Tool::NodeEdit && !self.editing_nodes.is_empty() {
                    for np in &self.editing_nodes {
                        let sp = self.world_to_screen(rect, egui::pos2(np.x, np.y));
                        let nrect = egui::Rect::from_center_size(sp, egui::vec2(8.0, 8.0));
                        painter.rect_filled(nrect, 0.0, egui::Color32::from_rgb(255, 220, 0));
                        painter.rect_stroke(
                            nrect,
                            0.0,
                            egui::Stroke::new(1.5_f32, egui::Color32::BLACK),
                        );
                    }
                }

                // Selection boxes
                let accent = egui::Color32::from_rgb(0, 145, 255);
                for &sel_id in &self.selected_ids {
                    if let Some(s) = self.doc.get_shape(sel_id) {
                        let p0 = self.world_to_screen(rect, egui::pos2(s.x, s.y));
                        let p1 = self.world_to_screen(rect, egui::pos2(s.x + s.width, s.y + s.height));
                        let sel_rect = egui::Rect::from_two_pos(p0, p1);
                        painter.rect_stroke(sel_rect, 0.0, egui::Stroke::new(1.5_f32, accent));

                        if self.selected_ids.len() == 1 && self.tool == Tool::Select {
                            let handles = [
                                sel_rect.left_top(),
                                egui::pos2(sel_rect.center().x, sel_rect.top()),
                                sel_rect.right_top(),
                                egui::pos2(sel_rect.right(), sel_rect.center().y),
                                sel_rect.right_bottom(),
                                egui::pos2(sel_rect.center().x, sel_rect.bottom()),
                                sel_rect.left_bottom(),
                                egui::pos2(sel_rect.left(), sel_rect.center().y),
                            ];
                            for h in handles {
                                let hrect = egui::Rect::from_center_size(h, egui::vec2(8.0, 8.0));
                                painter.rect_filled(hrect, 1.0, egui::Color32::WHITE);
                                painter.rect_stroke(hrect, 1.0, egui::Stroke::new(1.5_f32, accent));
                            }
                            let top_mid = egui::pos2(sel_rect.center().x, sel_rect.top());
                            let rot_pos = egui::pos2(sel_rect.center().x, sel_rect.top() - 24.0);
                            painter.line_segment([top_mid, rot_pos], egui::Stroke::new(1.2_f32, accent));
                            painter.circle_filled(rot_pos, 5.0, egui::Color32::WHITE);
                            painter.circle_stroke(rot_pos, 5.0, egui::Stroke::new(1.5_f32, accent));
                        }
                    }
                }

                // Rulers
                if self.show_rulers {
                    let rp = ui.painter_at(full_rect);
                    let r_bg = egui::Color32::from_rgb(35, 37, 41);
                    let r_fg = egui::Color32::from_rgb(175, 180, 190);
                    let top_r = egui::Rect::from_min_max(
                        egui::pos2(rect.left(), full_rect.top()),
                        egui::pos2(rect.right(), rect.top()),
                    );
                    let left_r = egui::Rect::from_min_max(
                        egui::pos2(full_rect.left(), rect.top()),
                        egui::pos2(rect.left(), rect.bottom()),
                    );
                    let corner_r = egui::Rect::from_min_max(full_rect.min, rect.min);
                    rp.rect_filled(top_r, 0.0, r_bg);
                    rp.rect_filled(left_r, 0.0, r_bg);
                    rp.rect_filled(corner_r, 0.0, r_bg);

                    let step = 100.0_f32;
                    let w_start = (self.screen_to_world(rect, rect.min).x / step).floor() * step;
                    let w_end = self.screen_to_world(rect, rect.max).x;
                    let mut wx = w_start;
                    while wx <= w_end {
                        let sx = self.world_to_screen(rect, egui::pos2(wx, 0.0)).x;
                        if sx >= rect.left() && sx <= rect.right() {
                            rp.line_segment(
                                [egui::pos2(sx, rect.top() - 6.0), egui::pos2(sx, rect.top())],
                                egui::Stroke::new(1.0_f32, r_fg),
                            );
                            rp.text(
                                egui::pos2(sx + 2.0, full_rect.top() + 2.0),
                                egui::Align2::LEFT_TOP,
                                format!("{:.0}", wx),
                                egui::FontId::monospace(9.0),
                                r_fg,
                            );
                        }
                        wx += step;
                    }

                    let wy_start = (self.screen_to_world(rect, rect.min).y / step).floor() * step;
                    let wy_end = self.screen_to_world(rect, rect.max).y;
                    let mut wy = wy_start;
                    while wy <= wy_end {
                        let sy = self.world_to_screen(rect, egui::pos2(0.0, wy)).y;
                        if sy >= rect.top() && sy <= rect.bottom() {
                            rp.line_segment(
                                [egui::pos2(rect.left() - 6.0, sy), egui::pos2(rect.left(), sy)],
                                egui::Stroke::new(1.0_f32, r_fg),
                            );
                            rp.text(
                                egui::pos2(full_rect.left() + 2.0, sy + 2.0),
                                egui::Align2::LEFT_TOP,
                                format!("{:.0}", wy),
                                egui::FontId::monospace(9.0),
                                r_fg,
                            );
                        }
                        wy += step;
                    }
                }
            });

        if self.plugins_open {
            let mut open = self.plugins_open;
            let mut run_code: Option<String> = None;
            let mut reload_plugins = false;

            egui::Window::new("Plugins & Mods (.vdmod)")
                .open(&mut open)
                .default_width(520.0)
                .default_height(420.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Folder: ./plugins/");
                        if ui.button("Reload").clicked() {
                            reload_plugins = true;
                        }
                    });
                    ui.separator();

                    ui.label("Installed Plugins:");
                    ui.horizontal_wrapped(|ui| {
                        for p in &self.plugins_list {
                            if ui.button(format!("Run: {}", p.name)).clicked() {
                                run_code = Some(p.code.clone());
                            }
                            if ui.small_button("Edit").clicked() {
                                self.plugin_editor_name = p.name.clone();
                                self.plugin_editor_code = p.code.clone();
                            }
                        }
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Mod Name:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.plugin_editor_name)
                                .desired_width(180.0),
                        );
                        if ui.button("Run Script").clicked() {
                            run_code = Some(self.plugin_editor_code.clone());
                        }
                        if ui.button("Save to plugins/").clicked() {
                            let fname = format!(
                                "{}.vdmod",
                                self.plugin_editor_name
                                    .trim()
                                    .trim_end_matches(".vdmod")
                            );
                            let path = self.plugins_dir.join(fname);
                            match std::fs::write(&path, &self.plugin_editor_code) {
                                Ok(_) => {
                                    self.status_msg = format!("Saved plugin: {}", path.display());
                                    reload_plugins = true;
                                }
                                Err(e) => {
                                    self.status_msg = format!("Save plugin error: {}", e);
                                }
                            }
                        }
                    });

                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.plugin_editor_code)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(12),
                        );
                    });
                });

            self.plugins_open = open;
            if reload_plugins {
                self.plugins_list = load_plugins(&self.plugins_dir);
            }
            if let Some(code) = run_code {
                match execute_plugin_script(&mut self.doc, &mut self.selected_ids, &code) {
                    Ok(n) => {
                        self.dirty = true;
                        self.status_msg = format!("Plugin executed: created {} objects", n);
                    }
                    Err(e) => {
                        self.status_msg = format!("Plugin error: {}", e);
                    }
                }
            }
        }

        if self.fonts_open {
            let mut open = self.fonts_open;
            egui::Window::new("Fonts & Code Font Studio")
                .open(&mut open)
                .default_width(540.0)
                .default_height(460.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Import .ttf / .otf:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.font_import_path)
                                .desired_width(240.0),
                        );
                        if ui.button("Import Font").clicked() {
                            let p = PathBuf::from(self.font_import_path.trim());
                            match self.font_registry.import_ttf_file(&p) {
                                Ok(name) => {
                                    self.selected_font_idx = self.font_registry.fonts.len().saturating_sub(1);
                                    self.status_msg = format!("Imported font: {}", name);
                                }
                                Err(e) => self.status_msg = format!("Font import error: {}", e),
                            }
                        }
                        if ui.button("Reload ./fonts/").clicked() {
                            self.font_registry.reload();
                        }
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("Active Font:");
                        let cur_name = self
                            .font_registry
                            .fonts
                            .get(self.selected_font_idx)
                            .map(|f| f.name().to_string())
                            .unwrap_or_else(|| "None".to_string());
                        egui::ComboBox::from_id_salt("font_select_cb")
                            .selected_text(cur_name)
                            .show_ui(ui, |ui| {
                                for (i, f) in self.font_registry.fonts.iter().enumerate() {
                                    ui.selectable_value(&mut self.selected_font_idx, i, f.name());
                                }
                            });

                        ui.label("Size:");
                        ui.add(egui::DragValue::new(&mut self.font_stamp_size).range(10.0..=200.0));
                    });

                    ui.horizontal(|ui| {
                        ui.label("Text:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.font_stamp_text)
                                .desired_width(240.0),
                        );
                        if ui.button("Stamp Vector Text on Canvas").clicked() {
                            let n = self.font_registry.stamp_text_as_vectors(
                                &mut self.doc,
                                self.selected_font_idx,
                                &self.font_stamp_text,
                                120.0,
                                200.0,
                                self.font_stamp_size,
                                VdColor::from_egui(self.default_fill),
                            );
                            if n > 0 {
                                self.dirty = true;
                                self.status_msg = format!("Stamped {} vector glyph paths", n);
                            } else {
                                self.status_msg = "No glyphs stamped (check font/text)".to_string();
                            }
                        }
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.heading("Create Font via Code (.vdfont)");
                        if ui.button("Compile & Save Font").clicked() {
                            match self.font_registry.save_and_register_code_font(&self.font_code_editor) {
                                Ok(name) => {
                                    if let Some(idx) = self.font_registry.fonts.iter().position(|f| f.name() == name) {
                                        self.selected_font_idx = idx;
                                    }
                                    self.status_msg = format!("Compiled custom font: {}", name);
                                }
                                Err(e) => self.status_msg = format!("Font code error: {}", e),
                            }
                        }
                    });
                    ui.label("Commands: font \"Name\", glyph 'A' { line(x0,y0,x1,y1); rect(x,y,w,h); circle(cx,cy,r); }");

                    egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.font_code_editor)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(12),
                        );
                    });
                });
            self.fonts_open = open;
        }
    }
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let mut crc_buf = Vec::with_capacity(4 + data.len());
    crc_buf.extend_from_slice(tag);
    crc_buf.extend_from_slice(data);
    out.extend_from_slice(&crc32(&crc_buf).to_be_bytes());
}

fn encode_uncompressed_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // RGBA
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    write_png_chunk(&mut out, b"IHDR", &ihdr);

    let row_bytes = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0); // filter type 0
        raw.extend_from_slice(&rgba[y * row_bytes..(y + 1) * row_bytes]);
    }

    let mut zlib = Vec::new();
    zlib.push(0x78);
    zlib.push(0x01);
    let mut offset = 0;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65535);
        let is_final = if offset + chunk_len >= raw.len() { 1 } else { 0 };
        zlib.push(is_final);
        let len_u16 = chunk_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    write_png_chunk(&mut out, b"IDAT", &zlib);
    write_png_chunk(&mut out, b"IEND", &[]);
    out
}
