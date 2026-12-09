//! Pogoda na trasie planu: pionowy przekrój jak na mapach pogody dla pilotów – teren, chmury, opady,
//! izoterma 0 °C, strefy oblodzenia i wiatr na poziomach ciśnienia (Open-Meteo, bez klucza), a na tym
//! profil lotu z czasem przelotu z wiatrem. Każda kolumna pogody pochodzi z godziny, o której samolot
//! będzie nad nią. Dane pobieramy w tle i trzymamy w pamięci dla bieżącej trasy.

use std::sync::Arc;
use std::time::Duration;

use opentakeoff_core::lang::tr;
use opentakeoff_core::navdata::math;
use opentakeoff_core::trf;
use parking_lot::Mutex;

use crate::avionics::gfx::*;

/// Poziomy ciśnienia od ok. 300 ft do FL340.
const LEVELS: [i32; 9] = [1000, 925, 850, 700, 600, 500, 400, 300, 250];
const HOURS: usize = 48;

pub struct Level {
    pub h_ft: Vec<f32>,
    pub cloud: Vec<f32>,
    pub wdir: Vec<f32>,
    pub wkt: Vec<f32>,
    pub temp: Vec<f32>,
}

pub struct Column {
    pub dist: f64,
    pub levels: Vec<Level>,
    pub frz_ft: Vec<f32>,
    pub rain: Vec<f32>,
}

pub struct RouteWx {
    pub total: f64,
    /// (odległość od startu NM, teren ft)
    pub terrain: Vec<(f64, f32)>,
    pub cols: Vec<Column>,
    /// Początek kolejnych godzin prognozy (Unix ms, UTC).
    pub hours: Vec<i64>,
    /// Kurs w kolejnych próbkach terenu – do składowej wiatru wzdłuż trasy.
    pub course: Vec<(f64, f64)>,
}

fn at(v: &[f32], i: usize) -> f32 {
    v.get(i).copied().unwrap_or(f32::NAN)
}

