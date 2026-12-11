//! Strony systemów na drugim kwadratowym ekranie (SD / EICAS): FUEL, ELEC, HYD i DOOR.
//! Tylko prawdziwe dane z symulatora – strony, których samolot nie podaje, nie ma na liście.

use super::data::FlightData;
use super::gfx::*;
use opentakeoff_core::proto::SysItem;

const GREEN: Argb = 0xFF2BF22B;
const CYAN: Argb = 0xFF1FE6FF;
const DIM: Argb = 0xFF707070;

pub const STATUS: i32 = 0;
pub const FUEL: i32 = 1;
pub const ELEC: i32 = 2;
pub const HYD: i32 = 3;
pub const DOOR: i32 = 4;

/// Czy samolot podaje dane tej strony.
pub fn available(d: &FlightData, page: i32) -> bool {
    let s = d.systems.as_ref();
    match page {
        FUEL => d.fuel_tanks.is_some_and(|t| t.0 + t.1 + t.2 > 1.0),
        ELEC => s.is_some_and(|s| !s.elec.is_empty()),
        HYD => s.is_some_and(|s| !s.hyd.is_empty()),
        DOOR => s.is_some_and(|s| s.doors.is_some()),
        _ => true,
    }
}

/// Rysuje stronę; false – samolot jej nie ma (zostaje ekran stanu).
pub fn draw(c: &mut Canvas, d: &FlightData, page: i32, w: f32, h: f32) -> bool {
    if page == STATUS || !available(d, page) {
        return false;
    }
    c.rect(0.0, 0.0, w, h, BLACK);
    let s = w.min(h);
    let (ox, oy) = ((w - s) / 2.0, (h - s) / 2.0);
    let title = match page {
        FUEL => "FUEL",
        ELEC => "ELEC",
        HYD => "HYD",
        _ => "DOOR",
    };
    let fs = s * 0.05;
    c.text_f(title, ox + s * 0.04, oy + s * 0.06, fs, WHITE, Align::Left, Face::CondBold);
    let tw = text_width(title, fs, Face::CondBold);
    c.line(ox + s * 0.04, oy + s * 0.095, ox + s * 0.04 + tw, oy + s * 0.095, WHITE, s * 0.004);
    let none = Vec::new();
    let sys = d.systems.as_ref();
    match page {
        FUEL => fuel(c, d, ox, oy, s),
        ELEC => elec(c, sys.map(|x| &x.elec).unwrap_or(&none), ox, oy, s),
        HYD => hyd(c, sys.map(|x| &x.hyd).unwrap_or(&none), ox, oy, s),
        _ => doors(c, sys.and_then(|x| x.doors.as_ref()).unwrap_or(&none), ox, oy, s),
    }
    true
}

