#include "vectordraw_engine.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <queue>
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
    std::vector<Vec2> path_points; // normalized [0..1] relative to (x, y, width, height)
    bool path_closed = false;
};

struct DocumentSnapshot {
    float page_width = 1280.0f;
    float page_height = 720.0f;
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
        case VD_SHAPE_RECT:
        case VD_SHAPE_TEXT: {
            out_closed = true;
            float w = std::max(1.0f, s.width);
            float h = std::max(1.0f, s.height);
            float r = (s.kind == VD_SHAPE_RECT) ? clampf(s.corner_radius, 0.0f, std::min(w, h) * 0.5f) : 0.0f;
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
            out_closed = shape.path_closed || (s.closed != 0);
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

VdColor sample_shape_fill(const VdShapeInfo& info, float sx, float sy,
                          float bx0, float by0, float bx1, float by1, float opacity) {
    VdColor c1 = info.fill;
    VdColor c2 = info.fill_secondary;
    VdColor res = c1;

    if (info.fill_kind == VD_FILL_LINEAR_GRADIENT) {
        float cx = (bx0 + bx1) * 0.5f;
        float cy = (by0 + by1) * 0.5f;
        float w = std::max(1.0f, bx1 - bx0);
        float h = std::max(1.0f, by1 - by0);
        float rad = info.gradient_angle_deg * (PI / 180.0f);
        float dx = std::cos(rad);
        float dy = std::sin(rad);
        float span = std::fabs(dx) * w + std::fabs(dy) * h;
        float proj = ((sx - cx) * dx + (sy - cy) * dy) / std::max(1.0f, span) + 0.5f;
        float t = clampf(proj, 0.0f, 1.0f);
        res.r = clamp_u8(static_cast<int>(c1.r + (c2.r - c1.r) * t));
        res.g = clamp_u8(static_cast<int>(c1.g + (c2.g - c1.g) * t));
        res.b = clamp_u8(static_cast<int>(c1.b + (c2.b - c1.b) * t));
        res.a = clamp_u8(static_cast<int>(c1.a + (c2.a - c1.a) * t));
    } else if (info.fill_kind == VD_FILL_RADIAL_GRADIENT) {
        float cx = (bx0 + bx1) * 0.5f;
        float cy = (by0 + by1) * 0.5f;
        float rx = std::max(1.0f, (bx1 - bx0) * 0.5f);
        float ry = std::max(1.0f, (by1 - by0) * 0.5f);
        float nx = (sx - cx) / rx;
        float ny = (sy - cy) / ry;
        float t = clampf(std::sqrt(nx * nx + ny * ny), 0.0f, 1.0f);
        res.r = clamp_u8(static_cast<int>(c1.r + (c2.r - c1.r) * t));
        res.g = clamp_u8(static_cast<int>(c1.g + (c2.g - c1.g) * t));
        res.b = clamp_u8(static_cast<int>(c1.b + (c2.b - c1.b) * t));
        res.a = clamp_u8(static_cast<int>(c1.a + (c2.a - c1.a) * t));
    }

    res.a = clamp_u8(static_cast<int>(res.a * opacity));
    return res;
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

void rasterize_polygon(uint8_t* buf, int bw, int bh, const std::vector<Vec2>& pts,
                       const VdShapeInfo& info, float opacity, bool aa) {
    if (pts.size() < 3) return;
    if (info.fill.a == 0 && info.fill_kind == VD_FILL_SOLID) return;

    float min_x = pts[0].x, max_x = pts[0].x;
    float min_y = pts[0].y, max_y = pts[0].y;
    for (const auto& p : pts) {
        min_x = std::min(min_x, p.x);
        max_x = std::max(max_x, p.x);
        min_y = std::min(min_y, p.y);
        max_y = std::max(max_y, p.y);
    }

    int y_start = std::max(0, static_cast<int>(std::floor(min_y)));
    int y_end = std::min(bh - 1, static_cast<int>(std::ceil(max_y)));
    std::vector<float> nodes;
    nodes.reserve(pts.size());

    const int sub_rows = aa ? 2 : 1;
    const float sub_offsets[2] = {0.25f, 0.75f};

    for (int y = y_start; y <= y_end; ++y) {
        if (!aa) {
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
                    VdColor col = sample_shape_fill(info, static_cast<float>(x) + 0.5f, py,
                                                    min_x, min_y, max_x, max_y, opacity);
                    blend_pixel(row, col.r, col.g, col.b, col.a);
                    row += 4;
                }
            }
        } else {
            // 2-subrow anti-aliased scanline coverage
            int x_min_row = bw;
            int x_max_row = -1;
            std::vector<std::pair<float, float>> spans[2];
            for (int sr = 0; sr < sub_rows; ++sr) {
                float py = static_cast<float>(y) + sub_offsets[sr];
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
                    spans[sr].push_back({nodes[i], nodes[i + 1]});
                    x_min_row = std::min(x_min_row, std::max(0, static_cast<int>(std::floor(nodes[i]))));
                    x_max_row = std::max(x_max_row, std::min(bw - 1, static_cast<int>(std::ceil(nodes[i + 1]))));
                }
            }
            if (x_max_row >= x_min_row) {
                uint8_t* row = buf + (y * bw + x_min_row) * 4;
                for (int x = x_min_row; x <= x_max_row; ++x) {
                    float cov = 0.0f;
                    float fx0 = static_cast<float>(x);
                    float fx1 = fx0 + 1.0f;
                    for (int sr = 0; sr < 2; ++sr) {
                        for (const auto& sp : spans[sr]) {
                            float ov = std::min(fx1, sp.second) - std::max(fx0, sp.first);
                            if (ov > 0.0f) {
                                cov += ov * 0.5f;
                            }
                        }
                    }
                    cov = clampf(cov, 0.0f, 1.0f);
                    if (cov > 0.01f) {
                        VdColor col = sample_shape_fill(info, fx0 + 0.5f, static_cast<float>(y) + 0.5f,
                                                        min_x, min_y, max_x, max_y, opacity * cov);
                        blend_pixel(row, col.r, col.g, col.b, col.a);
                    }
                    row += 4;
                }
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

// Compact 5x7 bitmap font for ASCII 32..126
const uint8_t* get_glyph_5x7(unsigned char c) {
    static const uint8_t space[5] = {0, 0, 0, 0, 0};
    static const uint8_t digits[10][5] = {
        {0x3E, 0x51, 0x49, 0x45, 0x3E}, // 0
        {0x00, 0x42, 0x7F, 0x40, 0x00}, // 1
        {0x42, 0x61, 0x51, 0x49, 0x46}, // 2
        {0x21, 0x41, 0x45, 0x4B, 0x31}, // 3
        {0x18, 0x14, 0x12, 0x7F, 0x10}, // 4
        {0x27, 0x45, 0x45, 0x45, 0x39}, // 5
        {0x3C, 0x4A, 0x49, 0x49, 0x30}, // 6
        {0x01, 0x71, 0x09, 0x05, 0x03}, // 7
        {0x36, 0x49, 0x49, 0x49, 0x36}, // 8
        {0x06, 0x49, 0x49, 0x29, 0x1E}, // 9
    };
    static const uint8_t upper[26][5] = {
        {0x7E, 0x11, 0x11, 0x11, 0x7E}, // A
        {0x7F, 0x49, 0x49, 0x49, 0x36}, // B
        {0x3E, 0x41, 0x41, 0x41, 0x22}, // C
        {0x7F, 0x41, 0x41, 0x22, 0x1C}, // D
        {0x7F, 0x49, 0x49, 0x49, 0x41}, // E
        {0x7F, 0x09, 0x09, 0x09, 0x01}, // F
        {0x3E, 0x41, 0x49, 0x49, 0x7A}, // G
        {0x7F, 0x08, 0x08, 0x08, 0x7F}, // H
        {0x00, 0x41, 0x7F, 0x41, 0x00}, // I
        {0x20, 0x40, 0x41, 0x3F, 0x01}, // J
        {0x7F, 0x08, 0x14, 0x22, 0x41}, // K
        {0x7F, 0x40, 0x40, 0x40, 0x40}, // L
        {0x7F, 0x02, 0x0C, 0x02, 0x7F}, // M
        {0x7F, 0x04, 0x08, 0x10, 0x7F}, // N
        {0x3E, 0x41, 0x41, 0x41, 0x3E}, // O
        {0x7F, 0x09, 0x09, 0x09, 0x06}, // P
        {0x3E, 0x41, 0x51, 0x21, 0x5E}, // Q
        {0x7F, 0x09, 0x19, 0x29, 0x46}, // R
        {0x46, 0x49, 0x49, 0x49, 0x31}, // S
        {0x01, 0x01, 0x7F, 0x01, 0x01}, // T
        {0x3F, 0x40, 0x40, 0x40, 0x3F}, // U
        {0x1F, 0x20, 0x40, 0x20, 0x1F}, // V
        {0x3F, 0x40, 0x38, 0x40, 0x3F}, // W
        {0x63, 0x14, 0x08, 0x14, 0x63}, // X
        {0x07, 0x08, 0x70, 0x08, 0x07}, // Y
        {0x61, 0x51, 0x49, 0x45, 0x43}, // Z
    };
    static const uint8_t dash[5] = {0x08, 0x08, 0x08, 0x08, 0x08};
    static const uint8_t dot[5] = {0x00, 0x60, 0x60, 0x00, 0x00};
    static const uint8_t exclam[5] = {0x00, 0x00, 0x5F, 0x00, 0x00};
    static const uint8_t fallback[5] = {0x7F, 0x41, 0x55, 0x41, 0x7F};

    if (c == ' ') return space;
    if (c >= '0' && c <= '9') return digits[c - '0'];
    if (c >= 'A' && c <= 'Z') return upper[c - 'A'];
    if (c >= 'a' && c <= 'z') return upper[c - 'a'];
    if (c == '-') return dash;
    if (c == '.') return dot;
    if (c == '!') return exclam;
    return fallback;
}

void render_text_shape(uint8_t* buf, int bw, int bh, const Shape& s,
                       float view_ox, float view_oy, float zoom, VdColor col) {
    if (col.a == 0) return;
    const char* txt = s.info.text;
    size_t len = std::strlen(txt);
    if (len == 0) return;

    float font_px = std::max(8.0f, s.info.font_size) * zoom;
    float scale = font_px / 7.0f;
    float char_adv = 6.0f * scale;
    Vec2 center{s.info.x + s.info.width * 0.5f, s.info.y + s.info.height * 0.5f};

    for (size_t idx = 0; idx < len; ++idx) {
        const uint8_t* g = get_glyph_5x7(static_cast<unsigned char>(txt[idx]));
        for (int col_i = 0; col_i < 5; ++col_i) {
            uint8_t bits = g[col_i];
            for (int row_i = 0; row_i < 7; ++row_i) {
                if ((bits >> row_i) & 1) {
                    float wx = s.info.x + (idx * 6.0f + col_i) * (std::max(8.0f, s.info.font_size) / 7.0f);
                    float wy = s.info.y + row_i * (std::max(8.0f, s.info.font_size) / 7.0f);
                    Vec2 wp = rotate_point({wx, wy}, center, s.info.rotation_deg);
                    float sx = (wp.x - view_ox) * zoom + bw * 0.5f;
                    float sy = (wp.y - view_oy) * zoom + bh * 0.5f;
                    int px0 = static_cast<int>(std::floor(sx));
                    int py0 = static_cast<int>(std::floor(sy));
                    int px1 = static_cast<int>(std::ceil(sx + std::max(1.0f, scale)));
                    int py1 = static_cast<int>(std::ceil(sy + std::max(1.0f, scale)));
                    fill_rect_px(buf, bw, bh, px0, py0, px1, py1, col);
                }
            }
        }
        (void)char_adv;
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

void rdp_simplify(const std::vector<Vec2>& pts, float eps, std::vector<Vec2>& out) {
    if (pts.size() <= 2) {
        out = pts;
        return;
    }
    float max_d = 0.0f;
    size_t idx = 0;
    for (size_t i = 1; i + 1 < pts.size(); ++i) {
        float d = dist_point_to_segment(pts[i], pts.front(), pts.back());
        if (d > max_d) {
            max_d = d;
            idx = i;
        }
    }
    if (max_d > eps) {
        std::vector<Vec2> left_in(pts.begin(), pts.begin() + static_cast<ptrdiff_t>(idx + 1));
        std::vector<Vec2> right_in(pts.begin() + static_cast<ptrdiff_t>(idx), pts.end());
        std::vector<Vec2> left_out, right_out;
        rdp_simplify(left_in, eps, left_out);
        rdp_simplify(right_in, eps, right_out);
        out = std::move(left_out);
        if (!out.empty()) out.pop_back();
        out.insert(out.end(), right_out.begin(), right_out.end());
    } else {
        out = {pts.front(), pts.back()};
    }
}

void draw_mask_segment(std::vector<uint8_t>& mask, int gw, int gh, Vec2 a, Vec2 b) {
    int steps = static_cast<int>(std::ceil(std::hypot(b.x - a.x, b.y - a.y) * 2.0f)) + 1;
    for (int i = 0; i <= steps; ++i) {
        float t = static_cast<float>(i) / std::max(1, steps);
        int x = static_cast<int>(std::round(a.x + (b.x - a.x) * t));
        int y = static_cast<int>(std::round(a.y + (b.y - a.y) * t));
        for (int dy = -1; dy <= 1; ++dy) {
            for (int dx = -1; dx <= 1; ++dx) {
                int nx = x + dx;
                int ny = y + dy;
                if (nx >= 0 && nx < gw && ny >= 0 && ny < gh) {
                    mask[ny * gw + nx] = 1;
                }
            }
        }
    }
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
    s.info.fill_secondary = fill;
    s.info.fill_kind = VD_FILL_SOLID;
    s.info.stroke = stroke;
    s.info.stroke_width = stroke_width;
    s.info.opacity = 1.0f;
    s.info.visible = 1;
    s.info.locked = 0;
    s.info.closed = (closed != 0) ? 1 : 0;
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
            s.path_closed = (info->closed != 0);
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

size_t vd_doc_get_path_node_count(const VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    for (const auto& s : doc->state.shapes) {
        if (s.info.id == id && s.info.kind == VD_SHAPE_PATH) {
            return s.path_points.size();
        }
    }
    return 0;
}

int32_t vd_doc_get_path_nodes(const VdDocument* doc, uint64_t id, VdVec2* out_world_pts, size_t max_count) {
    if (!doc || !out_world_pts) return 0;
    for (const auto& s : doc->state.shapes) {
        if (s.info.id == id && s.info.kind == VD_SHAPE_PATH) {
            size_t n = std::min(max_count, s.path_points.size());
            Vec2 center{s.info.x + s.info.width * 0.5f, s.info.y + s.info.height * 0.5f};
            for (size_t i = 0; i < n; ++i) {
                Vec2 wp{
                    s.info.x + s.path_points[i].x * s.info.width,
                    s.info.y + s.path_points[i].y * s.info.height
                };
                wp = rotate_point(wp, center, s.info.rotation_deg);
                out_world_pts[i] = {wp.x, wp.y};
            }
            return static_cast<int32_t>(n);
        }
    }
    return 0;
}

int32_t vd_doc_set_path_nodes(VdDocument* doc, uint64_t id, const VdVec2* world_pts, size_t count) {
    if (!doc || !world_pts || count < 2) return 0;
    for (auto& s : doc->state.shapes) {
        if (s.info.id == id && s.info.kind == VD_SHAPE_PATH) {
            float min_x = world_pts[0].x, max_x = world_pts[0].x;
            float min_y = world_pts[0].y, max_y = world_pts[0].y;
            for (size_t i = 1; i < count; ++i) {
                min_x = std::min(min_x, world_pts[i].x);
                max_x = std::max(max_x, world_pts[i].x);
                min_y = std::min(min_y, world_pts[i].y);
                max_y = std::max(max_y, world_pts[i].y);
            }
            float w = std::max(1.0f, max_x - min_x);
            float h = std::max(1.0f, max_y - min_y);
            s.info.x = min_x;
            s.info.y = min_y;
            s.info.width = w;
            s.info.height = h;
            s.info.rotation_deg = 0.0f;
            s.path_points.resize(count);
            for (size_t i = 0; i < count; ++i) {
                s.path_points[i] = {(world_pts[i].x - min_x) / w, (world_pts[i].y - min_y) / h};
            }
            return 1;
        }
    }
    return 0;
}

int32_t vd_doc_convert_to_curves(VdDocument* doc, uint64_t id) {
    if (!doc) return 0;
    for (auto& s : doc->state.shapes) {
        if (s.info.id == id) {
            if (s.info.kind == VD_SHAPE_PATH) return 1;
            std::vector<Vec2> poly;
            bool closed = false;
            build_shape_polygon(s, poly, closed);
            if (poly.size() < 2) return 0;

            float min_x = poly[0].x, max_x = poly[0].x;
            float min_y = poly[0].y, max_y = poly[0].y;
            for (size_t i = 1; i < poly.size(); ++i) {
                min_x = std::min(min_x, poly[i].x);
                max_x = std::max(max_x, poly[i].x);
                min_y = std::min(min_y, poly[i].y);
                max_y = std::max(max_y, poly[i].y);
            }
            float w = std::max(1.0f, max_x - min_x);
            float h = std::max(1.0f, max_y - min_y);

            s.info.kind = VD_SHAPE_PATH;
            s.info.x = min_x;
            s.info.y = min_y;
            s.info.width = w;
            s.info.height = h;
            s.info.rotation_deg = 0.0f;
            s.info.closed = closed ? 1 : 0;
            s.path_closed = closed;
            s.path_points.resize(poly.size());
            for (size_t i = 0; i < poly.size(); ++i) {
                s.path_points[i] = {(poly[i].x - min_x) / w, (poly[i].y - min_y) / h};
            }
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
        if (closed && (s.info.fill.a > 0 || s.info.kind == VD_SHAPE_TEXT) && point_in_polygon(pt, poly)) {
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

size_t vd_doc_query_rect(const VdDocument* doc, float x0, float y0, float x1, float y1,
                         uint64_t* out_ids, size_t max_ids) {
    if (!doc || !out_ids || max_ids == 0) return 0;
    float rx0 = std::min(x0, x1);
    float rx1 = std::max(x0, x1);
    float ry0 = std::min(y0, y1);
    float ry1 = std::max(y0, y1);

    size_t count = 0;
    for (const auto& s : doc->state.shapes) {
        if (!s.info.visible || s.info.locked) continue;
        float sx0 = std::min(s.info.x, s.info.x + s.info.width);
        float sx1 = std::max(s.info.x, s.info.x + s.info.width);
        float sy0 = std::min(s.info.y, s.info.y + s.info.height);
        float sy1 = std::max(s.info.y, s.info.y + s.info.height);
        if (sx1 >= rx0 && sx0 <= rx1 && sy1 >= ry0 && sy0 <= ry1) {
            out_ids[count++] = s.info.id;
            if (count >= max_ids) break;
        }
    }
    return count;
}

VdSmartResult vd_recognize_smart_stroke(const VdVec2* points, size_t count) {
    VdSmartResult res{VD_PATTERN_LINE, 1.0f, 0.0f, 0.0f, 10.0f, 10.0f};
    if (!points || count < 2) return res;

    float min_x = points[0].x, max_x = points[0].x;
    float min_y = points[0].y, max_y = points[0].y;
    float total_len = 0.0f;
    for (size_t i = 0; i < count; ++i) {
        min_x = std::min(min_x, points[i].x);
        max_x = std::max(max_x, points[i].x);
        min_y = std::min(min_y, points[i].y);
        max_y = std::max(max_y, points[i].y);
        if (i > 0) {
            total_len += std::hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y);
        }
    }

    float w = std::max(1.0f, max_x - min_x);
    float h = std::max(1.0f, max_y - min_y);
    float diag = std::max(1.0f, std::hypot(w, h));
    Vec2 first{points[0].x, points[0].y};
    Vec2 last{points[count - 1].x, points[count - 1].y};
    float end_dist = std::hypot(last.x - first.x, last.y - first.y);

    // 1. Line score
    float max_dev = 0.0f;
    for (size_t i = 0; i < count; ++i) {
        float d = dist_point_to_segment({points[i].x, points[i].y}, first, last);
        max_dev = std::max(max_dev, d);
    }
    float straightness = (total_len > 1e-3f) ? clampf(end_dist / total_len, 0.0f, 1.0f) : 1.0f;
    float dev_ratio = clampf(max_dev / std::max(end_dist, 1.0f), 0.0f, 1.0f);
    float line_score = straightness * (1.0f - dev_ratio * 1.6f);
    if (end_dist < diag * 0.35f) {
        line_score *= 0.25f; // closed loop is not a line
    }

    // 2. Circle vs Square/Rectangle scores
    float cx = (min_x + max_x) * 0.5f;
    float cy = (min_y + max_y) * 0.5f;
    float rx = std::max(1.0f, w * 0.5f);
    float ry = std::max(1.0f, h * 0.5f);

    float sum_r = 0.0f;
    std::vector<float> radii(count);
    float edge_err_sum = 0.0f;
    for (size_t i = 0; i < count; ++i) {
        float nx = (points[i].x - cx) / rx;
        float ny = (points[i].y - cy) / ry;
        float r = std::hypot(nx, ny);
        radii[i] = r;
        sum_r += r;

        float dx = std::min(std::fabs(points[i].x - min_x), std::fabs(max_x - points[i].x));
        float dy = std::min(std::fabs(points[i].y - min_y), std::fabs(max_y - points[i].y));
        edge_err_sum += std::min(dx, dy) / std::max(w, h);
    }
    float mean_r = sum_r / static_cast<float>(count);
    float var_r = 0.0f;
    for (float r : radii) {
        var_r += (r - mean_r) * (r - mean_r);
    }
    float std_r = std::sqrt(var_r / static_cast<float>(count));
    float cv_r = std_r / std::max(0.01f, mean_r);
    float mean_edge_err = edge_err_sum / static_cast<float>(count);

    float closure = 1.0f - clampf(end_dist / diag, 0.0f, 1.0f);
    float aspect = std::min(w, h) / std::max(w, h);

    // Circle has very low radial variation (cv_r < 0.16) and higher edge error at corners
    float circle_score = closure * clampf(1.0f - cv_r * 3.8f, 0.0f, 1.0f) * (0.75f + 0.25f * aspect);
    if (mean_edge_err < 0.045f) {
        circle_score *= 0.72f; // hugs box edges too tightly -> probably rect/square
    }

    // Box score (Rectangle / Square)
    float box_score = closure * clampf(1.0f - mean_edge_err * 6.5f, 0.0f, 1.0f);
    float square_score = (aspect >= 0.78f) ? box_score * (0.85f + 0.15f * aspect) : box_score * 0.45f;
    float rect_score = (aspect < 0.78f) ? box_score : box_score * 0.78f;

    float best = line_score;
    int32_t pat = VD_PATTERN_LINE;
    if (circle_score > best) {
        best = circle_score;
        pat = VD_PATTERN_CIRCLE;
    }
    if (square_score > best) {
        best = square_score;
        pat = VD_PATTERN_SQUARE;
    }
    if (rect_score > best) {
        best = rect_score;
        pat = VD_PATTERN_RECT;
    }

    res.pattern = pat;
    res.confidence = clampf(best, 0.1f, 0.99f);
    if (pat == VD_PATTERN_LINE) {
        res.x = first.x;
        res.y = first.y;
        res.width = last.x - first.x;
        res.height = last.y - first.y;
    } else if (pat == VD_PATTERN_SQUARE || pat == VD_PATTERN_CIRCLE) {
        float side = (w + h) * 0.5f;
        res.x = cx - side * 0.5f;
        res.y = cy - side * 0.5f;
        res.width = side;
        res.height = side;
    } else {
        res.x = min_x;
        res.y = min_y;
        res.width = w;
        res.height = h;
    }
    return res;
}

uint64_t vd_doc_smart_fill(VdDocument* doc, float world_x, float world_y,
                           VdColor fill, VdColor stroke, float stroke_width) {
    if (!doc) return 0;
    const int gw = 384;
    const int gh = 384;
    float pw = doc->state.page_width;
    float ph = doc->state.page_height;
    if (world_x < 0.0f || world_y < 0.0f || world_x >= pw || world_y >= ph) {
        return 0;
    }

    std::vector<uint8_t> mask(gw * gh, 0);
    // Artboard border acts as boundary
    for (int x = 0; x < gw; ++x) {
        mask[x] = 1;
        mask[(gh - 1) * gw + x] = 1;
    }
    for (int y = 0; y < gh; ++y) {
        mask[y * gw] = 1;
        mask[y * gw + (gw - 1)] = 1;
    }

    auto to_grid = [&](Vec2 w) -> Vec2 {
        return {(w.x / pw) * (gw - 1), (w.y / ph) * (gh - 1)};
    };
    auto to_world = [&](int gx, int gy) -> VdVec2 {
        return {(static_cast<float>(gx) / (gw - 1)) * pw, (static_cast<float>(gy) / (gh - 1)) * ph};
    };

    std::vector<Vec2> poly;
    for (const auto& s : doc->state.shapes) {
        if (!s.info.visible) continue;
        bool closed = false;
        build_shape_polygon(s, poly, closed);
        if (poly.size() < 2) continue;
        for (size_t i = 0; i + 1 < poly.size(); ++i) {
            draw_mask_segment(mask, gw, gh, to_grid(poly[i]), to_grid(poly[i + 1]));
        }
        if (closed) {
            draw_mask_segment(mask, gw, gh, to_grid(poly.back()), to_grid(poly.front()));
        }
    }

    int sx = clampf(static_cast<int>((world_x / pw) * (gw - 1)), 1, gw - 2);
    int sy = clampf(static_cast<int>((world_y / ph) * (gh - 1)), 1, gh - 2);
    if (mask[sy * gw + sx] == 1) {
        return 0;
    }

    // Flood fill region = 2
    std::queue<std::pair<int, int>> q;
    q.push({sx, sy});
    mask[sy * gw + sx] = 2;
    int min_gx = sx, max_gx = sx, min_gy = sy, max_gy = sy;
    size_t filled_count = 0;

    while (!q.empty()) {
        auto [cx, cy] = q.front();
        q.pop();
        ++filled_count;
        min_gx = std::min(min_gx, cx);
        max_gx = std::max(max_gx, cx);
        min_gy = std::min(min_gy, cy);
        max_gy = std::max(max_gy, cy);

        const int dirs[4][2] = {{1, 0}, {-1, 0}, {0, 1}, {0, -1}};
        for (auto& d : dirs) {
            int nx = cx + d[0];
            int ny = cy + d[1];
            if (nx >= 0 && nx < gw && ny >= 0 && ny < gh && mask[ny * gw + nx] == 0) {
                mask[ny * gw + nx] = 2;
                q.push({nx, ny});
            }
        }
    }

    if (filled_count < 4) return 0;

    // Trace boundary of region 2 using Moore-Neighbor tracing
    int start_x = -1, start_y = -1;
    for (int y = min_gy; y <= max_gy && start_x < 0; ++y) {
        for (int x = min_gx; x <= max_gx; ++x) {
            if (mask[y * gw + x] == 2) {
                start_x = x;
                start_y = y;
                break;
            }
        }
    }
    if (start_x < 0) return 0;

    const int moore[8][2] = {
        {0, -1}, {1, -1}, {1, 0}, {1, 1},
        {0, 1}, {-1, 1}, {-1, 0}, {-1, -1}
    };
    std::vector<Vec2> contour;
    int cx = start_x, cy = start_y;
    int backtrack_dir = 6; // came from left
    for (size_t iter = 0; iter < 12000; ++iter) {
        VdVec2 wp = to_world(cx, cy);
        contour.push_back({wp.x, wp.y});

        int found_dir = -1;
        for (int k = 0; k < 8; ++k) {
            int d = (backtrack_dir + k) % 8;
            int nx = cx + moore[d][0];
            int ny = cy + moore[d][1];
            if (nx >= 0 && nx < gw && ny >= 0 && ny < gh && mask[ny * gw + nx] == 2) {
                found_dir = d;
                cx = nx;
                cy = ny;
                backtrack_dir = (d + 5) % 8;
                break;
            }
        }
        if (found_dir < 0 || (cx == start_x && cy == start_y && iter > 2)) {
            break;
        }
    }

    if (contour.size() < 3) return 0;
    std::vector<Vec2> simplified;
    rdp_simplify(contour, 2.0f, simplified);
    if (simplified.size() < 3) simplified = contour;

    std::vector<VdVec2> pts(simplified.size());
    for (size_t i = 0; i < simplified.size(); ++i) {
        pts[i] = {simplified[i].x, simplified[i].y};
    }

    vd_doc_push_undo(doc);
    uint64_t new_id = vd_doc_add_path(doc, pts.data(), pts.size(), 1, fill, stroke, stroke_width);
    if (new_id > 0) {
        for (auto& s : doc->state.shapes) {
            if (s.info.id == new_id) {
                std::snprintf(s.info.name, sizeof(s.info.name), "SmartFill %llu",
                              static_cast<unsigned long long>(new_id));
                break;
            }
        }
    }
    return new_id;
}

void vd_doc_render(const VdDocument* doc, const VdRenderParams* params, uint8_t* out_rgba, size_t buffer_len) {
    if (!doc || !params || !out_rgba) return;
    int bw = params->viewport_width;
    int bh = params->viewport_height;
    if (bw <= 0 || bh <= 0) return;
    if (buffer_len < static_cast<size_t>(bw) * static_cast<size_t>(bh) * 4) return;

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

    Vec2 p0 = to_screen({0.0f, 0.0f});
    Vec2 p1 = to_screen({doc->state.page_width, doc->state.page_height});
    int px0 = static_cast<int>(std::floor(p0.x));
    int py0 = static_cast<int>(std::floor(p0.y));
    int px1 = static_cast<int>(std::ceil(p1.x));
    int py1 = static_cast<int>(std::ceil(p1.y));

    fill_rect_px(out_rgba, bw, bh, px0 + 6, py0 + 6, px1 + 6, py1 + 6, {20, 20, 22, 140});
    fill_rect_px(out_rgba, bw, bh, px0, py0, px1, py1, {255, 255, 255, 255});

    if (params->show_grid && params->grid_size >= 4.0f) {
        float step = params->grid_size;
        VdColor grid_col{230, 234, 240, 255};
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

    bool aa = (params->anti_alias != 0);
    std::vector<Vec2> world_poly;
    std::vector<Vec2> screen_poly;
    for (const auto& s : doc->state.shapes) {
        if (!s.info.visible) continue;
        float op = clampf(s.info.opacity, 0.0f, 1.0f);

        if (s.info.kind == VD_SHAPE_TEXT) {
            VdColor tcol = s.info.fill;
            tcol.a = clamp_u8(static_cast<int>(tcol.a * op));
            render_text_shape(out_rgba, bw, bh, s, params->view_offset_x, params->view_offset_y, z, tcol);
            continue;
        }

        bool closed = false;
        build_shape_polygon(s, world_poly, closed);
        if (world_poly.empty()) continue;

        screen_poly.resize(world_poly.size());
        for (size_t i = 0; i < world_poly.size(); ++i) {
            screen_poly[i] = to_screen(world_poly[i]);
        }

        if (closed && (s.info.fill.a > 0 || s.info.fill_kind != VD_FILL_SOLID)) {
            rasterize_polygon(out_rgba, bw, bh, screen_poly, s.info, op, aa);
        }

        VdColor stroke = s.info.stroke;
        stroke.a = clamp_u8(static_cast<int>(stroke.a * op));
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

void vd_doc_render_page(const VdDocument* doc, uint8_t* out_rgba, int32_t width, int32_t height) {
    if (!doc || !out_rgba || width <= 0 || height <= 0) return;
    float z = static_cast<float>(width) / std::max(1.0f, doc->state.page_width);
    VdRenderParams params{
        doc->state.page_width * 0.5f,
        doc->state.page_height * 0.5f,
        z,
        width,
        height,
        0,
        0.0f,
        1
    };
    vd_doc_render(doc, &params, out_rgba, static_cast<size_t>(width) * static_cast<size_t>(height) * 4);
}

char* vd_doc_export_svg(const VdDocument* doc) {
    if (!doc) return nullptr;
    std::ostringstream oss;
    oss << "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\""
        << doc->state.page_width << "\" height=\"" << doc->state.page_height
        << "\" viewBox=\"0 0 " << doc->state.page_width << " " << doc->state.page_height << "\">\n";

    oss << "  <defs>\n";
    for (const auto& s : doc->state.shapes) {
        if (s.info.fill_kind == VD_FILL_LINEAR_GRADIENT) {
            oss << "    <linearGradient id=\"grad_" << s.info.id << "\" x1=\"0%\" y1=\"0%\" x2=\"100%\" y2=\"0%\" gradientTransform=\"rotate("
                << s.info.gradient_angle_deg << " 0.5 0.5)\">\n"
                << "      <stop offset=\"0%\" stop-color=\"" << rgba_to_hex(s.info.fill) << "\" />\n"
                << "      <stop offset=\"100%\" stop-color=\"" << rgba_to_hex(s.info.fill_secondary) << "\" />\n"
                << "    </linearGradient>\n";
        } else if (s.info.fill_kind == VD_FILL_RADIAL_GRADIENT) {
            oss << "    <radialGradient id=\"grad_" << s.info.id << "\">\n"
                << "      <stop offset=\"0%\" stop-color=\"" << rgba_to_hex(s.info.fill) << "\" />\n"
                << "      <stop offset=\"100%\" stop-color=\"" << rgba_to_hex(s.info.fill_secondary) << "\" />\n"
                << "    </radialGradient>\n";
        }
    }
    oss << "  </defs>\n";

    std::vector<Vec2> poly;
    for (const auto& s : doc->state.shapes) {
        if (!s.info.visible) continue;
        const auto& info = s.info;
        float cx = info.x + info.width * 0.5f;
        float cy = info.y + info.height * 0.5f;

        std::string fill_str;
        if (info.fill_kind != VD_FILL_SOLID) {
            fill_str = "url(#grad_" + std::to_string(info.id) + ")";
        } else {
            fill_str = (info.fill.a == 0) ? "none" : rgba_to_hex(info.fill);
        }

        std::string stroke_str = (info.stroke.a == 0 || info.stroke_width <= 0.0f) ? "none" : rgba_to_hex(info.stroke);
        float fill_op = (info.fill.a / 255.0f) * info.opacity;
        float stroke_op = (info.stroke.a / 255.0f) * info.opacity;

        oss << "  ";
        if (info.kind == VD_SHAPE_TEXT) {
            oss << "<text x=\"" << info.x << "\" y=\"" << (info.y + info.font_size)
                << "\" font-size=\"" << info.font_size << "\" fill=\"" << rgba_to_hex(info.fill)
                << "\" fill-opacity=\"" << fill_op << "\">" << info.text << "</text>\n";
            continue;
        } else if (info.kind == VD_SHAPE_RECT) {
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
            oss << (closed ? "<polygon points=\"" : "<polyline points=\"");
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