impl RouteWx {
    pub fn terrain_at(&self, d: f64) -> f32 {
        let t = &self.terrain;
        if t.is_empty() {
            return 0.0;
        }
        let i = t.iter().position(|p| p.0 >= d).unwrap_or(t.len() - 1);
        if i == 0 {
            return t[0].1;
        }
        let (a, b) = (t[i - 1], t[i]);
        let f = ((d - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0) as f32;
        a.1 + (b.1 - a.1) * f
    }

    pub fn course_at(&self, d: f64) -> f64 {
        self.course.iter().min_by(|a, b| (a.0 - d).abs().total_cmp(&(b.0 - d).abs())).map(|c| c.1).unwrap_or(0.0)
    }

    pub fn hour_pos(&self, ms: i64) -> usize {
        let Some(&h0) = self.hours.first() else { return 0 };
        (((ms - h0) as f64 / 3_600_000.0).round().max(0.0) as usize).min(self.hours.len().saturating_sub(1))
    }

    pub fn column_at(&self, d: f64) -> &Column {
        self.cols.iter().min_by(|a, b| (a.dist - d).abs().total_cmp(&(b.dist - d).abs())).unwrap()
    }

    /// Wiatr (kierunek, kt) i temperatura na wysokości `alt` w kolumnie, o godzinie `hi`.
    pub fn wind_at(&self, col: &Column, alt: f64, hi: usize) -> Option<(f64, f64, f64)> {
        let lv: Vec<&Level> = col.levels.iter().filter(|l| !at(&l.h_ft, hi).is_nan() && !at(&l.wkt, hi).is_nan() && !at(&l.wdir, hi).is_nan()).collect();
        if lv.is_empty() {
            return None;
        }
        let comps = |l: &Level| {
            let r = (at(&l.wdir, hi) as f64).to_radians();
            let s = at(&l.wkt, hi) as f64;
            (s * r.sin(), s * r.cos(), at(&l.temp, hi) as f64)
        };
        let up = lv.iter().position(|l| at(&l.h_ft, hi) as f64 >= alt);
        let (u, v, t) = match up {
            Some(0) => comps(lv[0]),
            None => comps(lv[lv.len() - 1]),
            Some(i) => {
                let (a, b) = (lv[i - 1], lv[i]);
                let (ha, hb) = (at(&a.h_ft, hi) as f64, at(&b.h_ft, hi) as f64);
                let f = ((alt - ha) / (hb - ha).max(1.0)).clamp(0.0, 1.0);
                let (ca, cb) = (comps(a), comps(b));
                (ca.0 + (cb.0 - ca.0) * f, ca.1 + (cb.1 - ca.1) * f, ca.2 + (cb.2 - ca.2) * f)
            }
        };
        Some(((u.atan2(v).to_degrees() + 360.0) % 360.0, (u * u + v * v).sqrt(), t))
    }
}

/// Składowa wiatru wzdłuż kursu (+ w plecy).
pub fn tailwind(dir: f64, spd: f64, course: f64) -> f64 {
    -spd * (dir - course).to_radians().cos()
}

// ---------- pobieranie ----------

#[derive(Default)]
struct Cache {
    key: String,
    busy: bool,
    data: Option<Arc<RouteWx>>,
    error: Option<String>,
}

static CACHE: Mutex<Cache> = Mutex::new(Cache { key: String::new(), busy: false, data: None, error: None });

pub enum Status {
    Ready(Arc<RouteWx>),
    Loading,
    Error(String),
}

/// Punkt na łamanej trasy w odległości `d` (punkty: lat, lon, odległość od startu).
fn along(pts: &[(f64, f64, f64)], d: f64) -> (f64, f64) {
    let i = pts.iter().position(|p| p.2 >= d).unwrap_or(pts.len() - 1);
    if i == 0 {
        return (pts[0].0, pts[0].1);
    }
    let (a, b) = (pts[i - 1], pts[i]);
    let f = ((d - a.2) / (b.2 - a.2).max(1e-6)).clamp(0.0, 1.0);
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

fn coords(p: &[(f64, f64)]) -> (String, String) {
    (
        p.iter().map(|x| format!("{:.4}", x.0)).collect::<Vec<_>>().join(","),
        p.iter().map(|x| format!("{:.4}", x.1)).collect::<Vec<_>>().join(","),
    )
}

fn get(url: &str) -> Result<serde_json::Value, String> {
    let body = ureq::get(url)
        .set("User-Agent", "OpenTakeoff-Windows")
        .timeout(Duration::from_secs(40))
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn floats(v: &serde_json::Value) -> Vec<f32> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().map(|f| f as f32).unwrap_or(f32::NAN)).collect()).unwrap_or_default()
}

