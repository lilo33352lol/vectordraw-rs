#pragma once

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct VdDocument VdDocument;

typedef enum VdShapeKind {
    VD_SHAPE_RECT = 0,
    VD_SHAPE_ELLIPSE = 1,
    VD_SHAPE_LINE = 2,
    VD_SHAPE_STAR = 3,
    VD_SHAPE_PATH = 4,
    VD_SHAPE_TEXT = 5
} VdShapeKind;

typedef enum VdFillKind {
    VD_FILL_SOLID = 0,
    VD_FILL_LINEAR_GRADIENT = 1,
    VD_FILL_RADIAL_GRADIENT = 2
} VdFillKind;

typedef enum VdSmartPattern {
    VD_PATTERN_LINE = 0,
    VD_PATTERN_SQUARE = 1,
    VD_PATTERN_RECT = 2,
    VD_PATTERN_CIRCLE = 3
} VdSmartPattern;

typedef struct VdColor {
    uint8_t r;
    uint8_t g;
    uint8_t b;
    uint8_t a;
} VdColor;

typedef struct VdVec2 {
    float x;
    float y;
} VdVec2;

typedef struct VdShapeInfo {
    uint64_t id;
    int32_t kind;
    float x;
    float y;
    float width;
    float height;
    float rotation_deg;
    VdColor fill;
    VdColor fill_secondary;
    int32_t fill_kind;
    float gradient_angle_deg;
    VdColor stroke;
    float stroke_width;
    float opacity;
    float corner_radius;
    int32_t points_count;
    float inner_ratio;
    float font_size;
    uint8_t visible;
    uint8_t locked;
    uint8_t closed;
    char name[64];
    char text[128];
} VdShapeInfo;

typedef struct VdRenderParams {
    float view_offset_x;
    float view_offset_y;
    float zoom;
    int32_t viewport_width;
    int32_t viewport_height;
    uint8_t show_grid;
    float grid_size;
    uint8_t anti_alias;
} VdRenderParams;

typedef struct VdSmartResult {
    int32_t pattern; // VdSmartPattern
    float confidence;
    float x;
    float y;
    float width;
    float height;
} VdSmartResult;

// Lifecycle
VdDocument* vd_doc_create(float page_width, float page_height);
void vd_doc_destroy(VdDocument* doc);
void vd_doc_set_page_size(VdDocument* doc, float width, float height);
void vd_doc_get_page_size(const VdDocument* doc, float* out_width, float* out_height);

// Undo / Redo
void vd_doc_push_undo(VdDocument* doc);
int32_t vd_doc_undo(VdDocument* doc);
int32_t vd_doc_redo(VdDocument* doc);
int32_t vd_doc_can_undo(const VdDocument* doc);
int32_t vd_doc_can_redo(const VdDocument* doc);

// Shape creation & manipulation
uint64_t vd_doc_add_shape(VdDocument* doc, const VdShapeInfo* info);
uint64_t vd_doc_add_path(VdDocument* doc, const VdVec2* points, size_t count, uint8_t closed,
                         VdColor fill, VdColor stroke, float stroke_width);
int32_t vd_doc_remove_shape(VdDocument* doc, uint64_t id);
uint64_t vd_doc_duplicate_shape(VdDocument* doc, uint64_t id);
int32_t vd_doc_update_shape(VdDocument* doc, const VdShapeInfo* info);
int32_t vd_doc_get_shape(const VdDocument* doc, uint64_t id, VdShapeInfo* out_info);

// Path node editing (Shape Tool)
size_t vd_doc_get_path_node_count(const VdDocument* doc, uint64_t id);
int32_t vd_doc_get_path_nodes(const VdDocument* doc, uint64_t id, VdVec2* out_world_pts, size_t max_count);
int32_t vd_doc_set_path_nodes(VdDocument* doc, uint64_t id, const VdVec2* world_pts, size_t count);
int32_t vd_doc_convert_to_curves(VdDocument* doc, uint64_t id);

size_t vd_doc_get_shape_count(const VdDocument* doc);
int32_t vd_doc_get_shape_at_index(const VdDocument* doc, size_t index, VdShapeInfo* out_info);

// Z-order
int32_t vd_doc_bring_to_front(VdDocument* doc, uint64_t id);
int32_t vd_doc_send_to_back(VdDocument* doc, uint64_t id);
int32_t vd_doc_move_up(VdDocument* doc, uint64_t id);
int32_t vd_doc_move_down(VdDocument* doc, uint64_t id);

// Hit testing & Marquee selection
uint64_t vd_doc_hit_test(const VdDocument* doc, float world_x, float world_y, float tolerance);
size_t vd_doc_query_rect(const VdDocument* doc, float x0, float y0, float x1, float y1,
                         uint64_t* out_ids, size_t max_ids);

// Smart Pen: classifies freehand stroke into Square, Rectangle, Circle, or Line
VdSmartResult vd_recognize_smart_stroke(const VdVec2* points, size_t count);

// Smart Fill: flood-fills enclosed region at (world_x, world_y) and creates a new vector path
uint64_t vd_doc_smart_fill(VdDocument* doc, float world_x, float world_y,
                           VdColor fill, VdColor stroke, float stroke_width);

// Rendering into RGBA8 buffer (size must be viewport_width * viewport_height * 4)
void vd_doc_render(const VdDocument* doc, const VdRenderParams* params, uint8_t* out_rgba, size_t buffer_len);
// Render artboard page at 1:1 resolution (page_width x page_height) for PNG export
void vd_doc_render_page(const VdDocument* doc, uint8_t* out_rgba, int32_t width, int32_t height);

// SVG Export (returns heap-allocated string, free with vd_free_string)
char* vd_doc_export_svg(const VdDocument* doc);
void vd_free_string(char* s);

#ifdef __cplusplus
}
#endif
