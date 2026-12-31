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
    VD_SHAPE_PATH = 4
} VdShapeKind;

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
    VdColor stroke;
    float stroke_width;
    float opacity;
    float corner_radius;
    int32_t points_count;
    float inner_ratio;
    uint8_t visible;
    uint8_t locked;
    char name[64];
} VdShapeInfo;

typedef struct VdRenderParams {
    float view_offset_x;
    float view_offset_y;
    float zoom;
    int32_t viewport_width;
    int32_t viewport_height;
    uint8_t show_grid;
    float grid_size;
} VdRenderParams;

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
uint64_t vd_doc_add_path(VdDocument* doc, const VdVec2* points, size_t count, uint8_t closed, VdColor fill, VdColor stroke, float stroke_width);
int32_t vd_doc_remove_shape(VdDocument* doc, uint64_t id);
uint64_t vd_doc_duplicate_shape(VdDocument* doc, uint64_t id);
int32_t vd_doc_update_shape(VdDocument* doc, const VdShapeInfo* info);
int32_t vd_doc_get_shape(const VdDocument* doc, uint64_t id, VdShapeInfo* out_info);

size_t vd_doc_get_shape_count(const VdDocument* doc);
int32_t vd_doc_get_shape_at_index(const VdDocument* doc, size_t index, VdShapeInfo* out_info);

// Z-order
int32_t vd_doc_bring_to_front(VdDocument* doc, uint64_t id);
int32_t vd_doc_send_to_back(VdDocument* doc, uint64_t id);
int32_t vd_doc_move_up(VdDocument* doc, uint64_t id);
int32_t vd_doc_move_down(VdDocument* doc, uint64_t id);

// Hit testing (returns 0 if nothing hit)
uint64_t vd_doc_hit_test(const VdDocument* doc, float world_x, float world_y, float tolerance);

// Rendering into RGBA8 buffer (size must be viewport_width * viewport_height * 4)
void vd_doc_render(const VdDocument* doc, const VdRenderParams* params, uint8_t* out_rgba, size_t buffer_len);

// SVG Export (returns heap-allocated string, free with vd_free_string)
char* vd_doc_export_svg(const VdDocument* doc);
void vd_free_string(char* s);

#ifdef __cplusplus
}
#endif