fn load(pts: Vec<(f64, f64, f64)>, elev0: Option<f64>, elev1: Option<f64>) -> Result<RouteWx, String> {
    let total = pts.last().map(|p| p.2).unwrap_or(0.0);
    if pts.len() < 2 || total < 1.0 {
        return Err(tr("Za krótka trasa").to_string());
    }
    let nt = ((total / 1.5).round() as usize).clamp(40, 300);
    let nw = ((total / 15.0).round() as usize).clamp(5, 24);
    let tpts: Vec<(f64, f64, f64)> = (0..=nt).map(|i| {
        let d = total * i as f64 / nt as f64;
        let (la, lo) = along(&pts, d);
        (la, lo, d)
    }).collect();
    let wd: Vec<f64> = (0..nw).map(|i| total * i as f64 / (nw - 1) as f64).collect();
    let wpts: Vec<(f64, f64)> = wd.iter().map(|&d| along(&pts, d)).collect();

    // teren, po 100 punktów na zapytanie
    let mut terrain = Vec::with_capacity(tpts.len());
    for chunk in tpts.chunks(100) {
        let ll: Vec<(f64, f64)> = chunk.iter().map(|p| (p.0, p.1)).collect();
        let (la, lo) = coords(&ll);
        let v = get(&format!("https://api.open-meteo.com/v1/elevation?latitude={la}&longitude={lo}")).unwrap_or_default();
        let e = floats(&v["elevation"]);
        for (i, p) in chunk.iter().enumerate() {
            let m = at(&e, i);
            terrain.push((p.2, if m.is_nan() { 0.0 } else { m.max(0.0) / 0.3048 }));
        }
    }
    if let (Some(e), Some(f)) = (elev0, terrain.first_mut()) {
        f.1 = e as f32;
    }
    if let (Some(e), Some(l)) = (elev1, terrain.last_mut()) {
        l.1 = e as f32;
    }
    let course: Vec<(f64, f64)> = tpts.windows(2).map(|w| (w[0].2, math::bearing_deg(w[0].0, w[0].1, w[1].0, w[1].1))).collect();

    let mut vars = vec!["freezing_level_height".to_string(), "precipitation".to_string()];
    for p in LEVELS {
        for v in ["cloud_cover", "wind_speed", "wind_direction", "temperature", "geopotential_height"] {
            vars.push(format!("{v}_{p}hPa"));
        }
    }
    let (la, lo) = coords(&wpts);
    let v = get(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={la}&longitude={lo}&hourly={}&wind_speed_unit=kn&forecast_hours={HOURS}&timezone=GMT",
        vars.join(",")
    ))?;
    let objs: Vec<&serde_json::Value> = match &v {
        serde_json::Value::Array(a) => a.iter().collect(),
        o => vec![o],
    };
    let mut hours = Vec::new();
    let mut cols = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        let h = &o["hourly"];
        if hours.is_empty() {
            hours = h["time"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| chrono::NaiveDateTime::parse_from_str(t.as_str()?, "%Y-%m-%dT%H:%M").ok())
                        .map(|t| t.and_utc().timestamp_millis())
                        .collect()
                })
                .unwrap_or_default();
        }
        let levels = LEVELS
            .iter()
            .filter_map(|p| {
                let gph = floats(&h[format!("geopotential_height_{p}hPa")]);
                (!gph.is_empty()).then(|| Level {
                    h_ft: gph.iter().map(|m| m / 0.3048).collect(),
                    cloud: floats(&h[format!("cloud_cover_{p}hPa")]),
                    wdir: floats(&h[format!("wind_direction_{p}hPa")]),
                    wkt: floats(&h[format!("wind_speed_{p}hPa")]),
                    temp: floats(&h[format!("temperature_{p}hPa")]),
                })
            })
            .collect();
        cols.push(Column {
            dist: wd.get(i).copied().unwrap_or(0.0),
            levels,
            frz_ft: floats(&h["freezing_level_height"]).iter().map(|m| m / 0.3048).collect(),
            rain: floats(&h["precipitation"]),
        });
    }
    if cols.is_empty() || hours.is_empty() {
        return Err(tr("Brak prognozy dla trasy").to_string());
    }
    Ok(RouteWx { total, terrain, cols, hours, course })
}

/// Dane pogody dla trasy `key` (punkty: lat, lon, odległość od startu); pierwsze wywołanie zaczyna
/// pobieranie w tle, a po nim `done` odświeża widok w wątku okna.
pub fn ensure(key: &str, pts: Vec<(f64, f64, f64)>, elev0: Option<f64>, elev1: Option<f64>, force: bool, done: fn()) -> Status {
    {
        let mut c = CACHE.lock();
        if c.key == key && !force {
            if let Some(d) = &c.data {
                return Status::Ready(d.clone());
            }
            if c.busy {
                return Status::Loading;
            }
            if let Some(e) = &c.error {
                return Status::Error(e.clone());
            }
        }
        if c.busy && c.key == key {
            return Status::Loading;
        }
        c.key = key.to_string();
        c.busy = true;
        c.data = None;
        c.error = None;
    }
    let key = key.to_string();
    std::thread::spawn(move || {
        let res = load(pts, elev0, elev1);
        {
            let mut c = CACHE.lock();
            if c.key != key {
                return;
            }
            c.busy = false;
            match res {
                Ok(d) => c.data = Some(Arc::new(d)),
                Err(e) => {
                    opentakeoff_core::log::warn(&format!("pogoda na trasie: {e}"));
                    c.error = Some(e);
                }
            }
        }
        crate::app::later(done);
    });
    Status::Loading
}

