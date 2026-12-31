#include "vectordraw_engine.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <sstream>
#include <string>
#include <vector>

namespace {

constexpr float PI = 3.14159265358979323846f;
constexpr size_t MAX_UNDO_STATES = 64;

struct Vec2 {
    float x;
    float y;
};

struct Shape {
    VdShapeInfo info{};
    std::vector<Vec2> path_points; // normalized or world-relative to (x, y, width, height)
    bool path_closed = false;
};

struct DocumentSnapshot {
    float page_width = 800.0f;
    float page_height = 600.0f;
    std::vector<Shape> shapes;
};

inline float clampf(float v, float lo, float hi) {
    return std::max(lo, std::min(hi, v));
}

inline uint8_t clamp_u8(int v) {
    return static_cast<uint8_t>(std::max(0, std::min(255, v)));
}

Vec2 rotate_point(Vec2 p, Vec2 center, float angle_deg) {
    if (std::fabs(angle_deg) < 1e-4f) {
        return p;
    }
    float rad = angle_deg * (PI / 180.0f);
    float c = std::cos(rad);
    float s = std::sin(rad);
    float dx = p.x - center.x;
    float dy = p.y - center.y;
    return {
        center.x + dx * c - dy * s,
        center.y + dx * s + dy * c
    };
}

void build_shape_polygon(const Shape& shape, std::vector<Vec2>& out_pts, bool& out_closed) {
    out_pts.clear();
    const auto& s = shape.info;
    Vec2 center{s.x + s.width * 0.5f, s.y + s.height * 0.5f};

    switch (s.kind) {
        case VD_SHAPE_RECT: {
            out_closed = true;
            float w = std::max(1.0f, s.width);
            float h = std::max(1.0f, s.height);
            float r = clampf(s.corner_radius, 0.0f, std::min(w, h) * 0.5f);
            if (r < 0.5f) {
                out_pts = {
                    {s.x, s.y},
                    {s.x + w, s.y},
                    {s.x + w, s.y + h},
                    {s.x, s.y + h}
                };
            } else {
                const int segs = 6;
                Vec2 corners[4] = {
                    {s.x + w - r, s.y + r},
                    {s.x + w - r, s.y + h - r},
                    {s.x + r, s.y + h - r},
                    {s.x + r, s.y + r}
                };
                float start_angles[4] = {-PI * 0.5f, 0.0f, PI * 0.5f, PI};
                for (int c = 0; c < 4; ++c) {
                    for (int i = 0; i <= segs; ++i) {
                        float a = start_angles[c] + (PI * 0.5f) * (static_cast<float>(i) / segs);
                        out_pts.push_back({corners[c].x + std::cos(a) * r, corners[c].y + std::sin(a) * r});
                    }
                }
            }
            break;
        }
        case VD_SHAPE_ELLIPSE: {
            out_closed = true;
            float rx = std::max(0.5f, s.width * 0.5f);
            float ry = std::max(0.5f, s.height * 0.5f);
            const int segs = 48;
            out_pts.reserve(segs);
            for (int i = 0; i < segs; ++i) {
                float a = (2.0f * PI * i) / segs;
                out_pts.push_back({center.x + std::cos(a) * rx, center.y + std::sin(a) * ry});
            }
            break;
        }
        case VD_SHAPE_LINE: {
            out_closed = false;
            out_pts = {
                {s.x, s.y},
                {s.x + s.width, s.y + s.height}
            };
            break;
        }
        case VD_SHAPE_STAR: {
            out_closed = true;
            int pts = std::max(3, std::min(32, s.points_count));
            float rx = std::max(1.0f, s.width * 0.5f);
            float ry = std::max(1.0f, s.height * 0.5f);
            float inner = clampf(s.inner_ratio, 0.1f, 0.95f);
            int total = pts * 2;
            out_pts.reserve(total);
            for (int i = 0; i < total; ++i) {
                float a = -PI * 0.5f + (PI * i) / pts;
                float mult = (i % 2 == 0) ? 1.0f : inner;
                out_pts.push_back({
                    center.x + std::cos(a) * rx * mult,
                    center.y + std::sin(a) * ry * mult
                });
            }
            break;
        }
        case VD_SHAPE_PATH: {
            out_closed = shape.path_closed;
            out_pts.reserve(shape.path_points.size());
            for (const auto& pt : shape.path_points) {
                out_pts.push_back({s.x + pt.x * s.width, s.y + pt.y * s.height});
            }
            break;
        }
        default:
            out_closed = false;
            break;
    }

    if (std::fabs(s.rotation_deg) >= 1e-4f) {
        for (auto& p : out_pts) {
            p = rotate_point(p, center, s.rotation_deg);
        }
    }
}

inline void blend_pixel(uint8_t* dst, uint8_t r, uint8_t g, uint8_t b, uint8_t a) {
    if (a == 0) return;
    if (a == 255) {
        dst[0] = r;
        dst[1] = g;
        dst[2] = b;
        dst[3] = 255;
        return;
    }
    uint32_t sa = a;
    uint32_t inv_sa = 255 - sa;
    dst[0] = static_cast<uint8_t>((r * sa + dst[0] * inv_sa) / 255);
    dst[1] = static_cast<uint8_t>((g * sa + dst[1] * inv_sa) / 255);
    dst[2] = static_cast<uint8_t>((b * sa + dst[2] * inv_sa) / 255);
    dst[3] = static_cast<uint8_t>(std::min<uint32_t>(255, sa + (dst[3] * inv_sa) / 255));
}

void fill_rect_px(uint8_t* buf, int bw, int bh, int x0, int y0, int x1, int y1, VdColor col) {
    if (col.a == 0) return;
    x0 = std::max(0, x0);
    y0 = std::max(0, y0);
    x1 = std::min(bw, x1);
    y1 = std::min(bh, y1);
    for (int y = y0; y < y1; ++y) {
        uint8_t* row = buf + (y * bw + x0) * 4;
        for (int x = x0; x < x1; ++x) {
            blend_pixel(row, col.r, col.g, col.b, col.a);
            row += 4;
        }
    }
}

void rasterize_polygon(uint8_t* buf, int bw, int bh, const std::vector<Vec2>& pts, VdColor col) {
    if (pts.size() < 3 || col.a == 0) return;

    float min_y = pts[0].y, max_y = pts[0].y;
    for (const auto& p : pts) {
        min_y = std::min(min_y, p.y);
        max_y = std::max(max_y, p.y);
    }

    int y_start = std::max(0, static_cast<int>(std::floor(min_y)));
    int y_end = std::min(bh - 1, static_cast<int>(std::ceil(max_y)));
    std::vector<float> nodes;
    nodes.reserve(pts.size());

    for (int y = y_start; y <= y_end; ++y) {
        float py = static_cast<float>(y) + 0.5f;
        nodes.clear();
        size_t j = pts.size() - 1;
        for (size_t i = 0; i < pts.size(); ++i) {
            float yi = pts[i].y;
            float yj = pts[j].y;
            if ((yi < py && yj >= py) || (yj < py && yi >= py)) {
                float x = pts[i].x + (py - yi) / (yj - yi) * (pts[j].x - pts[i].x);
                nodes.push_back(x);
            }
            j = i;
        }
        std::sort(nodes.begin(), nodes.end());
        for (size_t i = 0; i + 1 < nodes.size(); i += 2) {
            int x0 = std::max(0, static_cast<int>(std::floor(nodes[i])));
            int x1 = std::min(bw - 1, static_cast<int>(std::ceil(nodes[i + 1])));
            uint8_t* row = buf + (y * bw + x0) * 4;
            for (int x = x0; x <= x1; ++x) {
                blend_pixel(row, col.r, col.g, col.b, col.a);
                row += 4;
            }
        }
    }
}

void draw_thick_segment(uint8_t* buf, int bw, int bh, Vec2 a, Vec2 b, float thickness, VdColor col) {
    if (col.a == 0 || thickness <= 0.0f) return;
    float radius = std::max(0.5f, thickness * 0.5f);
    float min_x = std::min(a.x, b.x) - radius - 1.0f;
    float max_x = std::max(a.x, b.x) + radius + 1.0f;
    float min_y = std::min(a.y, b.y) - radius - 1.0f;
    float max_y = std::max(a.y, b.y) + radius + 1.0f;

    int x0 = std::max(0, static_cast<int>(std::floor(min_x)));
    int y0 = std::max(0, static_cast<int>(std::floor(min_y)));
    int x1 = std::min(bw - 1, static_cast<int>(std::ceil(max_x)));
    int y1 = std::min(bh - 1, static_cast<int>(std::ceil(max_y)));

    float dx = b.x - a.x;
    float dy = b.y - a.y;
    float len_sq = dx * dx + dy * dy;

    for (int y = y0; y <= y1; ++y) {
        float py = static_cast<float>(y) + 0.5f;
        uint8_t* row = buf + (y * bw + x0) * 4;
        for (int x = x0; x <= x1; ++x) {
            float px = static_cast<float>(x) + 0.5f;
            float t = (len_sq > 1e-6f) ? clampf(((px - a.x) * dx + (py - a.y) * dy) / len_sq, 0.0f, 1.0f) : 0.0f;
            float cx = a.x + t * dx;
            float cy = a.y + t * dy;
            float dist = std::sqrt((px - cx) * (px - cx) + (py - cy) * (py - cy));
            if (dist <= radius + 0.75f) {
                float aa = clampf(radius + 0.75f - dist, 0.0f, 1.0f);
                uint8_t eff_a = clamp_u8(static_cast<int>(col.a * aa));
                blend_pixel(row, col.r, col.g, col.b, eff_a);
            }
            row += 4;
        }
    }
}

bool point_in_polygon(Vec2 p, const std::vector<Vec2>& pts) {
    if (pts.size() < 3) return false;
    bool inside = false;
    size_t j = pts.size() - 1;
    for (size_t i = 0; i < pts.size(); ++i) {
        if (((pts[i].y > p.y) != (pts[j].y > p.y)) &&
            (p.x < (pts[j].x - pts[i].x) * (p.y - pts[i].y) / (pts[j].y - pts[i].y + 1e-9f) + pts[i].x)) {
            inside = !inside;
        }
        j = i;
    }
    return inside;
}

float dist_point_to_segment(Vec2 p, Vec2 a, Vec2 b) {
    float dx = b.x - a.x;
    float dy = b.y - a.y;
    float len_sq = dx * dx + dy * dy;
    if (len_sq < 1e-6f) {
        return std::hypot(p.x - a.x, p.y - a.y);
    }
    float t = clampf(((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq, 0.0f, 1.0f);
    return std::hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

std::string rgba_to_hex(VdColor c) {
    char buf[16];
    std::snprintf(buf, sizeof(buf), "#%02X%02X%02X", c.r, c.g, c.b);
    return std::string(buf);
}

} // namespace

struct VdDocument {
    DocumentSnapshot state;
    uint64_t next_id = 1;
    std::vector<DocumentSnapshot> undo_stack;
    std::vector<DocumentSnapshot> redo_stack;
};

extern "C" {

VdDocument* vd_doc_create(float page_width, float page_height) {
    auto* doc = new VdDocument();
    doc->state.page_width = std::max(100.0f, page_width);
    doc->state.page_height = std::max(100.0f, page_height);
    return doc;
}

void vd_doc_destroy(VdDocument* doc) {
    delete doc;
}

void vd_doc_set_page_size(VdDocument* doc, float width, float height) {
    if (!doc) return;
    doc->state.page_width = std::max(100.0f, width);
    doc->state.page_height = std::max(100.0f, height);
}

void vd_doc_get_page_size(const VdDocument* doc, float* out_width, float* out_height) {
    if (!doc) return;
    if (out_width) *out_width = doc->state.page_width;
    if (out_height) *out_height = doc->state.page_height;
}

void vd_doc_push_undo(VdDocument* doc) {
    if (!doc) return;
    doc->undo_stack.push_back(doc->state);
    if (doc->undo_stack.size() > MAX_UNDO_STATES) {
        doc->undo_stack.erase(doc->undo_stack.begin());
    }
    doc->redo_stack.clear();
}

int32_t vd_doc_undo(VdDocument* doc) {
    if (!doc || doc->undo_stack.empty()) return 0;
    doc->redo_stack.push_back(doc->state);
    doc->state = std::move(doc->undo_stack.back());
    doc->undo_stack.pop_back();
    return 1;
}

int32_t vd_doc_redo(VdDocument* doc) {
    if (!doc || doc->redo_stack.empty()) return 0;
    doc->undo_stack.push_back(doc->state);
    doc->state = std::move(doc->redo_stack.back());
    doc->redo_stack.pop_back();
    return 1;
}

int32_t vd_doc_can_undo(const VdDocument* doc) {
    return (doc && !doc->undo_stack.empty()) ? 1 : 0;
}

int32_t vd_doc_can_redo(const VdDocument* doc) {
    return (doc && !doc->redo_stack.empty()) ? 1 : 0;
}

uint64_t vd_doc_add_shape(VdDocument* doc, const VdShapeInfo* info) {
    if (!doc || !info) return 0;
    Shape s;
    s.info = *info;
    s.info.id = doc->next_id++;
    if (s.info.name[0] == '\0') {
        std::snprintf(s.info.name, sizeof(s.info.name), "Object %llu",
                      static_cast<unsigned long long>(s.info.id));
    }
    doc->state.shapes.push_back(std::move(s));
    return doc->state.shapes.back().info.id;
}

uint64_t vd_doc_add_path(VdDocument* doc, const VdVec2* points, size_t count, uint8_t closed,
                         VdColor fill, VdColor stroke, float stroke_width) {
    if (!doc || !points || count < 2) return 0;
    float min_x = points[0].x, max_x = points[0].x;
    float min_y = points[0].y, max_y = points[0].y;
    for (size_t i = 1; i < count; ++i) {
        min_x = std::min(min_x, points[i].x);
        max_x = std::max(max_x, points[i].x);
        min_y = std::min(min_y, points[i].y);
        max_y = std::max(max_y, points[i].y);
    }
    float w = std::max(1.0f, max_x - min_x);
    float h = std::max(1.0f, max_y - min_y);

    Shape s;
    s.info.id = doc->next_id++;
    s.info.kind = VD_SHAPE_PATH;
    s.info.x = min_x;
    s.info.y = min_y;
    s.info.width = w;
    s.info.height = h;
    s.info.rotation_deg = 0.0f;
    s.info.fill = fill;
    s.info.stroke = stroke;
    s.info.stroke_width = stroke_width;
    s.info.opacity = 1.0f;
    s.info.visible = 1;
    s.info.locked = 0;
    std::snprintf(s.info.name, sizeof(s.info.name), "Curve %llu",
                  static_cast<unsigned long long>(s.info.id));
    s.path_closed = (closed != 0);
    s.path_points.reserve(count);
    for (size_t i = 0; i < count; ++i) {
        s.path_points.push_back({(points[i].x - min_x) / w, (points[i].y - min_y) / h});
    }
    doc->state.shapes.push_back(std::move(s));
    return doc->state.shapes.back().info.id;
}

int32_t vd_doc_remove_shape(VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    auto& v = doc->state.shapes;
    for (auto it = v.begin(); it != v.end(); ++it) {
        if (it->info.id == id) {
            v.erase(it);
            return 1;
        }
    }
    return 0;
}

uint64_t vd_doc_duplicate_shape(VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    for (const auto& s : doc->state.shapes) {
        if (s.info.id == id) {
            Shape copy = s;
            copy.info.id = doc->next_id++;
            copy.info.x += 20.0f;
            copy.info.y += 20.0f;
            std::snprintf(copy.info.name, sizeof(copy.info.name), "%.58s Copy", s.info.name);
            doc->state.shapes.push_back(std::move(copy));
            return doc->state.shapes.back().info.id;
        }
    }
    return 0;
}

int32_t vd_doc_update_shape(VdDocument* doc, const VdShapeInfo* info) {
    if (!doc || !info) return 0;
    for (auto& s : doc->state.shapes) {
        if (s.info.id == info->id) {
            s.info = *info;
            return 1;
        }
    }
    return 0;
}

int32_t vd_doc_get_shape(const VdDocument* doc, uint64_t id, VdShapeInfo* out_info) {
    if (!doc || !out_info) return 0;
    for (const auto& s : doc->state.shapes) {
        if (s.info.id == id) {
            *out_info = s.info;
            return 1;
        }
    }
    return 0;
}

size_t vd_doc_get_shape_count(const VdDocument* doc) {
    return doc ? doc->state.shapes.size() : 0;
}

int32_t vd_doc_get_shape_at_index(const VdDocument* doc, size_t index, VdShapeInfo* out_info) {
    if (!doc || !out_info || index >= doc->state.shapes.size()) return 0;
    *out_info = doc->state.shapes[index].info;
    return 1;
}

int32_t vd_doc_bring_to_front(VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    auto& v = doc->state.shapes;
    for (size_t i = 0; i < v.size(); ++i) {
        if (v[i].info.id == id) {
            if (i + 1 < v.size()) {
                Shape tmp = std::move(v[i]);
                v.erase(v.begin() + static_cast<ptrdiff_t>(i));
                v.push_back(std::move(tmp));
            }
            return 1;
        }
    }
    return 0;
}

int32_t vd_doc_send_to_back(VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    auto& v = doc->state.shapes;
    for (size_t i = 0; i < v.size(); ++i) {
        if (v[i].info.id == id) {
            if (i > 0) {
                Shape tmp = std::move(v[i]);
                v.erase(v.begin() + static_cast<ptrdiff_t>(i));
                v.insert(v.begin(), std::move(tmp));
            }
            return 1;
        }
    }
    return 0;
}

int32_t vd_doc_move_up(VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    auto& v = doc->state.shapes;
    for (size_t i = 0; i + 1 < v.size(); ++i) {
        if (v[i].info.id == id) {
            std::swap(v[i], v[i + 1]);
            return 1;
        }
    }
    return 0;
}

int32_t vd_doc_move_down(VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    auto& v = doc->state.shapes;
    for (size_t i = 1; i < v.size(); ++i) {
        if (v[i].info.id == id) {
            std::swap(v[i], v[i - 1]);
            return 1;
        }
    }
    return 0;
}

uint64_t vd_doc_hit_test(const VdDocument* doc, float world_x, float world_y, float tolerance) {
    if (!doc) return 0;
    Vec2 pt{world_x, world_y};
    std::vector<Vec2> poly;
    for (size_t idx = doc->state.shapes.size(); idx > 0; --idx) {
        const auto& s = doc->state.shapes[idx - 1];
        if (!s.info.visible || s.info.locked) continue;

        bool closed = false;
        build_shape_polygon(s, poly, closed);
        if (closed && s.info.fill.a > 0 && point_in_polygon(pt, poly)) {
            return s.info.id;
        }

        float hit_tol = std::max(tolerance, s.info.stroke_width * 0.5f + 2.0f);
        for (size_t i = 0; i + 1 < poly.size(); ++i) {
            if (dist_point_to_segment(pt, poly[i], poly[i + 1]) <= hit_tol) {
                return s.info.id;
            }
        }
        if (closed && poly.size() >= 2) {
            if (dist_point_to_segment(pt, poly.back(), poly.front()) <= hit_tol) {
                return s.info.id;
            }
        }
    }
    return 0;
}

void vd_doc_render(const VdDocument* doc, const VdRenderParams* params, uint8_t* out_rgba, size_t buffer_len) {
    if (!doc || !params || !out_rgba) return;
    int bw = params->viewport_width;
    int bh = params->viewport_height;
    if (bw <= 0 || bh <= 0) return;
    if (buffer_len < static_cast<size_t>(bw) * static_cast<size_t>(bh) * 4) return;

    // 1. Workspace background (#2B2D30)
    for (int i = 0; i < bw * bh; ++i) {
        out_rgba[i * 4 + 0] = 43;
        out_rgba[i * 4 + 1] = 45;
        out_rgba[i * 4 + 2] = 48;
        out_rgba[i * 4 + 3] = 255;
    }

    float z = std::max(0.05f, params->zoom);
    auto to_screen = [&](Vec2 w) -> Vec2 {
        return {
            (w.x - params->view_offset_x) * z + bw * 0.5f,
            (w.y - params->view_offset_y) * z + bh * 0.5f
        };
    };

    // 2. Artboard shadow + white page
    Vec2 p0 = to_screen({0.0f, 0.0f});
    Vec2 p1 = to_screen({doc->state.page_width, doc->state.page_height});
    int px0 = static_cast<int>(std::floor(p0.x));
    int py0 = static_cast<int>(std::floor(p0.y));
    int px1 = static_cast<int>(std::ceil(p1.x));
    int py1 = static_cast<int>(std::ceil(p1.y));

    fill_rect_px(out_rgba, bw, bh, px0 + 6, py0 + 6, px1 + 6, py1 + 6, {20, 20, 22, 140});
    fill_rect_px(out_rgba, bw, bh, px0, py0, px1, py1, {255, 255, 255, 255});

    // 3. Optional grid on artboard
    if (params->show_grid && params->grid_size >= 4.0f) {
        float step = params->grid_size;
        VdColor grid_col{228, 232, 238, 255};
        int gx0 = std::max(0, px0);
        int gy0 = std::max(0, py0);
        int gx1 = std::min(bw, px1);
        int gy1 = std::min(bh, py1);

        for (float wx = step; wx < doc->state.page_width; wx += step) {
            int sx = static_cast<int>(std::round(to_screen({wx, 0.0f}).x));
            if (sx >= gx0 && sx < gx1) {
                for (int y = gy0; y < gy1; ++y) {
                    blend_pixel(out_rgba + (y * bw + sx) * 4, grid_col.r, grid_col.g, grid_col.b, grid_col.a);
                }
            }
        }
        for (float wy = step; wy < doc->state.page_height; wy += step) {
            int sy = static_cast<int>(std::round(to_screen({0.0f, wy}).y));
            if (sy >= gy0 && sy < gy1) {
                for (int x = gx0; x < gx1; ++x) {
                    blend_pixel(out_rgba + (sy * bw + x) * 4, grid_col.r, grid_col.g, grid_col.b, grid_col.a);
                }
            }
        }
    }

    // 4. Render shapes
    std::vector<Vec2> world_poly;
    std::vector<Vec2> screen_poly;
    for (const auto& s : doc->state.shapes) {
        if (!s.info.visible) continue;
        bool closed = false;
        build_shape_polygon(s, world_poly, closed);
        if (world_poly.empty()) continue;

        screen_poly.resize(world_poly.size());
        for (size_t i = 0; i < world_poly.size(); ++i) {
            screen_poly[i] = to_screen(world_poly[i]);
        }

        float op = clampf(s.info.opacity, 0.0f, 1.0f);
        VdColor fill = s.info.fill;
        fill.a = clamp_u8(static_cast<int>(fill.a * op));
        VdColor stroke = s.info.stroke;
        stroke.a = clamp_u8(static_cast<int>(stroke.a * op));

        if (closed && fill.a > 0) {
            rasterize_polygon(out_rgba, bw, bh, screen_poly, fill);
        }

        float sw = s.info.stroke_width * z;
        if (sw > 0.0f && stroke.a > 0) {
            for (size_t i = 0; i + 1 < screen_poly.size(); ++i) {
                draw_thick_segment(out_rgba, bw, bh, screen_poly[i], screen_poly[i + 1], sw, stroke);
            }
            if (closed && screen_poly.size() >= 2) {
                draw_thick_segment(out_rgba, bw, bh, screen_poly.back(), screen_poly.front(), sw, stroke);
            }
        }
    }
}

char* vd_doc_export_svg(const VdDocument* doc) {
    if (!doc) return nullptr;
    std::ostringstream oss;
    oss << "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\""
        << doc->state.page_width << "\" height=\"" << doc->state.page_height
        << "\" viewBox=\"0 0 " << doc->state.page_width << " " << doc->state.page_height << "\">\n";

    std::vector<Vec2> poly;
    for (const auto& s : doc->state.shapes) {
        if (!s.info.visible) continue;
        const auto& info = s.info;
        float cx = info.x + info.width * 0.5f;
        float cy = info.y + info.height * 0.5f;
        std::string fill_str = (info.fill.a == 0) ? "none" : rgba_to_hex(info.fill);
        std::string stroke_str = (info.stroke.a == 0 || info.stroke_width <= 0.0f) ? "none" : rgba_to_hex(info.stroke);
        float fill_op = (info.fill.a / 255.0f) * info.opacity;
        float stroke_op = (info.stroke.a / 255.0f) * info.opacity;

        oss << "  ";
        if (info.kind == VD_SHAPE_RECT) {
            oss << "<rect x=\"" << info.x << "\" y=\"" << info.y
                << "\" width=\"" << info.width << "\" height=\"" << info.height
                << "\" rx=\"" << info.corner_radius << "\"";
        } else if (info.kind == VD_SHAPE_ELLIPSE) {
            oss << "<ellipse cx=\"" << cx << "\" cy=\"" << cy
                << "\" rx=\"" << (info.width * 0.5f) << "\" ry=\"" << (info.height * 0.5f) << "\"";
        } else if (info.kind == VD_SHAPE_LINE) {
            oss << "<line x1=\"" << info.x << "\" y1=\"" << info.y
                << "\" x2=\"" << (info.x + info.width) << "\" y2=\"" << (info.y + info.height) << "\"";
        } else {
            bool closed = false;
            build_shape_polygon(s, poly, closed);
            if (closed) {
                oss << "<polygon points=\"";
            } else {
                oss << "<polyline points=\"";
            }
            for (size_t i = 0; i < poly.size(); ++i) {
                if (i > 0) oss << " ";
                oss << poly[i].x << "," << poly[i].y;
            }
            oss << "\"";
        }

        if (std::fabs(info.rotation_deg) >= 1e-4f && info.kind != VD_SHAPE_STAR && info.kind != VD_SHAPE_PATH) {
            oss << " transform=\"rotate(" << info.rotation_deg << " " << cx << " " << cy << ")\"";
        }

        oss << " fill=\"" << fill_str << "\" fill-opacity=\"" << fill_op
            << "\" stroke=\"" << stroke_str << "\" stroke-opacity=\"" << stroke_op
            << "\" stroke-width=\"" << info.stroke_width << "\" />\n";
    }

    oss << "</svg>\n";
    std::string out = oss.str();
    char* cstr = static_cast<char*>(std::malloc(out.size() + 1));
    if (cstr) {
        std::memcpy(cstr, out.data(), out.size());
        cstr[out.size()] = '\0';
    }
    return cstr;
}

void vd_free_string(char* s) {
    std::free(s);
}

} // extern "C"