fn fuel(c: &mut Canvas, d: &FlightData, ox: f32, oy: f32, s: f32) {
    let (l, m, r) = d.fuel_tanks.unwrap_or((0.0, 0.0, 0.0));
    let fs = s * 0.05;
    // Skrzydła: skośne zbiorniki po bokach, środkowy w kadłubie
    let y0 = oy + s * 0.42;
    let y1 = oy + s * 0.58;
    let x = |f: f32| ox + f * s;
    c.poly(0, WHITE, s * 0.004, &[x(0.04), y0 + s * 0.06, x(0.36), y0, x(0.36), y1, x(0.04), y1]);
    c.poly(0, WHITE, s * 0.004, &[x(0.36), y0, x(0.64), y0, x(0.64), y1, x(0.36), y1]);
    c.poly(0, WHITE, s * 0.004, &[x(0.64), y0, x(0.96), y0 + s * 0.06, x(0.96), y1, x(0.64), y1]);
    for (cx, v, name) in [(0.21, l, "LEFT"), (0.5, m, "CTR"), (0.79, r, "RIGHT")] {
        c.text_f(name, x(cx), y0 - s * 0.04, fs * 0.75, WHITE, Align::Center, Face::Cond);
        c.text_f(&format!("{}", roundi(v)), x(cx), (y0 + y1) / 2.0 + s * 0.02, fs, GREEN, Align::Center, Face::Mono);
    }
    // Różnica między skrzydłami
    let diff = (l - r).abs();
    let big = l.max(r);
    if big > 100.0 && diff > big * 0.2 {
        c.text_f("FUEL IMBALANCE", x(0.5), y1 + s * 0.07, fs * 0.8, AMBER, Align::Center, Face::Cond);
    }
    // Przepływ do silników
    let n = d.engines.len();
    for (i, e) in d.engines.iter().enumerate() {
        let cx = x((i as f32 + 1.0) / (n as f32 + 1.0));
        let running = e.ff > 1.0;
        let col = if running { GREEN } else { DIM };
        c.line(cx, oy + s * 0.27, cx, y0 - s * 0.075, col, s * 0.006);
        c.text_f(&format!("{}", i + 1), cx, oy + s * 0.13, fs * 0.85, WHITE, Align::Center, Face::CondBold);
        c.text_f(&if e.ff.is_nan() { "XX".into() } else { format!("{}", roundi(e.ff)) }, cx, oy + s * 0.19, fs * 0.9, if e.ff.is_nan() { AMBER } else { col }, Align::Center, Face::Mono);
        c.text_f("KG/H", cx, oy + s * 0.24, fs * 0.55, CYAN, Align::Center, Face::Cond);
    }
    // Zapas i czas lotu przy obecnym zużyciu
    let y = oy + s * 0.78;
    c.line(x(0.04), y - s * 0.06, x(0.96), y - s * 0.06, DIM, s * 0.003);
    c.text_f("FOB", x(0.06), y, fs * 0.85, WHITE, Align::Left, Face::Cond);
    c.text_f(&if d.fuel_kg.is_nan() { "XX".into() } else { format!("{}", roundi(d.fuel_kg)) }, x(0.40), y, fs * 1.1, GREEN, Align::Right, Face::Mono);
    c.text_f("KG", x(0.42), y, fs * 0.7, CYAN, Align::Left, Face::Cond);
    let ff: f32 = d.engines.iter().map(|e| e.ff).filter(|v| v.is_finite()).sum();
    if ff > 20.0 && d.fuel_kg.is_finite() {
        let min = (d.fuel_kg / ff * 60.0) as i32;
        c.text_f("ENDURANCE", x(0.54), y, fs * 0.75, WHITE, Align::Left, Face::Cond);
        c.text_f(&format!("{}:{:02}", min / 60, min % 60), x(0.95), y, fs * 1.1, GREEN, Align::Right, Face::Mono);
    }
}

fn elec(c: &mut Canvas, items: &[SysItem], ox: f32, oy: f32, s: f32) {
    let cols = 3usize;
    let rows = items.len().div_ceil(cols).max(1);
    let (cw, ch) = (s * 0.92 / cols as f32, (s * 0.80 / rows as f32).min(s * 0.2));
    let fs = (ch * 0.28).min(s * 0.05);
    for (i, it) in items.iter().enumerate() {
        let x = ox + s * 0.04 + (i % cols) as f32 * cw;
        let y = oy + s * 0.14 + (i / cols) as f32 * ch;
        let col = if it.on { GREEN } else { AMBER };
        c.frame(x + s * 0.012, y + s * 0.012, x + cw - s * 0.012, y + ch - s * 0.012, if it.on { WHITE } else { DIM }, s * 0.004);
        c.text_f(&it.name, x + cw / 2.0, y + ch * 0.34, fs * 0.95, if it.on { WHITE } else { AMBER }, Align::Center, Face::CondBold);
        let v = if it.unit.is_empty() { if it.on { "ON".to_string() } else { "OFF".to_string() } } else { format!("{} {}", roundi(it.value as f32), it.unit) };
        c.text_f(&v, x + cw / 2.0, y + ch * 0.68, fs, col, Align::Center, Face::Mono);
    }
}