// ---------- lot po profilu ----------

pub struct Sim {
    pub pts: Vec<(f64, f64, f64)>,
    pub total_min: f64,
    pub nowind_min: f64,
    pub avg_tail: f64,
    pub cruise: f64,
    pub toc: f64,
    pub tod: f64,
}

impl Sim {
    fn interp(&self, d: f64, f: impl Fn(&(f64, f64, f64)) -> f64) -> f64 {
        let i = self.pts.iter().position(|p| p.0 >= d).unwrap_or(self.pts.len() - 1);
        if i == 0 {
            return f(&self.pts[0]);
        }
        let (a, b) = (&self.pts[i - 1], &self.pts[i]);
        let t = ((d - a.0) / (b.0 - a.0).max(1e-9)).clamp(0.0, 1.0);
        f(a) + (f(b) - f(a)) * t
    }
    pub fn alt_at(&self, d: f64) -> f64 {
        self.interp(d, |p| p.1)
    }
    pub fn min_at(&self, d: f64) -> f64 {
        self.interp(d, |p| p.2)
    }
}

/// Wznoszenie i zniżanie 500 ft/min, prędkość względem ziemi = TAS + składowa wiatru na bieżącej wysokości.
pub fn simulate(wx: &RouteWx, tas: f64, cruise_ft: f64, depart_ms: i64, wind: bool) -> Sim {
    const RATE: f64 = 500.0;
    let step = (wx.total / 400.0).clamp(0.2, 2.0);
    let e0 = wx.terrain.first().map(|t| t.1 as f64).unwrap_or(0.0);
    let e1 = wx.terrain.last().map(|t| t.1 as f64).unwrap_or(0.0);
    let cruise = cruise_ft.max(e0.max(e1) + 1000.0);
    let (mut d, mut alt, mut t) = (0.0f64, e0, 0.0f64);
    let (mut toc, mut tod) = (f64::NAN, f64::NAN);
    let (mut tail_sum, mut n) = (0.0, 0);
    let mut pts = vec![(d, alt, t)];
    while d < wx.total {
        let hi = wx.hour_pos(depart_ms + (t * 60_000.0) as i64);
        let tail = if wind { wx.wind_at(wx.column_at(d), alt, hi).map(|w| tailwind(w.0, w.1, wx.course_at(d))).unwrap_or(0.0) } else { 0.0 };
        let gs = (tas + tail).max(tas * 0.3);
        let seg = step.min(wx.total - d);
        let dt = seg / gs * 60.0;
        let need = (alt - e1) / RATE * gs / 60.0;
        if !tod.is_nan() || wx.total - d <= need + seg {
            if tod.is_nan() {
                tod = d;
            }
            alt = (alt - RATE * dt).max(e1);
        } else if alt < cruise {
            alt = (alt + RATE * dt).min(cruise);
            if alt >= cruise && toc.is_nan() {
                toc = d + seg;
            }
        }
        d += seg;
        t += dt;
        tail_sum += tail;
        n += 1;
        pts.push((d, alt, t));
    }
    let nowind_min = if wind { simulate(wx, tas, cruise_ft, depart_ms, false).total_min } else { t };
    Sim {
        pts,
        total_min: t,
        nowind_min,
        avg_tail: if n > 0 { tail_sum / n as f64 } else { 0.0 },
        cruise,
        toc: if toc.is_nan() { wx.total / 2.0 } else { toc },
        tod: if tod.is_nan() { wx.total / 2.0 } else { tod },
    }
}

