# Modding & Plugins Guide (VectorDraw RS)

VectorDraw RS supports **two levels of customization**:
1. **No-compile `.vdmod` Script Plugins** (drop into `./plugins/` or edit live inside the app).
2. **Full Open-Source Mods** (MIT licensed C++17 engine + Rust `egui` UI).

---

## 1. Script Plugins (`.vdmod`)

Place any `.vdmod` file inside the `plugins/` folder next to `VectorDraw-RS-x64.exe`, or click **Plugins / Mods** in the top bar to write and run scripts live.

### Built-in Variables & Math
- `page_w`, `page_h` — current artboard dimensions
- `pi` — `3.14159265`
- `sel_count` — number of currently selected objects
- Math functions: `sin(x)`, `cos(x)`, `abs(x)`, `sqrt(x)`
- Loops: `for i in 0..20` ... `end`

### API Functions
- `add_rect(x, y, w, h, r, g, b, a)`
- `add_rect_grad(x, y, w, h, r1, g1, b1, r2, g2, b2, angle_deg)`
- `add_ellipse(x, y, w, h, r, g, b, a)`
- `add_star(x, y, w, h, points, inner_ratio, r, g, b, a)`
- `add_line(x0, y0, x1, y1, r, g, b, stroke_width)`
- `add_text(x, y, font_size, "TEXT", r, g, b)`
- `rotate_selected(deg)`

### Example (`plugins/spiral_stars.vdmod`)
```text
cx = page_w * 0.5
cy = page_h * 0.5
for i in 0..24
  ang = i * 0.45
  rad = 25 + i * 11
  x = cx + cos(ang) * rad - 18
  y = cy + sin(ang) * rad - 18
  add_star(x, y, 36, 36, 5, 0.45, 255, 180, 60, 230)
end
```

---

## 2. Full Open-Source Mods (C++ & Rust)

- **C++17 Vector Engine:** `engine/include/vectordraw_engine.h` & `engine/src/vectordraw_engine.cpp`
- **Rust FFI & UI:** `src/ffi.rs`, `src/app.rs`, `src/plugins.rs`
- Build & test locally:
  ```bash
  cargo test
  cargo build --release
  ```