fn hyd(c: &mut Canvas, items: &[SysItem], ox: f32, oy: f32, s: f32) {
    let top = items.iter().map(|i| i.value).fold(0.0, f64::max);
    // Instalacje 3000 psi i nowsze 5000 psi (787, A350, A380)
    let (max, nominal) = if top > 4_000.0 { (6_000.0, 5_000.0) } else { (4_000.0, 3_000.0) };
    let n = items.len().max(1) as f32;
    let fs = s * 0.05;
    let (y0, y1) = (oy + s * 0.25, oy + s * 0.78);
    for (i, it) in items.iter().enumerate() {
        let cx = ox + s * (i as f32 + 1.0) / (n + 1.0);
        let low = it.value < nominal * 0.5;
        let col = if low { AMBER } else { GREEN };
        c.text_f(&it.name, cx, oy + s * 0.19, fs, if low { AMBER } else { WHITE }, Align::Center, Face::CondBold);
        let bw = s * 0.035;
        c.frame(cx - bw, y0, cx + bw, y1, DIM, s * 0.004);
        let f = (it.value / max).clamp(0.0, 1.0) as f32;
        if f > 0.0 {
            c.rect(cx - bw + s * 0.006, y1 - (y1 - y0) * f, cx + bw - s * 0.006, y1, col);
        }
        // Ciśnienie nominalne
        let ny = y1 - (y1 - y0) * (nominal / max) as f32;
        c.line(cx - bw * 1.5, ny, cx + bw * 1.5, ny, CYAN, s * 0.005);
        c.text_f(&format!("{}", (it.value / 50.0).round() as i32 * 50), cx, oy + s * 0.84, fs * 1.05, col, Align::Center, Face::Mono);
        c.text_f("PSI", cx, oy + s * 0.90, fs * 0.65, CYAN, Align::Center, Face::Cond);
    }
}

fn doors(c: &mut Canvas, items: &[SysItem], ox: f32, oy: f32, s: f32) {
    let fs = s * 0.05;
    // Kadłub widziany z góry
    let cx = ox + s * 0.28;
    let (r, y0, y1) = (s * 0.085, oy + s * 0.24, oy + s * 0.88);
    let open = !items.is_empty();
    let col = if open { AMBER } else { GREEN };
    c.arc(cx - r, y0 - r * 1.2, cx + r, y0 + r * 1.2, 180.0, 180.0, WHITE, s * 0.005);
    c.line(cx - r, y0, cx - r, y1 - r * 1.5, WHITE, s * 0.005);
    c.line(cx + r, y0, cx + r, y1 - r * 1.5, WHITE, s * 0.005);
    c.polyline(WHITE, s * 0.005, &[cx - r, y1 - r * 1.5, cx, y1, cx + r, y1 - r * 1.5]);
    c.polyline(WHITE, s * 0.005, &[cx - r, oy + s * 0.46, cx - s * 0.24, oy + s * 0.60, cx - s * 0.24, oy + s * 0.64, cx - r, oy + s * 0.57]);
    c.polyline(WHITE, s * 0.005, &[cx + r, oy + s * 0.46, cx + s * 0.24, oy + s * 0.60, cx + s * 0.24, oy + s * 0.64, cx + r, oy + s * 0.57]);
    let x = ox + s * 0.58;
    if !open {
        c.text_f("ALL CLOSED", x, oy + s * 0.30, fs, col, Align::Left, Face::CondBold);
        return;
    }
    for (i, it) in items.iter().take(8).enumerate() {
        let y = oy + s * (0.24 + i as f32 * 0.08);
        c.text_f(&it.name, x, y, fs * 0.9, col, Align::Left, Face::CondBold);
        c.text_f(&format!("{}%", roundi(it.value as f32)), ox + s * 0.95, y, fs * 0.9, col, Align::Right, Face::Mono);
    }
}