// ---------- rysunek ----------

const SKY_TOP: Argb = 0xFF14305C;
const SKY_BOTTOM: Argb = 0xFF3B6CA6;
const GROUND: Argb = 0xFF6B4423;
const GROUND_EDGE: Argb = 0xFF9A6A3A;
const PROFILE: Argb = 0xFFE040FB;
const FREEZING: Argb = 0xFFE53935;
const ICING: Argb = 0xFF7FC4FF;
const RAIN: Argb = 0xFFB3D4F5;
const LABEL: Argb = 0xFFEAF2FF;

fn fl(ft: f64) -> String {
    format!("FL{:03}", (ft / 100.0).round() as i64)
}

fn hmin(min: f64) -> String {
    let m = min.round() as i64;
    if m >= 60 {
        format!("{}h{:02}min", m / 60, m % 60)
    } else {
        format!("{m}min")
    }
}

fn local_hm(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

pub fn local_day_hm(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|t| t.with_timezone(&chrono::Local).format("%d.%m %H:%M").to_string()).unwrap_or_default()
}

/// Komunikat zamiast przekroju (ładowanie, błąd, brak trasy).
pub fn draw_message(c: &mut Canvas, text: &str, w: f32, h: f32, k: f32) {
    c.rect_vgrad(0.0, 0.0, w, h, 0.0, SKY_TOP, h, SKY_BOTTOM);
    c.text_f(text, w / 2.0, h / 2.0, 13.0 * k, LABEL, Align::Center, Face::Cond);
}

