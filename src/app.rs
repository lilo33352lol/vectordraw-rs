use crate::ffi::{Document, ShapeKind, VdColor, VdRenderParams, VdShapeInfo, VdVec2};
use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Pen,
    Rect,
    Ellipse,
    Star,
    Line,
    Pan,
}

impl Tool {
    fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select (V)",
            Tool::Pen => "Pen (P)",
            Tool::Rect => "Rect (R)",
            Tool::Ellipse => "Ellipse (E)",
            Tool::Star => "Star (S)",
            Tool::Line => "Line (L)",
            Tool::Pan => "Pan (H)",
        }
    }

    fn short_icon(self) -> &'static str {
        match self {
            Tool::Select => "Sel",
            Tool::Pen => "Pen",
            Tool::Rect => "Rect",
            Tool::Ellipse => "Oval",
            Tool::Star => "Star",
            Tool::Line => "Line",
            Tool::Pan => "Pan",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragMode {
    None,
    Panning,
    MovingShape,
    ResizingHandle(usize), // 0..8: TL, T, TR, R, BR, B, BL, L
    RotatingShape,
    DrawingShape,
}

pub struct VectorDrawApp {
    doc: Document,
    tool: Tool,
    selected_id: Option<u64>,

    // Camera
    view_offset: egui::Vec2,
    zoom: f32,
    show_grid: bool,
    snap_to_grid: bool,
    grid_size: f32,

    // Default style for new shapes
    default_fill: egui::Color32,
    default_stroke: egui::Color32,
    default_stroke_width: f32,

    // Interaction state
    drag_mode: DragMode,
    drag_start_world: egui::Pos2,
    drag_start_shape: Option<VdShapeInfo>,
    drag_current_world: egui::Pos2,
    pen_points: Vec<VdVec2>,

    // Render cache
    canvas_texture: Option<egui::TextureHandle>,
    rgba_buffer: Vec<u8>,
    last_vp_size: (i32, i32),
    dirty: bool,

    // Export modal / status
    export_path: String,
    status_msg: String,
    cursor_world: egui::Pos2,
}

impl VectorDrawApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let mut doc = Document::new(1280.0, 720.0);

        // Starter sample composition
        let mut bg_card = VdShapeInfo {
            kind: ShapeKind::Rect as i32,
            x: 180.0,
            y: 120.0,
            width: 920.0,
            height: 480.0,
            corner_radius: 24.0,
            fill: VdColor::rgba(242, 245, 250, 255),
            stroke: VdColor::rgba(200, 210, 225, 255),
            stroke_width: 2.0,
            ..Default::default()
        };
        bg_card.set_name("Artboard Card");
        doc.add_shape(&bg_card);

        let mut circle = VdShapeInfo {
            kind: ShapeKind::Ellipse as i32,
            x: 260.0,
            y: 190.0,
            width: 260.0,
            height: 260.0,
            fill: VdColor::rgba(66, 135, 245, 220),
            stroke: VdColor::rgba(25, 65, 140, 255),
            stroke_width: 4.0,
            ..Default::default()
        };
        circle.set_name("Blue Accent");
        doc.add_shape(&circle);

        let mut star = VdShapeInfo {
            kind: ShapeKind::Star as i32,
            x: 680.0,
            y: 180.0,
            width: 280.0,
            height: 280.0,
            points_count: 7,
            inner_ratio: 0.45,
            fill: VdColor::rgba(255, 175, 45, 240),
            stroke: VdColor::rgba(160, 90, 10, 255),
            stroke_width: 3.0,
            ..Default::default()
        };
        star.set_name("Vector Star");
        doc.add_shape(&star);

        Self {
            doc,
            tool: Tool::Select,
            selected_id: None,
            view_offset: egui::vec2(640.0, 360.0),
            zoom: 0.75,
            show_grid: true,
            snap_to_grid: false,
            grid_size: 40.0,
            default_fill: egui::Color32::from_rgb(74, 144, 226),
            default_stroke: egui::Color32::from_rgb(20, 30, 45),
            default_stroke_width: 2.5,
            drag_mode: DragMode::None,
            drag_start_world: egui::Pos2::ZERO,
            drag_start_shape: None,
            drag_current_world: egui::Pos2::ZERO,
            pen_points: Vec::new(),
            canvas_texture: None,
            rgba_buffer: Vec::new(),
            last_vp_size: (0, 0),
            dirty: true,
            export_path: "vectordraw_export.svg".to_string(),
            status_msg: "Ready — C++ Vector Engine + Rust egui".to_string(),
            cursor_world: egui::Pos2::ZERO,
        }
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

    #[allow(dead_code)]
    fn fit_to_page(&mut self, rect: egui::Rect) {
        let (pw, ph) = self.doc.page_size();
        self.view_offset = egui::vec2(pw * 0.5, ph * 0.5);
        let zx = (rect.width() * 0.85) / pw;
        let zy = (rect.height() * 0.85) / ph;
        self.zoom = zx.min(zy).clamp(0.1, 8.0);
        self.dirty = true;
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
            self.selected_id = if id > 0 { Some(id) } else { None };
            self.dirty = true;
            self.status_msg = "Created vector curve".to_string();
        }
        self.pen_points.clear();
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        ctx.input(|i| {
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Z) {
                if self.doc.undo() {
                    self.dirty = true;
                    self.status_msg = "Undo".to_string();
                }
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Y) {
                if self.doc.redo() {
                    self.dirty = true;
                    self.status_msg = "Redo".to_string();
                }
            }
            if i.modifiers.ctrl && i.key_pressed(egui::Key::D) {
                if let Some(id) = self.selected_id {
                    self.doc.push_undo();
                    let new_id = self.doc.duplicate_shape(id);
                    if new_id > 0 {
                        self.selected_id = Some(new_id);
                        self.dirty = true;
                        self.status_msg = "Duplicated object".to_string();
                    }
                }
            }
            if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
                if let Some(id) = self.selected_id {
                    self.doc.push_undo();
                    if self.doc.remove_shape(id) {
                        self.selected_id = None;
                        self.dirty = true;
                        self.status_msg = "Deleted object".to_string();
                    }
                }
            }
            if i.key_pressed(egui::Key::V) {
                self.tool = Tool::Select;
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
            } else if i.key_pressed(egui::Key::H) {
                self.tool = Tool::Pan;
            } else if i.key_pressed(egui::Key::Enter) && self.tool == Tool::Pen {
                // handled below outside closure
            } else if i.key_pressed(egui::Key::Escape) {
                self.pen_points.clear();
                self.drag_mode = DragMode::None;
            }
        });

        if self.tool == Tool::Pen && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.finish_pen_path();
        }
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
                    self.selected_id = None;
                    self.pen_points.clear();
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
                if ui
                    .add_enabled(self.doc.can_undo(), egui::Button::new("Undo"))
                    .clicked()
                {
                    self.doc.undo();
                    self.dirty = true;
                }
                if ui
                    .add_enabled(self.doc.can_redo(), egui::Button::new("Redo"))
                    .clicked()
                {
                    self.doc.redo();
                    self.dirty = true;
                }

                ui.separator();
                if ui.button("Zoom -").clicked() {
                    self.zoom = (self.zoom / 1.25).clamp(0.1, 8.0);
                    self.dirty = true;
                }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.button("Zoom +").clicked() {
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

                ui.separator();
                ui.add(
                    egui::TextEdit::singleline(&mut self.export_path)
                        .desired_width(150.0)
                        .hint_text("export.svg"),
                );
                if ui.button("Export SVG").clicked() {
                    let svg = self.doc.export_svg();
                    match std::fs::write(&self.export_path, svg) {
                        Ok(_) => {
                            self.status_msg = format!("Exported SVG to {}", self.export_path);
                        }
                        Err(e) => {
                            self.status_msg = format!("SVG export failed: {}", e);
                        }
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
                ui.label(format!("Objects: {}", self.doc.shapes().len()));
                ui.separator();
                ui.label(&self.status_msg);
            });
        });

        // Left tool dock
        egui::SidePanel::left("tool_dock")
            .resizable(false)
            .default_width(64.0)
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(4.0);
                    let tools = [
                        Tool::Select,
                        Tool::Pen,
                        Tool::Rect,
                        Tool::Ellipse,
                        Tool::Star,
                        Tool::Line,
                        Tool::Pan,
                    ];
                    for t in tools {
                        let selected = self.tool == t;
                        let btn = egui::Button::new(t.short_icon())
                            .min_size(egui::vec2(52.0, 34.0))
                            .selected(selected);
                        if ui.add(btn).on_hover_text(t.label()).clicked() {
                            if self.tool == Tool::Pen && t != Tool::Pen {
                                self.finish_pen_path();
                            }
                            self.tool = t;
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

        // Right inspector + Object Manager
        egui::SidePanel::right("inspector")
            .default_width(270.0)
            .show(ctx, |ui| {
                ui.heading("Properties");
                ui.separator();

                if let Some(sel_id) = self.selected_id {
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
                        let mut fill_col = shape.fill.to_egui();
                        let mut stroke_col = shape.stroke.to_egui();
                        ui.horizontal(|ui| {
                            ui.label("Fill:");
                            if ui.color_edit_button_srgba(&mut fill_col).changed() {
                                shape.fill = VdColor::from_egui(fill_col);
                                changed = true;
                            }
                            ui.label("Stroke:");
                            if ui.color_edit_button_srgba(&mut stroke_col).changed() {
                                shape.stroke = VdColor::from_egui(stroke_col);
                                changed = true;
                            }
                        });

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
                                    self.selected_id = Some(nid);
                                    self.dirty = true;
                                }
                            }
                            if ui.button("Delete").clicked() {
                                self.doc.push_undo();
                                self.doc.remove_shape(sel_id);
                                self.selected_id = None;
                                self.dirty = true;
                            }
                        });
                    }
                } else {
                    ui.label("Select an object on the canvas.");
                }

                ui.add_space(10.0);
                ui.heading("Object Manager");
                ui.separator();

                let shapes = self.doc.shapes();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for mut s in shapes.into_iter().rev() {
                        let is_sel = self.selected_id == Some(s.id);
                        ui.horizontal(|ui| {
                            let vis_label = if s.visible != 0 { "👁" } else { "🚫" };
                            if ui.small_button(vis_label).clicked() {
                                s.visible = if s.visible != 0 { 0 } else { 1 };
                                self.doc.update_shape(&s);
                                self.dirty = true;
                            }
                            let lock_label = if s.locked != 0 { "🔒" } else { "🔓" };
                            if ui.small_button(lock_label).clicked() {
                                s.locked = if s.locked != 0 { 0 } else { 1 };
                                self.doc.update_shape(&s);
                                self.dirty = true;
                            }
                            if ui.selectable_label(is_sel, s.name_str()).clicked() {
                                self.selected_id = Some(s.id);
                            }
                        });
                    }
                });
            });

        // Center vector canvas
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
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

                // Middle-click pan or Fit button on double-middle-click
                let middle_down = ctx.input(|i| i.pointer.middle_down());
                if middle_down {
                    let delta = ctx.input(|i| i.pointer.delta());
                    if delta != egui::Vec2::ZERO {
                        self.view_offset -= delta / self.zoom;
                        self.dirty = true;
                    }
                }

                // Pen tool click
                if self.tool == Tool::Pen {
                    if response.clicked() {
                        if let Some(pos) = response.interact_pointer_pos() {
                            let wp = self.snap_pos(self.screen_to_world(rect, pos));
                            self.pen_points.push(VdVec2 { x: wp.x, y: wp.y });
                        }
                    }
                    if response.secondary_clicked() || response.double_clicked() {
                        self.finish_pen_path();
                    }
                }

                // Drag start
                if response.drag_started_by(egui::PointerButton::Primary) {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let wp = self.screen_to_world(rect, pos);
                        self.drag_start_world = self.snap_pos(wp);
                        self.drag_current_world = self.drag_start_world;

                        match self.tool {
                            Tool::Pan => {
                                self.drag_mode = DragMode::Panning;
                            }
                            Tool::Select => {
                                // Check handles of currently selected shape first
                                let mut handle_hit = None;
                                if let Some(sel_id) = self.selected_id {
                                    if let Some(shape) = self.doc.get_shape(sel_id) {
                                        let sx0 = shape.x;
                                        let sy0 = shape.y;
                                        let sx1 = shape.x + shape.width;
                                        let sy1 = shape.y + shape.height;
                                        let cx = (sx0 + sx1) * 0.5;
                                        let cy = (sy0 + sy1) * 0.5;
                                        let rot_handle =
                                            self.world_to_screen(rect, egui::pos2(cx, sy0 - 24.0 / self.zoom));
                                        if pos.distance(rot_handle) <= 9.0 {
                                            self.drag_mode = DragMode::RotatingShape;
                                            self.drag_start_shape = Some(shape);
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
                                                    self.drag_start_shape = Some(shape);
                                                    handle_hit = Some(idx);
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }

                                if handle_hit.is_none() {
                                    let hit = self.doc.hit_test(wp.x, wp.y, 6.0 / self.zoom);
                                    self.selected_id = hit;
                                    if let Some(id) = hit {
                                        self.drag_start_shape = self.doc.get_shape(id);
                                        self.drag_mode = DragMode::MovingShape;
                                    } else {
                                        self.drag_mode = DragMode::None;
                                    }
                                }
                            }
                            Tool::Rect | Tool::Ellipse | Tool::Star | Tool::Line => {
                                self.drag_mode = DragMode::DrawingShape;
                            }
                            Tool::Pen => {}
                        }
                    }
                } else if response.clicked_by(egui::PointerButton::Primary)
                    && self.tool == Tool::Select
                {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let wp = self.screen_to_world(rect, pos);
                        self.selected_id = self.doc.hit_test(wp.x, wp.y, 6.0 / self.zoom);
                    }
                }

                // Dragging
                if response.dragged_by(egui::PointerButton::Primary) {
                    if let Some(pos) = response.interact_pointer_pos() {
                        let wp = self.snap_pos(self.screen_to_world(rect, pos));
                        self.drag_current_world = wp;
                        let delta = wp - self.drag_start_world;

                        match self.drag_mode {
                            DragMode::Panning => {
                                let sdelta = response.drag_delta();
                                self.view_offset -= sdelta / self.zoom;
                                self.dirty = true;
                            }
                            DragMode::MovingShape => {
                                if let Some(mut s) = self.drag_start_shape {
                                    s.x += delta.x;
                                    s.y += delta.y;
                                    self.doc.update_shape(&s);
                                    self.dirty = true;
                                }
                            }
                            DragMode::ResizingHandle(idx) => {
                                if let Some(mut s) = self.drag_start_shape {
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
                                if let Some(mut s) = self.drag_start_shape {
                                    let cx = s.x + s.width * 0.5;
                                    let cy = s.y + s.height * 0.5;
                                    let angle = (wp.y - cy).atan2(wp.x - cx).to_degrees() + 90.0;
                                    s.rotation_deg = angle;
                                    self.doc.update_shape(&s);
                                    self.dirty = true;
                                }
                            }
                            DragMode::DrawingShape | DragMode::None => {}
                        }
                    }
                }

                // Drag end
                if response.drag_stopped() {
                    match self.drag_mode {
                        DragMode::MovingShape
                        | DragMode::ResizingHandle(_)
                        | DragMode::RotatingShape => {
                            if let Some(orig) = self.drag_start_shape {
                                // Push original state for undo
                                if let Some(cur) = self.selected_id.and_then(|id| self.doc.get_shape(id)) {
                                    self.doc.update_shape(&orig);
                                    self.doc.push_undo();
                                    self.doc.update_shape(&cur);
                                }
                            }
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
                                        stroke: VdColor::from_egui(self.default_stroke),
                                        stroke_width: self.default_stroke_width,
                                        ..Default::default()
                                    }
                                };
                                let id = self.doc.add_shape(&info);
                                self.selected_id = Some(id);
                                self.dirty = true;
                                self.status_msg = "Created object".to_string();
                            }
                        }
                        _ => {}
                    }
                    self.drag_mode = DragMode::None;
                    self.drag_start_shape = None;
                }

                // Overlay: selection handles, drawing preview, pen preview
                let painter = ui.painter_at(rect);

                if self.drag_mode == DragMode::DrawingShape {
                    let p0 = self.world_to_screen(rect, self.drag_start_world);
                    let p1 = self.world_to_screen(rect, self.drag_current_world);
                    let preview_rect = egui::Rect::from_two_pos(p0, p1);
                    painter.rect_stroke(
                        preview_rect,
                        0.0,
                        egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(0, 170, 255)),
                    );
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

                if let Some(sel_id) = self.selected_id {
                    if let Some(s) = self.doc.get_shape(sel_id) {
                        let p0 = self.world_to_screen(rect, egui::pos2(s.x, s.y));
                        let p1 = self.world_to_screen(rect, egui::pos2(s.x + s.width, s.y + s.height));
                        let sel_rect = egui::Rect::from_two_pos(p0, p1);
                        let accent = egui::Color32::from_rgb(0, 145, 255);
                        painter.rect_stroke(sel_rect, 0.0, egui::Stroke::new(1.5_f32, accent));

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

                        // Rotation handle
                        let top_mid = egui::pos2(sel_rect.center().x, sel_rect.top());
                        let rot_pos = egui::pos2(sel_rect.center().x, sel_rect.top() - 24.0);
                        painter.line_segment([top_mid, rot_pos], egui::Stroke::new(1.2_f32, accent));
                        painter.circle_filled(rot_pos, 5.0, egui::Color32::WHITE);
                        painter.circle_stroke(rot_pos, 5.0, egui::Stroke::new(1.5_f32, accent));
                    }
                }
            });
    }
}