/// Przekrój: `labels` – punkty trasy (odległość, nazwa) podpisane pod spodem.
pub fn draw(c: &mut Canvas, wx: &RouteWx, sim: &Sim, depart_ms: i64, labels: &[(f64, String)], w: f32, h: f32, k: f32) {
    let (left, top, bottom) = (52.0 * k, 46.0 * k, 40.0 * k);
    let plot_w = w - left - 8.0 * k;
    let plot_h = h - top - bottom;
    let max_terrain = wx.terrain.iter().map(|t| t.1 as f64).fold(0.0, f64::max);
    let max_ft = 10_000f64.max(sim.cruise + 4000.0).max(max_terrain + 4000.0).min(38_000.0);
    let x = |d: f64| left + (d / wx.total) as f32 * plot_w;
    let y = |ft: f64| top + plot_h * (1.0 - (ft / max_ft) as f32);

    c.rect_vgrad(0.0, 0.0, w, top + plot_h, 0.0, SKY_TOP, top + plot_h, SKY_BOTTOM);

    // poziomy
    let step = if max_ft <= 16_000.0 { 2500 } else { 5000 };
    let mut g = step;
    while (g as f64) < max_ft {
        let yy = y(g as f64);
        c.line(left, yy, w, yy, alpha(WHITE, 0x1F), 1.0 * k);
        c.text_f(&fl(g as f64), left - 6.0 * k, yy, 10.0 * k, LABEL, Align::Right, Face::Mono);
        g += step;
    }

    let col_h: Vec<usize> = wx.cols.iter().map(|col| wx.hour_pos(depart_ms + (sim.min_at(col.dist) * 60_000.0) as i64)).collect();
    let col_w = plot_w / (wx.cols.len().max(2) - 1) as f32;
    let bounds = |col: &Column, k_: usize, hi: usize, hgt: f32| -> (f32, f32) {
        let below = col.levels.get(k_.wrapping_sub(1)).map(|l| at(&l.h_ft, hi)).filter(|v| !v.is_nan()).unwrap_or(hgt - 1500.0);
        let above = col.levels.get(k_ + 1).map(|l| at(&l.h_ft, hi)).filter(|v| !v.is_nan()).unwrap_or(hgt + 1500.0);
        (below, above)
    };

    // oblodzenie: chmury przy −12…0 °C
    for (i, col) in wx.cols.iter().enumerate() {
        let hi = col_h[i];
        for (kk, lv) in col.levels.iter().enumerate() {
            let (cc, t, hg) = (at(&lv.cloud, hi), at(&lv.temp, hi), at(&lv.h_ft, hi));
            if cc.is_nan() || t.is_nan() || hg.is_nan() || cc < 50.0 || t > 0.5 || t < -12.0 {
                continue;
            }
            let (below, above) = bounds(col, kk, hi, hg);
            let cx = x(col.dist);
            c.rect(cx - col_w / 2.0, y(((hg + above) / 2.0) as f64), cx + col_w / 2.0, y(((hg + below) / 2.0) as f64), alpha(ICING, 0x48));
        }
    }

    // chmury: miękkie kłęby
    for (i, col) in wx.cols.iter().enumerate() {
        let hi = col_h[i];
        for (kk, lv) in col.levels.iter().enumerate() {
            let (cc, hg) = (at(&lv.cloud, hi), at(&lv.h_ft, hi));
            if cc.is_nan() || hg.is_nan() || cc < 8.0 || hg < wx.terrain_at(col.dist) {
                continue;
            }
            let (below, above) = bounds(col, kk, hi, hg);
            let r = ((y(below as f64) - y(above as f64)) / 2.6).clamp(6.0 * k, 60.0 * k);
            let (cx, cy) = (x(col.dist), y(hg as f64));
            let a = ((cc / 100.0) * 0.55 * 255.0) as u8;
            let n = ((col_w / (r * 0.7)).ceil() as usize).clamp(1, 12);
            for j in 0..=n {
                let px = cx - col_w / 2.0 + col_w * j as f32 / n as f32;
                let py = cy + r * 0.25 * ((((i * 7 + kk * 3 + j * 5) % 5) as f32) - 2.0) / 2.0;
                let rr = r * (0.85 + ((i + j + kk) % 3) as f32 * 0.12);
                if let Some(p) = circle_path(px, py, rr) {
                    c.fill_radial(&p, px, py, rr, alpha(WHITE, a), alpha(WHITE, 0));
                }
            }
        }
    }

    // opady
    for (i, col) in wx.cols.iter().enumerate() {
        let hi = col_h[i];
        let mm = at(&col.rain, hi);
        if mm.is_nan() || mm < 0.1 {
            continue;
        }
        let ground0 = wx.terrain_at(col.dist);
        let base = col.levels.iter().find(|l| at(&l.cloud, hi) >= 40.0 && at(&l.h_ft, hi) > ground0).map(|l| at(&l.h_ft, hi) as f64).unwrap_or(ground0 as f64 + 3000.0);
        let cx = x(col.dist);
        let lines = ((4.0 + mm * 4.0) as usize).min(16);
        let a = ((0.25 + mm / 4.0).min(0.6) * 255.0) as u8;
        for j in 0..lines {
            let lx = cx - col_w * 0.45 + col_w * 0.9 * j as f32 / lines as f32;
            let dd = (((lx - left) / plot_w) as f64 * wx.total).clamp(0.0, wx.total);
            c.line(lx, y(base), lx - 6.0 * k, y(wx.terrain_at(dd) as f64), alpha(RAIN, a), 1.2 * k);
        }
    }

    // izoterma 0 °C
    let frz: Vec<f32> = wx
        .cols
        .iter()
        .enumerate()
        .filter_map(|(i, col)| {
            let f = at(&col.frz_ft, col_h[i]);
            (!f.is_nan()).then(|| [x(col.dist), y((f as f64).min(max_ft))])
        })
        .flatten()
        .collect();
    if frz.len() >= 4 {
        c.polyline(FREEZING, 2.2 * k, &frz);
        let m = (frz.len() / 4) * 2;
        c.text_f("0°C", frz[m] + 4.0 * k, frz[m + 1] + 9.0 * k, 10.0 * k, FREEZING, Align::Left, Face::CondBold);
    }

    // teren
    let base_y = top + plot_h;
    let mut poly = vec![left, base_y];
    for &(d, e) in &wx.terrain {
        poly.push(x(d));
        poly.push(y(e as f64));
    }
    poly.push(x(wx.total));
    poly.push(base_y);
    if let Some(p) = poly_path(&poly, true) {
        c.fill_path(&p, GROUND);
    }
    let edge: Vec<f32> = wx.terrain.iter().flat_map(|&(d, e)| [x(d), y(e as f64)]).collect();
    c.polyline(GROUND_EDGE, 1.5 * k, &edge);

    // wiatr: prędkość i kreska w stronę znoszenia wzdłuż trasy (w prawo = w plecy)
    let every = ((wx.cols.len() as f32 / (plot_w / (48.0 * k))).ceil() as usize).max(1);
    for (i, col) in wx.cols.iter().enumerate() {
        if i % every != 0 {
            continue;
        }
        let hi = col_h[i];
        for lv in &col.levels {
            let (hg, spd, dir) = (at(&lv.h_ft, hi), at(&lv.wkt, hi), at(&lv.wdir, hi));
            if hg.is_nan() || spd.is_nan() || dir.is_nan() || hg as f64 > max_ft - 500.0 || hg < wx.terrain_at(col.dist) + 300.0 {
                continue;
            }
            let tail = tailwind(dir as f64, spd as f64, wx.course_at(col.dist));
            let (cx, cy) = (x(col.dist), y(hg as f64));
            let sign: f32 = if tail >= 0.0 { 1.0 } else { -1.0 };
            let len = ((tail.abs() as f32) * 0.6).clamp(4.0, 26.0) * k * sign;
            c.line_round(cx - len / 2.0, cy, cx + len / 2.0, cy, alpha(WHITE, 0x8C), 2.0 * k);
            c.text_f(&format!("{:.0}", spd), cx, cy + 9.0 * k, 9.0 * k, alpha(LABEL, 0xC0), Align::Center, Face::Mono);
        }
    }

    // profil lotu
    let line: Vec<f32> = sim.pts.iter().flat_map(|p| [x(p.0), y(p.1)]).collect();
    c.polyline(PROFILE, 3.0 * k, &line);
    let diff = sim.total_min - sim.nowind_min;
    let t1 = format!("{} · {}", fl(sim.cruise), hmin(sim.total_min));
    let t2 = format!("{}{:.0}kt, {}{:.0}m", if sim.avg_tail >= 0.0 { "+" } else { "−" }, sim.avg_tail.abs(), if diff <= 0.0 { "−" } else { "+" }, diff.abs());
    let mx = x((sim.toc + sim.tod) / 2.0);
    let ly = y(sim.cruise) - 26.0 * k;
    let tw = text_width(&t1, 12.0 * k, Face::MonoBold).max(text_width(&t2, 10.0 * k, Face::Mono)) + 10.0 * k;
    let lx = mx.clamp(left + tw / 2.0, w - tw / 2.0);
    c.round_rect(lx - tw / 2.0, ly - 9.0 * k, lx + tw / 2.0, ly + 21.0 * k, 4.0 * k, 0x99102040, 0, 0.0);
    c.text_f(&t1, lx, ly, 12.0 * k, PROFILE, Align::Center, Face::MonoBold);
    c.text_f(&t2, lx, ly + 13.0 * k, 10.0 * k, if sim.avg_tail >= 0.0 { 0xFF7CFC9A } else { 0xFFFFC266 }, Align::Center, Face::Mono);

    // oś czasu u góry
    let ticks = ((plot_w / (120.0 * k)) as usize).clamp(2, 10);
    for i in 0..=ticks {
        let d = wx.total * i as f64 / ticks as f64;
        let m = sim.min_at(d);
        let xx = x(d);
        c.dash_line(xx, top - 4.0 * k, xx, base_y, alpha(WHITE, 0x2E), 1.0 * k, 4.0 * k, 6.0 * k);
        let a = local_hm(depart_ms + (m * 60_000.0) as i64) + " LT";
        let b = format!("{:.0} NM / {}", d, hmin(m));
        let align = if i == 0 { Align::Left } else if i == ticks { Align::Right } else { Align::Center };
        c.text_f(&a, xx, 12.0 * k, 11.0 * k, LABEL, align, Face::Mono);
        c.text_f(&b, xx, 27.0 * k, 9.5 * k, alpha(LABEL, 0xC0), align, Face::Mono);
    }

    // pasek opadów i podpisy punktów trasy
    c.rect(0.0, base_y, w, h, 0xFF0E1A2E);
    c.text_f("mm/h", 6.0 * k, base_y + 10.0 * k, 9.0 * k, alpha(LABEL, 0xC0), Align::Left, Face::Mono);
    for (i, col) in wx.cols.iter().enumerate() {
        let mm = at(&col.rain, col_h[i]);
        if mm.is_nan() || mm < 0.1 {
            continue;
        }
        let cx = x(col.dist);
        let a = ((0.35 + mm / 3.0).min(0.9) * 255.0) as u8;
        c.rect((cx - col_w / 2.0).max(left), base_y + 3.0 * k, (cx + col_w / 2.0).min(w), base_y + 17.0 * k, alpha(0xFF4CAF50, a));
        if col_w > 26.0 * k {
            c.text_f(&format!("{:.1}", mm), cx, base_y + 10.0 * k, 9.0 * k, WHITE, Align::Center, Face::Mono);
        }
    }
    let every = ((labels.len() as f32 * 50.0 * k) / plot_w).ceil().max(1.0) as usize;
    for (i, (d, name)) in labels.iter().enumerate() {
        if i % every != 0 && i != labels.len() - 1 {
            continue;
        }
        let xx = x(*d);
        c.line(xx, base_y + 18.0 * k, xx, base_y + 22.0 * k, alpha(LABEL, 0x80), 1.0 * k);
        let align = if i == 0 { Align::Left } else if i == labels.len() - 1 { Align::Right } else { Align::Center };
        c.text_f(name, xx, base_y + 30.0 * k, 10.0 * k, LABEL, align, Face::Mono);
    }

    // legenda w rogu
    let leg = [(PROFILE, tr("profil lotu")), (FREEZING, "0 °C"), (ICING, tr("oblodzenie")), (RAIN, tr("opady"))];
    let mut lx = left + 8.0 * k;
    let ly = top + 12.0 * k;
    for (col, name) in leg {
        c.circle(lx + 4.0 * k, ly, 4.0 * k, col, 0.0);
        c.text_f(name, lx + 11.0 * k, ly, 10.0 * k, LABEL, Align::Left, Face::Cond);
        lx += 22.0 * k + text_width(name, 10.0 * k, Face::Cond);
    }
}

/// Podsumowanie do paska nad przekrojem.
pub fn summary(sim: &Sim, depart_ms: i64) -> String {
    let diff = sim.total_min - sim.nowind_min;
    trf!(
        "Czas lotu {ete} · przylot {arr} · średni wiatr {wind} kt ({diff} min względem lotu bez wiatru)",
        ete = hmin(sim.total_min),
        arr = local_hm(depart_ms + (sim.total_min * 60_000.0) as i64),
        wind = format!("{}{:.0}", if sim.avg_tail >= 0.0 { "+" } else { "−" }, sim.avg_tail.abs()),
        diff = format!("{}{:.0}", if diff <= 0.0 { "−" } else { "+" }, diff.abs())
    )
}
