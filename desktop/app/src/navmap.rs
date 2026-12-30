//! Karta Mapa: rozbudowana mapa nawigacyjna. Jedna mapa, którą można pochylić (prawy przycisk albo
//! Ctrl + przeciąganie, przycisk „Pochyl”); w ustawieniach pochylanie da się wyłączyć.
//!
//! Zawartość: podkład z kafelków, lotniska, pasy, VOR/NDB z bazy OurAirports (róże VOR z radialami względem
//! deklinacji stacji), róża kursowa na samolocie (kurs, tor, nastawa AP, namiar na punkt), pierścienie
//! odległości, wektor przewidywanego toru (1, 2, 5 min, z bieżącym zakrętem), ślad i trasa z GPS.
//! Narzędzia: radiale od punktu (jak w telefonie: radial i odległość samolotu, wybrany radial IN/OUT
//! z kursem przechwycenia i poprawką na wiatr) oraz pomiar odległości i namiaru.
//! Dodatkowo: Direct To (linia, kurs z poprawką na wiatr, czas, ETA, paliwo, zniżanie), pierścienie zasięgu
//! paliwa i szybowania, przedłużone osie pasów, granica dnia i nocy z czasu symulatora, siatka współrzędnych.
//! Na pochylonej mapie pierścienie i siatka są liczone w terenie, a róże „położone” na mapie.

use std::cell::RefCell;
use std::time::Instant;

use opentakeoff_core::aero::layout::{self, AreaKind, LineKind, SpotKind};
use opentakeoff_core::aero::traffic::{Network, Pilot, Station, Traffic};
use opentakeoff_core::aero::{airports, navaids};
use opentakeoff_core::lang::tr;
use opentakeoff_core::navdata::math::{bearing_deg, distance_nm};
use opentakeoff_core::proto::FlightState;
use opentakeoff_core::trf;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::app::{self, state, ui};
use crate::avionics::gfx::{alpha, Align, Canvas};
use crate::map::{self, Overlay, Point, Style, Track, View};
use crate::settings::*;
use crate::*;

const VATSIM_COLOR: u32 = 0xFF35B8E0;
const IVAO_COLOR: u32 = 0xFFFF9F45;
const ATC_COLOR: u32 = 0xFF3FD08A;

#[derive(Clone, Debug)]
struct RefPt {
    lat: f64,
    lon: f64,
    name: String,
    /// Deklinacja w punkcie (E +): stacji VOR albo z symulatora.
    var: f64,
}

/// Cel Direct To: punkt, nazwa i elewacja (lotnisko).
#[derive(Clone, Debug)]
struct Direct {
    lat: f64,
    lon: f64,
    name: String,
    elev: Option<f64>,
}

struct Nav {
    direct: Option<Direct>,
    view: View,
    tool: i32,
    ref_pt: Option<RefPt>,
    sel_radial: Option<i32>,
    inbound: bool,
    measure: Vec<(f64, f64)>,
    hover: Option<(f64, f64)>,
    pick: Option<Vec<(String, String)>>,
    last: Instant,
    /// Trasa kołowania (albo komunikat, dlaczego nie da się jej wyznaczyć) i wpisany tekst.
    taxi_route: Option<layout::Route>,
    taxi_error: Option<String>,
    taxi_text: String,
    /// Samolot kołuje (na ziemi poniżej 40 kt) – mapa przybliżona do lotniska i obrócona kursem.
    taxi_active: bool,
    /// Przybliżenie sprzed kołowania – wraca po starcie.
    taxi_prev_zoom: Option<f64>,
}

thread_local! {
    static NAV: RefCell<Nav> = RefCell::new(Nav {
        direct: None,
        view: View { zoom: 8.0, ..Default::default() },
        tool: 0,
        ref_pt: None,
        sel_radial: None,
        inbound: true,
        measure: Vec::new(),
        hover: None,
        pick: None,
        last: Instant::now(),
        taxi_route: None,
        taxi_error: None,
        taxi_text: String::new(),
        taxi_active: false,
        taxi_prev_zoom: None,
    });
}

fn ss(s: impl AsRef<str>) -> SharedString {
    SharedString::from(s.as_ref())
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn norm360(a: f64) -> f64 {
    a.rem_euclid(360.0)
}
fn norm180(a: f64) -> f64 {
    let x = norm360(a);
    if x > 180.0 {
        x - 360.0
    } else {
        x
    }
}
fn deg3(a: f64) -> String {
    let v = norm360(a).round() as i32;
    format!("{:03}", if v == 0 { 360 } else { v })
}
fn radial_of(deg: f64) -> i32 {
    let v = norm360(deg).round() as i32;
    if v == 0 {
        360
    } else {
        v
    }
}

/// Punkt odległy o `nm` w kierunku `brg` (°, rzeczywisty) – sfera.
pub fn dest(lat: f64, lon: f64, brg: f64, nm: f64) -> (f64, f64) {
    let d = nm / 3440.065;
    let (la, lo, b) = (lat.to_radians(), lon.to_radians(), brg.to_radians());
    let la2 = (la.sin() * d.cos() + la.cos() * d.sin() * b.cos()).asin();
    let lo2 = lo + (b.sin() * d.sin() * la.cos()).atan2(d.cos() - la.sin() * la2.sin());
    (la2.to_degrees(), ((lo2.to_degrees() + 540.0) % 360.0) - 180.0)
}

fn dms(lat: f64, lon: f64) -> String {
    let f = |v: f64, pos: char, neg: char, w: usize| {
        let a = v.abs();
        let d = a.floor();
        let m = (a - d) * 60.0;
        format!("{}{:0w$}°{:04.1}'", if v >= 0.0 { pos } else { neg }, d as i32, m, w = w)
    };
    format!("{} {}", f(lat, 'N', 'S', 2), f(lon, 'E', 'W', 3))
}

fn from_screen(v: &View, x: f64, y: f64) -> (f64, f64) {
    v.from_screen(x, y)
}

/// Granice widocznego obszaru (lat0, lon0, lat1, lon1) – na pochylonej mapie sięgają daleko w górę ekranu.
fn view_bounds(v: &View) -> (f64, f64, f64, f64) {
    let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in [(0.0, 0.0), (v.w, 0.0), (0.0, v.h), (v.w, v.h)] {
        let (la, lo) = from_screen(v, x, y);
        b = (b.0.min(la), b.1.min(lo), b.2.max(la), b.3.max(lo));
    }
    b
}

/// Przekształcenie, które „kładzie” rysunek wokół punktu na pochylonej albo obróconej mapie (lokalnie
/// wierne przybliżenie perspektywy); None – mapa płaska, północą do góry. `s` – piksele fizyczne na logiczny.
fn ground_tf(v: &View, lat: f64, lon: f64, s: f32) -> Option<tiny_skia::Transform> {
    if !v.projected() {
        return None;
    }
    let (cx, cy) = map::project(v.lat, v.lon, v.zoom);
    let (px, py) = map::project(lat, lon, v.zoom);
    let (fx, fy) = (px - cx, py - cy);
    let p0 = v.flat_to_screen(fx, fy);
    let p1 = v.flat_to_screen(fx + 1.0, fy);
    let p2 = v.flat_to_screen(fx, fy + 1.0);
    let (x, y) = ((p0.0 * s as f64) as f32, (p0.1 * s as f64) as f32);
    let m = tiny_skia::Transform::from_row((p1.0 - p0.0) as f32, (p1.1 - p0.1) as f32, (p2.0 - p0.0) as f32, (p2.1 - p0.1) as f32, 0.0, 0.0);
    Some(m.pre_translate(-x, -y).post_translate(x, y))
}

fn path_of(pts: &[f32], close: bool) -> Option<tiny_skia::Path> {
    let mut pb = tiny_skia::PathBuilder::new();
    for (i, p) in pts.chunks_exact(2).enumerate() {
        if i == 0 {
            pb.move_to(p[0], p[1]);
        } else {
            pb.line_to(p[0], p[1]);
        }
    }
    if close {
        pb.close();
    }
    pb.finish()
}

fn style(dark: bool) -> Style {
    match state().borrow().s.map_style {
        1 => Style::Dark,
        2 => Style::Light,
        3 => Style::Osm,
        4 => Style::Satellite,
        _ => {
            if dark {
                Style::Dark
            } else {
                Style::Light
            }
        }
    }
}

fn layers() -> u32 {
    state().borrow().s.nav_layers
}

fn mag_var(s: Option<&FlightState>) -> f64 {
    s.map(|s| s.avionics.as_ref().map(|a| a.mag_var_deg).unwrap_or(norm180(s.attitude.hdg_true_deg - s.attitude.hdg_mag_deg))).unwrap_or(0.0)
}

/// Pozycja odniesienia: samolot, a bez niego środek mapy.
fn origin(n: &Nav, s: Option<&FlightState>) -> (f64, f64, bool) {
    match s {
        Some(s) => (s.position.lat, s.position.lon, true),
        None => (n.view.lat, n.view.lon, false),
    }
}

// ---------- Słońce i czas ----------

/// Czas symulatora (s od 1970, UTC); bez symulatora – zegar komputera.
fn sim_unix(s: Option<&FlightState>) -> f64 {
    s.and_then(|s| s.sim_time_utc.as_deref())
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp()).or_else(|| chrono::NaiveDateTime::parse_from_str(t.trim_end_matches('Z'), "%Y-%m-%dT%H:%M:%S").ok().map(|n| n.and_utc().timestamp())))
        .unwrap_or_else(|| chrono::Utc::now().timestamp()) as f64
}

/// Punkt podsłoneczny: (deklinacja °, długość geograficzna °) – przybliżenie dokładne do ok. 1°.
fn subsolar(unix: f64) -> (f64, f64) {
    let n = unix / 86_400.0 + 2_440_587.5 - 2_451_545.0;
    let l = (280.460 + 0.985_647_4 * n).rem_euclid(360.0);
    let g = (357.528 + 0.985_600_3 * n).rem_euclid(360.0).to_radians();
    let lam = (l + 1.915 * g.sin() + 0.020 * (2.0 * g).sin()).to_radians();
    let eps = (23.439 - 0.000_000_4 * n).to_radians();
    let dec = (eps.sin() * lam.sin()).asin();
    let ra = (eps.cos() * lam.sin()).atan2(lam.cos()).to_degrees();
    let gmst = (280.460_618_37 + 360.985_647_366_29 * n).rem_euclid(360.0);
    (dec.to_degrees(), norm180(ra - gmst))
}

/// Wysokość Słońca nad horyzontem (°) w punkcie.
fn sun_elev(lat: f64, lon: f64, sub: (f64, f64)) -> f64 {
    let (la, de) = (lat.to_radians(), sub.0.to_radians());
    let h = (lon - sub.1).to_radians();
    (la.sin() * de.sin() + la.cos() * de.cos() * h.cos()).clamp(-1.0, 1.0).asin().to_degrees()
}

fn sun_word(e: f64) -> String {
    if e > 6.0 {
        tr("dzień").to_string()
    } else if e > -0.8 {
        tr("nisko nad horyzontem").to_string()
    } else if e > -6.0 {
        tr("zmierzch cywilny").to_string()
    } else if e > -12.0 {
        tr("zmierzch żeglarski").to_string()
    } else {
        tr("noc").to_string()
    }
}

/// Doskonałość szybowania wg rodzaju napędu (przybliżenie do pierścienia zasięgu).
fn glide_ratio(s: &FlightState) -> f64 {
    match s.aircraft.engine_type.as_str() {
        "jet" => 17.0,
        "turboprop" => 14.0,
        "piston" => 9.0,
        "helicopter" => 4.0,
        _ if s.aircraft.category == "helicopter" => 4.0,
        _ => 35.0,
    }
}

/// Wiersze karty Direct To.
fn direct_rows(s: Option<&FlightState>, d: &Direct) -> Vec<(String, String)> {
    let mut rows = vec![(tr("Cel").to_string(), d.name.clone())];
    let Some(s) = s else {
        rows.push((tr("Uwaga").to_string(), tr("Kurs i czas pojawią się z danymi z symulatora").to_string()));
        return rows;
    };
    let var = mag_var(Some(s));
    let (la, lo) = (s.position.lat, s.position.lon);
    let brg = bearing_deg(la, lo, d.lat, d.lon);
    let dist = distance_nm(la, lo, d.lat, d.lon);
    let tas = s.speed.tas_kt;
    let wfrom = s.environment.wind_dir_deg;
    let wca = if tas > 40.0 { ((s.environment.wind_spd_kt * (wfrom - brg).to_radians().sin()) / tas).clamp(-1.0, 1.0).asin().to_degrees() } else { 0.0 };
    let gs_est = if tas > 40.0 { tas * wca.to_radians().cos() - s.environment.wind_spd_kt * (wfrom - brg).to_radians().cos() } else { s.speed.gs_kt };
    let gs = if s.speed.gs_kt > 40.0 && !s.aircraft.on_ground { gs_est.max(30.0) } else { gs_est.max(s.speed.gs_kt).max(1.0) };
    rows.push((tr("Namiar").to_string(), format!("{}°M · {:.1} NM", deg3(brg - var), dist)));
    if tas > 40.0 {
        rows.push((tr("Kurs z poprawką na wiatr").to_string(), format!("{}°M (WCA {:+.0}°)", deg3(brg - var + wca), wca)));
    }
    if gs > 30.0 {
        let ete = dist / gs * 3600.0;
        rows.push((tr("Czas lotu").to_string(), crate::fmt::ete(ete)));
        let eta = sim_unix(Some(s)) + ete;
        if let Some(t) = chrono::DateTime::from_timestamp(eta as i64, 0) {
            rows.push(("ETA".to_string(), t.format("%H:%MZ").to_string()));
        }
        let ff: f64 = s.engines.iter().map(|e| e.fuel_flow_kg_h).sum();
        if ff > 1.0 {
            let left = s.fuel.total_kg - ff * ete / 3600.0;
            rows.push((tr("Paliwo na miejscu").to_string(), format!("{:.0} kg", left.max(0.0))));
        }
    }
    if let Some(elev) = d.elev {
        let above = s.position.alt_ind_ft - (elev + 1500.0);
        if above > 300.0 && !s.aircraft.on_ground {
            let tod = above / 318.0;
            rows.push((tr("Elewacja celu").to_string(), format!("{elev:.0} ft")));
            if tod >= dist {
                let vs = if gs > 30.0 { above / (dist / gs * 60.0).max(0.1) } else { 0.0 };
                rows.push((tr("Zniżanie").to_string(), format!("{} · {:.0} ft/min", tr("już teraz"), vs)));
            } else {
                rows.push((tr("Początek zniżania (3°)").to_string(), format!("{} {:.0} NM", tr("za"), dist - tod)));
            }
        }
    }
    rows
}

// ---------- zdarzenia ----------

pub fn event(kind: &str, x: f32, y: f32, dx: f32, dy: f32) {
    let mut rerender = true;
    NAV.with(|n| {
        let mut n = n.borrow_mut();
        match kind {
            "size" => {
                if (n.view.w - x as f64).abs() < 0.5 && (n.view.h - y as f64).abs() < 0.5 {
                    rerender = false;
                    return;
                }
                n.view.w = (x as f64).max(16.0);
                n.view.h = (y as f64).max(16.0);
            }
            "pan" => {
                n.view.drag(x as f64, y as f64, dx as f64, dy as f64);
                n.view.follow = false;
                if let Some(u) = ui() {
                    u.global::<App>().set_follow(false);
                }
            }
            "tilt" => rerender = n.view.tilt_by(dy as f64),
            "orbit" => {
                let turned = n.view.rotate_by(dx as f64);
                let tilted = n.view.tilt_by(dy as f64);
                rerender = turned || tilted;
                if turned {
                    crate::app::publish_bearing(4, n.view.bearing);
                }
            }
            "north" => {
                n.view.reset_bearing();
                crate::app::publish_bearing(4, 0.0);
            }
            "tilt-toggle" => n.view.toggle_tilt(),
            "zoom" => n.view.zoom_at(dy as f64, x as f64, y as f64),
            "follow" => {
                n.view.follow = x > 0.5;
                n.view.user_moved = false;
            }
            "fit" => {
                let track = state().borrow().host.live_track();
                if let Some(b) = map::bounds(track.iter().map(|p| (p.lat, p.lon))) {
                    n.view.fit(b);
                    n.view.follow = false;
                }
            }
            "hover" => {
                n.hover = Some(from_screen(&n.view, x as f64, y as f64));
                rerender = n.tool == 2 && n.measure.len() == 1;
                if !rerender {
                    drop(n);
                    side_hover();
                }
            }
            "leave" => {
                n.hover = None;
                rerender = false;
                drop(n);
                side_hover();
            }
            "click" => {
                let (lat, lon) = from_screen(&n.view, x as f64, y as f64);
                let snap = snap(&n.view, x as f64, y as f64);
                match n.tool {
                    1 => {
                        if n.ref_pt.is_none() {
                            let snap_var = snap.as_ref().and_then(|s| s.3);
                            let var = snap_var.unwrap_or_else(|| mag_var(state().borrow().host.snapshot().as_ref()));
                            let (la, lo, name) = snap.map(|s| (s.0, s.1, Some(s.2))).unwrap_or((lat, lon, None));
                            n.ref_pt = Some(RefPt { lat: la, lon: lo, name: name.unwrap_or_else(|| dms(la, lo)), var });
                            n.sel_radial = None;
                        } else if let Some(r) = n.ref_pt.clone() {
                            n.sel_radial = Some(radial_of(bearing_deg(r.lat, r.lon, lat, lon) - r.var));
                        }
                    }
                    3 => {
                        let (la, lo, name) = snap.map(|s| (s.0, s.1, s.2)).unwrap_or((lat, lon, dms(lat, lon)));
                        let ident = name.split_whitespace().next().unwrap_or("").to_string();
                        let elev = airports::db().and_then(|db| db.get(&ident).and_then(|a| a.elev_ft)).map(|e| e as f64);
                        n.direct = Some(Direct { lat: la, lon: lo, name, elev });
                        n.tool = 0;
                    }
                    2 => {
                        let p = snap.map(|s| (s.0, s.1)).unwrap_or((lat, lon));
                        if n.measure.len() >= 2 {
                            n.measure.clear();
                        }
                        n.measure.push(p);
                    }
                    _ => {
                        n.pick = snap_info(&n.view, x as f64, y as f64);
                    }
                }
            }
            _ => rerender = false,
        }
    });
    if rerender {
        render(true);
    }
}

/// Najbliższy obiekt pod kursorem: (lat, lon, nazwa, deklinacja stacji).
fn snap(v: &View, x: f64, y: f64) -> Option<(f64, f64, String, Option<f64>)> {
    let (lat, lon) = from_screen(v, x, y);
    let px_nm = 156_543.03 * lat.to_radians().cos() / 2f64.powf(v.zoom) / 1852.0;
    let radius = 16.0 * px_nm;
    let mut best: Option<(f64, (f64, f64, String, Option<f64>))> = None;
    let lay = layers();
    if lay & (NAV_VOR | NAV_NDB) != 0 {
        if let Some(db) = navaids::db() {
            for (d, a) in db.within(lat, lon, radius) {
                let on = if a.kind.is_ndb() { lay & NAV_NDB != 0 } else { lay & NAV_VOR != 0 };
                if on && best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, (a.lat, a.lon, format!("{} {}", a.ident, a.kind.label()), Some(a.mag_var))));
                }
            }
        }
    }
    if let Some(db) = airports::db() {
        for (d, a) in db.within(lat, lon, radius, false) {
            if best.as_ref().is_none_or(|b| d < b.0 * 0.8) {
                best = Some((d, (a.lat, a.lon, a.ident.clone(), None)));
            }
        }
    }
    best.map(|b| b.1)
}

/// Opis obiektu wskazanego kliknięciem (bez narzędzia).
fn snap_info(v: &View, x: f64, y: f64) -> Option<Vec<(String, String)>> {
    let (lat, lon) = from_screen(v, x, y);
    let px_nm = 156_543.03 * lat.to_radians().cos() / 2f64.powf(v.zoom) / 1852.0;
    let radius = 16.0 * px_nm;
    let snapshot = state().borrow().host.snapshot();
    let rel = |la: f64, lo: f64| -> Option<(String, String)> {
        snapshot.as_ref().map(|s| {
            let var = mag_var(Some(s));
            (tr("Od samolotu").to_string(), format!("{}° · {:.1} NM", deg3(bearing_deg(s.position.lat, s.position.lon, la, lo) - var), distance_nm(s.position.lat, s.position.lon, la, lo)))
        })
    };
    if let Some(t) = crate::wxmap::traffic().filter(|_| layers() & NAV_TRAFFIC != 0) {
        let near = t.pilots.iter().map(|p| (distance_nm(lat, lon, p.lat, p.lon), p)).filter(|(d, _)| *d < radius).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, p)) = near {
            return Some(pilot_rows(p, rel(p.lat, p.lon)));
        }
        // Lotnisko z kontrolerem: częstotliwości i ATIS zamiast samej depeszy
        if let Some((_, a)) = airports::db().as_ref().and_then(|db| {
            db.within(lat, lon, radius, false).into_iter().map(|(d, a)| (d, a.clone())).find(|(_, a)| !stations_at(&t, &a.ident).is_empty())
        }) {
            let mut v = vec![(tr("Lotnisko").to_string(), format!("{} · {}", a.ident, a.name))];
            v.extend(rel(a.lat, a.lon));
            for st in stations_at(&t, &a.ident) {
                v.push((format!("{} · {}", st.position, st.network.name()), format!("{:.3} · {}", st.freq_mhz, st.callsign)));
                if !st.atis.is_empty() {
                    v.push((format!("ATIS {}", st.atis_code).trim().to_string(), st.atis.clone()));
                }
            }
            return Some(v);
        }
    }
    if layers() & NAV_METAR != 0 {
        let list = crate::wxmap::metars();
        let near = list.iter().filter_map(|m| Some((distance_nm(lat, lon, m.lat?, m.lon?), m))).filter(|(d, _)| *d < radius).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, m)) = near {
            return Some(metar_rows(m, rel(m.lat.unwrap_or(lat), m.lon.unwrap_or(lon))));
        }
    }
    if let Some(db) = navaids::db() {
        if let Some((_, a)) = db.within(lat, lon, radius).into_iter().next() {
            let mut v = vec![
                (tr("Pomoc nawigacyjna").to_string(), format!("{} · {}", a.ident, a.kind.label())),
                (tr("Nazwa").to_string(), a.name.clone()),
                (tr("Częstotliwość").to_string(), a.freq_text()),
                (tr("Deklinacja").to_string(), format!("{:+.1}°", a.mag_var)),
                (tr("Pozycja").to_string(), dms(a.lat, a.lon)),
            ];
            if let Some(e) = a.elev_ft {
                v.push((tr("Wysokość").to_string(), format!("{e} ft")));
            }
            if let Some(s) = snapshot.as_ref() {
                let r = bearing_deg(a.lat, a.lon, s.position.lat, s.position.lon) - a.mag_var;
                v.push((tr("Samolot na radialu").to_string(), format!("R-{} · {:.1} NM", deg3(r), distance_nm(a.lat, a.lon, s.position.lat, s.position.lon))));
            }
            if !a.airport.is_empty() {
                v.push((tr("Lotnisko").to_string(), a.airport.clone()));
            }
            return Some(v);
        }
    }
    if let Some(db) = airports::db() {
        if let Some((_, a)) = db.within(lat, lon, radius, false).into_iter().next() {
            let mut v = vec![(tr("Lotnisko").to_string(), format!("{} · {}", a.ident, a.name)), (tr("Rodzaj").to_string(), a.kind_name().to_string()), (tr("Pozycja").to_string(), dms(a.lat, a.lon))];
            if let Some(e) = a.elev_ft {
                v.push((tr("Wysokość").to_string(), format!("{e} ft")));
            }
            let rw: Vec<String> = a.runways.iter().filter(|r| !r.closed).take(4).map(|r| format!("{}/{} {} ft", r.le, r.he, r.length_ft)).collect();
            if !rw.is_empty() {
                v.push((tr("Pasy").to_string(), rw.join(", ")));
            }
            for f in a.freqs.iter().take(4) {
                v.push((f.kind.clone(), format!("{:.3}", f.mhz)));
            }
            if let Some(r) = rel(a.lat, a.lon) {
                v.push(r);
            }
            return Some(v);
        }
    }
    let mut v = vec![(tr("Punkt").to_string(), dms(lat, lon))];
    if let Some(r) = rel(lat, lon) {
        v.push(r);
    }
    Some(v)
}

/// Stanowiska kontroli obsadzone teraz na lotnisku, od ATIS do zbliżania.
fn stations_at<'a>(t: &'a Traffic, ident: &str) -> Vec<&'a Station> {
    let mut v: Vec<&Station> = t.stations.iter().filter(|s| s.at_airport() && s.airport_idents().iter().any(|i| i == ident)).collect();
    v.sort_by_key(|s| s.order());
    v
}

fn flight_level(alt_ft: i32) -> String {
    if alt_ft >= 10_000 {
        format!("FL{:03}", (alt_ft + 50) / 100)
    } else {
        format!("{} ft", (alt_ft + 50).div_euclid(100) * 100)
    }
}

/// Samolot z sieci VATSIM albo IVAO w panelu bocznym.
fn pilot_rows(p: &Pilot, rel: Option<(String, String)>) -> Vec<(String, String)> {
    let mut v = vec![(tr("Samolot").to_string(), format!("{} · {}", p.callsign, p.network.name()))];
    if !p.aircraft.is_empty() {
        v.push((tr("Typ").to_string(), p.aircraft.clone()));
    }
    if !p.dep.is_empty() || !p.arr.is_empty() {
        let or = |s: &str| if s.is_empty() { "—".to_string() } else { s.to_string() };
        v.push((tr("Trasa").to_string(), format!("{} → {}", or(&p.dep), or(&p.arr))));
    }
    v.push((tr("Wysokość").to_string(), flight_level(p.alt_ft)));
    v.push((tr("Prędkość").to_string(), format!("{} kt GS", p.gs_kt)));
    v.push((tr("Kurs").to_string(), format!("{}° T", deg3(p.hdg))));
    v.extend(rel);
    v
}

/// Depesza stacji w panelu bocznym: kategoria, wiatr, widzialność, chmury, temperatura, QNH i pełny tekst.
fn metar_rows(m: &opentakeoff_core::aero::weather::Metar, rel: Option<(String, String)>) -> Vec<(String, String)> {
    let cat = opentakeoff_core::aero::weather::flight_category(m);
    let title = match &m.name {
        Some(n) => format!("{} · {}", m.station, n),
        None => m.station.clone(),
    };
    let mut v = vec![(tr("Stacja").to_string(), title), (tr("Kategoria lotu").to_string(), cat)];
    if m.obs_time > 0 {
        let age = ((opentakeoff_core::source::unix_ms() / 1000 - m.obs_time) / 60).max(0);
        v.push((tr("Obserwacja").to_string(), trf!("{t} UTC · {n} min temu", t = chrono_hm(m.obs_time), n = age)));
    }
    let wind = match (m.wind_dir, m.wind_kt, m.gust_kt) {
        (_, Some(0), _) => tr("cisza").to_string(),
        (Some(d), Some(w), g) => format!("{d:03}° / {w} kt{}", g.map(|g| format!(", {} {g} kt", tr("porywy"))).unwrap_or_default()),
        (None, Some(w), _) if m.wind_variable => format!("VRB / {w} kt"),
        _ => "–".into(),
    };
    v.push((tr("Wiatr").to_string(), wind));
    if let Some(vis) = &m.visibility {
        v.push((tr("Widzialność").to_string(), format!("{vis} SM")));
    }
    if !m.clouds.is_empty() {
        v.push((tr("Chmury").to_string(), m.clouds.iter().map(|c| match c.base_ft { Some(b) => format!("{} {b} ft", c.cover), None => c.cover.clone() }).collect::<Vec<_>>().join(", ")));
    }
    if let Some(wx) = &m.wx {
        v.push((tr("Zjawiska").to_string(), wx.clone()));
    }
    if let (Some(t), Some(d)) = (m.temp_c, m.dewpoint_c) {
        v.push((tr("Temperatura / punkt rosy").to_string(), format!("{t:.0} / {d:.0} °C")));
    }
    if let Some(q) = m.altim_hpa {
        v.push(("QNH".to_string(), format!("{q:.0} hPa")));
    }
    if let Some(r) = rel {
        v.push(r);
    }
    v.push(("METAR".to_string(), m.raw.clone()));
    v
}

fn chrono_hm(unix: i64) -> String {
    let s = unix.rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}

/// Podpis warstw pogody pod mapą (czas radaru, liczba stacji METAR, stan pobierania).
fn wx_status(lay: u32) -> String {
    let mut parts = Vec::new();
    if lay & NAV_RADAR != 0 {
        parts.push(match crate::wxmap::radar_time() {
            Some(t) => trf!("Radar {t} UTC", t = chrono_hm(t)),
            None if crate::wxmap::radar_error() => tr("Radar niedostępny").to_string(),
            None => tr("Radar: pobieranie…").to_string(),
        });
    }
    if lay & NAV_METAR != 0 {
        let (n, busy, err, wide) = crate::wxmap::metar_status();
        parts.push(if wide {
            tr("METAR: przybliż mapę").to_string()
        } else if busy {
            tr("METAR: pobieranie…").to_string()
        } else if err && n == 0 {
            tr("METAR niedostępny").to_string()
        } else {
            trf!("METAR: {n} stacji", n = n)
        });
    }
    if lay & NAV_TRAFFIC != 0 {
        parts.push(match crate::wxmap::traffic() {
            Some(t) => trf!("VATSIM/IVAO: {n} samolotów", n = t.pilots.len()),
            None if crate::wxmap::traffic_busy() => tr("VATSIM/IVAO: pobieranie…").to_string(),
            None => tr("VATSIM/IVAO niedostępne").to_string(),
        });
    }
    parts.join(" · ")
}

// ---------- polecenia ze wstążki ----------

pub fn cmd(id: &str, arg: &str) -> bool {
    let bit = |name: &str| match name {
        "apt" => NAV_APT,
        "vor" => NAV_VOR,
        "ndb" => NAV_NDB,
        "vor-rose" => NAV_VOR_ROSE,
        "rose" => NAV_ROSE,
        "rings" => NAV_RINGS,
        "vector" => NAV_VECTOR,
        "track" => NAV_TRACK,
        "route" => NAV_ROUTE,
        "curtain" => NAV_CURTAIN,
        "rwy" => NAV_RWY,
        "radar" => NAV_RADAR,
        "metar" => NAV_METAR,
        "traffic" => NAV_TRAFFIC,
        "range" => NAV_RANGE,
        "appr" => NAV_APPR,
        "night" => NAV_NIGHT,
        "grid" => NAV_GRID,
        "layout" => NAV_LAYOUT_OFF,
        "taxi" => NAV_TAXI_OFF,
        _ => 0,
    };
    match id {
        "nav-layer" => {
            let st = state();
            let mut s = st.borrow_mut();
            match arg {
                "plan" => s.s.nav_plan = !s.s.nav_plan,
                "shots" => s.s.nav_shots = !s.s.nav_shots,
                _ => s.s.nav_layers ^= bit(arg),
            }
            s.s.save();
        }
        "nav-tool" => {
            let t: i32 = arg.parse().unwrap_or(0);
            NAV.with(|n| {
                let mut n = n.borrow_mut();
                n.tool = if n.tool == t { 0 } else { t };
                n.measure.clear();
                if n.tool != 1 {
                    n.ref_pt = None;
                    n.sel_radial = None;
                }
            });
        }
        "nav-style" => {
            let st = state();
            let mut s = st.borrow_mut();
            s.s.map_style = arg.parse().unwrap_or(0);
            s.s.save();
        }
        // Direct To: kod lotniska / pomocy nawigacyjnej albo pusty – koniec
        "nav-direct" => {
            let q = arg.trim().to_uppercase();
            if q.is_empty() {
                NAV.with(|n| n.borrow_mut().direct = None);
            } else {
                let found = airports::db()
                    .and_then(|db| db.get(&q).map(|a| Direct { lat: a.lat, lon: a.lon, name: format!("{} {}", a.ident, a.name), elev: a.elev_ft.map(|e| e as f64) }))
                    .or_else(|| {
                        navaids::db().and_then(|db| {
                            let snapshot = state().borrow().host.snapshot();
                            let (la, lo) = snapshot.map(|s| (s.position.lat, s.position.lon)).unwrap_or_else(|| NAV.with(|n| (n.borrow().view.lat, n.borrow().view.lon)));
                            let mut v = db.find(&q);
                            v.sort_by(|a, b| distance_nm(la, lo, a.lat, a.lon).total_cmp(&distance_nm(la, lo, b.lat, b.lon)));
                            v.first().map(|a| Direct { lat: a.lat, lon: a.lon, name: format!("{} {}", a.ident, a.kind.label()), elev: None })
                        })
                    });
                match found {
                    Some(d) => NAV.with(|n| n.borrow_mut().direct = Some(d)),
                    None => app::toast(format!("{}: {q}", tr("Nie znaleziono"))),
                }
            }
        }
        "nav-clear" => NAV.with(|n| {
            let mut n = n.borrow_mut();
            n.ref_pt = None;
            n.sel_radial = None;
            n.measure.clear();
            n.pick = None;
        }),
        "nav-inbound" => NAV.with(|n| {
            let mut n = n.borrow_mut();
            n.inbound = arg == "1";
        }),
        "nav-radial-step" => NAV.with(|n| {
            let mut n = n.borrow_mut();
            let d: i32 = arg.parse().unwrap_or(0);
            let base = n.sel_radial.unwrap_or(360);
            n.sel_radial = Some(radial_of((base + d) as f64));
        }),
        // Trasa kołowania: drogi i cel („A B2 H 27”, „27”, stanowisko); pusty tekst – bez trasy
        "taxi-route" => plan_taxi(arg),
        // Pas jako cel: zastępuje (albo dopisuje) ostatnie słowo trasy
        "taxi-runway" => {
            let cur = ui().map(|u| u.global::<App>().get_taxi_query().to_string()).unwrap_or_default();
            let mut words: Vec<String> = cur.split_whitespace().map(|w| w.to_string()).collect();
            if words.last().is_some_and(|w| layout::runway_key(w).is_some()) {
                words.pop();
            }
            words.push(arg.to_string());
            plan_taxi(&words.join(" "));
        }
        "nav-find" => {
            let q = arg.trim().to_uppercase();
            if q.is_empty() {
                return true;
            }
            let found: Option<(f64, f64, String, Option<f64>)> = navaids::db()
                .and_then(|db| {
                    let snapshot = state().borrow().host.snapshot();
                    let (la, lo) = snapshot.map(|s| (s.position.lat, s.position.lon)).unwrap_or_else(|| NAV.with(|n| (n.borrow().view.lat, n.borrow().view.lon)));
                    let mut v = db.find(&q);
                    v.sort_by(|a, b| distance_nm(la, lo, a.lat, a.lon).total_cmp(&distance_nm(la, lo, b.lat, b.lon)));
                    v.first().map(|a| (a.lat, a.lon, format!("{} {}", a.ident, a.kind.label()), Some(a.mag_var)))
                })
                .or_else(|| airports::db().and_then(|db| db.get(&q).map(|a| (a.lat, a.lon, a.ident.clone(), None))))
                .or_else(|| airports::db().and_then(|db| db.search(&q, 1).first().map(|a| (a.lat, a.lon, a.ident.clone(), None))))
                .or_else(|| navaids::db().and_then(|db| db.search(&q, 1).first().map(|a| (a.lat, a.lon, format!("{} {}", a.ident, a.kind.label()), Some(a.mag_var)))));
            match found {
                Some((lat, lon, name, var)) => {
                    let sim_var = mag_var(state().borrow().host.snapshot().as_ref());
                    NAV.with(|n| {
                        let mut n = n.borrow_mut();
                        n.view.lat = lat;
                        n.view.lon = lon;
                        n.view.zoom = n.view.zoom.max(9.0);
                        n.view.follow = false;
                        n.view.user_moved = true;
                        n.tool = 1;
                        n.ref_pt = Some(RefPt { lat, lon, name, var: var.unwrap_or(sim_var) });
                        n.sel_radial = None;
                    });
                    if let Some(u) = ui() {
                        u.global::<App>().set_follow(false);
                    }
                }
                None => app::toast(format!("{}: {q}", tr("Nie znaleziono"))),
            }
        }
        _ => return false,
    }
    render(true);
    true
}

// ---------- rysowanie ----------

pub fn render(force: bool) {
    let Some(u) = ui() else { return };
    let app = u.global::<App>();
    if app.get_tab() != 9 {
        return;
    }
    let due = NAV.with(|n| n.borrow().last.elapsed().as_millis() > 180);
    if !force && !due {
        return;
    }
    NAV.with(|n| n.borrow_mut().last = Instant::now());
    let dark = u.global::<Theme>().get_dark();
    let (host, scale, set) = {
        let st = state();
        let s = st.borrow();
        (s.host.clone(), s.scale, s.s.clone())
    };
    let snap = host.snapshot();
    let lay = set.nav_layers;
    NAV.with(|n| {
        let mut n = n.borrow_mut();
        if let Some(s) = &snap {
            let taxi = lay & NAV_TAXI_OFF == 0 && s.aircraft.on_ground && s.speed.gs_kt < 40.0;
            if n.view.follow {
                n.view.lat = s.position.lat;
                n.view.lon = s.position.lon;
                if !n.view.user_moved && n.view.zoom < 7.0 {
                    n.view.zoom = 9.0;
                }
                if taxi {
                    // Kołowanie: przybliżenie do lotniska i mapa obrócona kursem samolotu
                    if !n.taxi_active {
                        n.taxi_prev_zoom = Some(n.view.zoom);
                        n.view.zoom = n.view.zoom.max(16.0);
                    }
                    n.view.bearing = s.attitude.hdg_true_deg.rem_euclid(360.0);
                    crate::app::publish_bearing(4, n.view.bearing);
                } else if n.taxi_active {
                    // Po starcie: znów północą do góry i z dawnym przybliżeniem
                    n.view.reset_bearing();
                    crate::app::publish_bearing(4, 0.0);
                    if let Some(z) = n.taxi_prev_zoom.take() {
                        n.view.zoom = z.min(n.view.zoom);
                    }
                }
            }
            n.taxi_active = taxi;
        } else {
            n.taxi_active = false;
        }
    });
    let track = if lay & NAV_TRACK != 0 { host.live_track() } else { Vec::new() };
    let st_style = style(dark);
    let image = render_map(&snap, &track, st_style, dark, scale, lay);
    app.set_map_nav(image.0);
    app.set_map_nav_labels(model(image.1.into_iter().map(|(x, y, t, k)| LabelV { x, y, text: ss(t), kind: k }).collect()));
    // podziałka ma sens tylko na płaskiej mapie (na pochylonej skala zmienia się w głąb)
    let (tilted, scale_txt) = NAV.with(|n| {
        let n = n.borrow();
        (n.view.tilted(), if n.view.tilted() { String::new() } else { n.view.scale_text() })
    });
    app.set_map_nav_scale(ss(scale_txt));
    let mut attribution = if lay & NAV_RADAR != 0 { format!("{} · RainViewer", st_style.attribution()) } else { st_style.attribution().to_string() };
    if lay & NAV_TRAFFIC != 0 {
        attribution.push_str(" · VATSIM · IVAO");
    }
    // Mapy lotnisk pochodzą z OpenStreetMap (licencja ODbL wymaga podpisu)
    if lay & NAV_LAYOUT_OFF == 0 && NAV.with(|n| n.borrow().view.zoom >= 12.0) && !layout::all().is_empty() && !attribution.contains("OpenStreetMap") {
        attribution.push_str(" · © OpenStreetMap");
    }
    app.set_map_attribution(ss(attribution));
    side_panel(&snap, tilted);
}

fn render_map(snap: &Option<FlightState>, track: &[crate::host::LivePoint], style: Style, dark: bool, scale: f32, lay: u32) -> (slint::Image, Vec<(f32, f32, String, i32)>) {
    let v = NAV.with(|n| n.borrow().view.clone());
    let s = scale;
    let var = mag_var(snap.as_ref());
    let mut ov = Overlay::default();
    if track.len() > 1 {
        ov.tracks.push(Track { pts: track.iter().map(|p| (p.lat, p.lon, p.alt)).collect(), color: None, width: 3.0, wall: false });
    }
    if let Some(st) = snap {
        ov.aircraft = Some((st.position.lat, st.position.lon, st.attitude.hdg_true_deg));
        if lay & NAV_ROUTE != 0 {
            if let Some(av) = &st.avionics {
                if av.gps.next_lat != 0.0 && av.gps.prev_lat != 0.0 {
                    ov.route = vec![(av.gps.prev_lat, av.gps.prev_lon), (av.gps.next_lat, av.gps.next_lon)];
                }
            }
        }
    }
    // promień zapytań: do najdalszego rogu ekranu (na pochylonej mapie górne rogi są daleko)
    let view_radius = [(0.0, 0.0), (v.w, 0.0), (0.0, v.h), (v.w, v.h)]
        .iter()
        .map(|&(x, y)| {
            let (la, lo) = from_screen(&v, x, y);
            distance_nm(v.lat, v.lon, la, lo)
        })
        .fold(0.0, f64::max)
        .min(400.0);
    if let Some(db) = airports::db() {
        if lay & NAV_APT != 0 && v.zoom > 6.0 {
            for (_, a) in db.within(v.lat, v.lon, view_radius, false).into_iter().filter(|(_, a)| a.kind == 0 || (a.kind == 1 && v.zoom > 7.0) || v.zoom > 9.5).take(150) {
                ov.points.push(Point { lat: a.lat, lon: a.lon, label: if v.zoom > 7.5 || a.kind == 0 { a.ident.clone() } else { String::new() }, kind: if a.kind <= 1 { 0 } else { 3 }, alt: None });
                if lay & NAV_RWY != 0 && v.zoom > 10.5 {
                    for r in a.runways.iter().filter(|r| r.has_coords() && !r.closed) {
                        ov.runways.push((r.le_lat, r.le_lon, r.he_lat, r.he_lon));
                    }
                }
            }
        }
    }
    // Plan lotu z SimBrief i miejsca zrzutów ekranu
    let (nav_plan, nav_shots) = {
        let st = state();
        let b = st.borrow();
        (b.s.nav_plan, b.s.nav_shots)
    };
    if nav_plan {
        let pts = crate::flightplan::active_route();
        if pts.len() > 1 {
            ov.tracks.push(Track { pts: pts.iter().map(|p| (p.0, p.1, p.2)).collect(), color: Some([79, 216, 235, 230]), width: 2.5, wall: true });
            if v.zoom > 5.0 {
                for p in &pts {
                    ov.points.push(Point { lat: p.0, lon: p.1, label: p.3.clone(), kind: 1, alt: Some(p.2) });
                }
            }
        }
    }
    if nav_shots {
        for (lat, lon, label) in crate::shots::points() {
            ov.points.push(Point { lat, lon, label, kind: 2, alt: None });
        }
    }
    if lay & NAV_RADAR != 0 {
        crate::wxmap::ensure_radar();
        if crate::wxmap::radar_time().is_some() {
            ov.radar = 0.72;
        }
    }
    let (pm, mut labels) = map::render_pm(&v, style, &ov, scale, dark);
    let mut c = Canvas::from_pixmap(pm);
    let to = |lat: f64, lon: f64| -> (f32, f32) {
        let (x, y) = v.to_screen(lat, lon);
        ((x * s as f64) as f32, (y * s as f64) as f32)
    };
    let px_per_nm = (1852.0 / (156_543.03 * v.lat.to_radians().cos() / 2f64.powf(v.zoom))) as f32 * s;
    let (wpx, hpx) = (c.width(), c.height());
    let ink = if dark { 0xFFE8EEF6 } else { 0xFF1A2230 };
    let halo = if dark { 0xC0000000 } else { 0xD0FFFFFF };

    // ---------- mapa lotniska i trasa kołowania ----------
    if lay & NAV_LAYOUT_OFF == 0 {
        layout::request_near(v.lat, v.lon, v.zoom);
        if let Some(st) = snap.as_ref().filter(|st| st.aircraft.on_ground && st.speed.gs_kt < 40.0) {
            layout::request_near(st.position.lat, st.position.lon, 16.0);
        }
        draw_layouts(&mut c, &v, s, dark);
    }
    if let Some(r) = NAV.with(|n| n.borrow().taxi_route.clone()) {
        draw_taxi_route(&mut c, &v, s, dark, &r);
    }

    // ---------- granica dnia i nocy ----------
    if lay & NAV_NIGHT != 0 {
        let sub = subsolar(sim_unix(snap.as_ref()));
        let cell = 6.0f64;
        let (gw, gh) = (((v.w / cell).ceil() as u32 + 1).max(2), ((v.h / cell).ceil() as u32 + 1).max(2));
        if let Some(mut small) = tiny_skia::Pixmap::new(gw, gh) {
            let px = small.pixels_mut();
            for j in 0..gh {
                for i in 0..gw {
                    let (la, lo) = from_screen(&v, i as f64 * cell, j as f64 * cell);
                    let e = sun_elev(la, lo, sub);
                    // 0 w dzień, do 0,55 w pełnej nocy (−12°), płynnie przez zmierzch
                    let k = ((0.5 - e) / 12.5).clamp(0.0, 1.0) * 0.55;
                    let a = (k * 255.0) as u8;
                    // granatowy, z przemnożoną przezroczystością
                    let c0 = |ch: u8| ((ch as u16 * a as u16) / 255) as u8;
                    px[(j * gw + i) as usize] = tiny_skia::PremultipliedColorU8::from_rgba(c0(6), c0(12), c0(32), a).unwrap_or(tiny_skia::PremultipliedColorU8::TRANSPARENT);
                }
            }
            let paint = tiny_skia::PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
            let k = (cell * s as f64) as f32;
            c.pm.draw_pixmap(0, 0, small.as_ref(), &paint, tiny_skia::Transform::from_scale(k, k), None);
        }
        // punkt podsłoneczny
        let (sx, sy) = to(sub.0, sub.1);
        if sx > 0.0 && sy > 0.0 && sx < wpx && sy < hpx {
            c.circle(sx, sy, 9.0 * s, 0xFFFFD646, 0.0);
            c.circle(sx, sy, 13.0 * s, 0x80FFD646, 1.5 * s);
        }
    }

    // ---------- siatka współrzędnych ----------
    if lay & NAV_GRID != 0 {
        let (la0, lo0, la1, lo1) = view_bounds(&v);
        // dolna krawędź ekranu (podpisy południków)
        let la_near = from_screen(&v, v.w / 2.0, v.h).0;
        let span = (lo1 - lo0).abs().max((la1 - la0).abs());
        let step = [30.0, 15.0, 10.0, 5.0, 2.0, 1.0, 0.5, 0.25, 1.0 / 6.0, 1.0 / 12.0].into_iter().find(|st| span / st >= 3.0).unwrap_or(1.0 / 12.0);
        let gcol = if dark { 0x40FFFFFF } else { 0x50202836 };
        let fmt_deg = |d: f64, pos: char, neg: char| {
            let a = d.abs();
            let (deg, min) = (a.trunc(), ((a.fract() * 60.0).round()));
            if min == 0.0 {
                format!("{deg:.0}°{}", if d >= 0.0 { pos } else { neg })
            } else {
                format!("{deg:.0}°{min:02.0}'{}", if d >= 0.0 { pos } else { neg })
            }
        };
        let mut lo = (lo0 / step).floor() * step;
        while lo <= lo1 {
            // południk to prosta także w perspektywie: od najdalszego do najbliższego punktu
            let (xf, yf) = to(la1, lo);
            let (xn, yn) = to(la_near.min(la0), lo);
            c.line(xf, yf, xn, yn, gcol, 1.0);
            if v.rotated() {
                // na obróconej mapie południk nie jest pionowy – podpis przy środku ekranu
                let (xl, yl) = to(v.lat, lo);
                c.text_halo(&fmt_deg(lo, 'E', 'W'), xl + 3.0 * s, yl + 12.0 * s, 10.0 * s, ink, halo, Align::Left, false);
            } else {
                let (xl, _) = to(la_near, lo);
                c.text_halo(&fmt_deg(lo, 'E', 'W'), xl + 3.0 * s, hpx - 30.0 * s, 10.0 * s, ink, halo, Align::Left, false);
            }
            lo += step;
        }
        let mut la = (la0 / step).floor() * step;
        while la <= la1 {
            if v.rotated() {
                // równoleżnik to prosta także na obróconej mapie: od zachodniego do wschodniego skraju widoku
                let pad = (lo1 - lo0).abs() * 0.5;
                let (xa, ya) = to(la, lo0 - pad);
                let (xb, yb) = to(la, lo1 + pad);
                c.line(xa, ya, xb, yb, gcol, 1.0);
                let (xl, yl) = to(la, v.lon);
                c.text_halo(&fmt_deg(la, 'N', 'S'), xl + 3.0 * s, yl - 6.0 * s, 10.0 * s, ink, halo, Align::Left, false);
            } else {
                let (_, y) = to(la, v.lon);
                c.line(0.0, y, wpx, y, gcol, 1.0);
                c.text_halo(&fmt_deg(la, 'N', 'S'), 70.0 * s, y - 6.0 * s, 10.0 * s, ink, halo, Align::Left, false);
            }
            la += step;
        }
    }

    // ---------- przedłużone osie pasów (10 NM, kreska co milę) ----------
    if lay & NAV_APPR != 0 && v.zoom > 8.0 {
        if let Some(db) = airports::db() {
            let col = if dark { 0xD0FF33E6 } else { 0xE0B0129E };
            for (_, a) in db.within(v.lat, v.lon, view_radius.min(120.0), false).into_iter().filter(|(_, a)| a.kind <= 1 || v.zoom > 9.5).take(40) {
                for r in a.runways.iter().filter(|r| r.has_coords() && !r.closed && r.length_ft >= 2500) {
                    for (id, th_la, th_lo, out) in [(&r.le, r.le_lat, r.le_lon, bearing_deg(r.he_lat, r.he_lon, r.le_lat, r.le_lon)), (&r.he, r.he_lat, r.he_lon, bearing_deg(r.le_lat, r.le_lon, r.he_lat, r.he_lon))] {
                        let (tx, ty) = to(th_la, th_lo);
                        let (e_la, e_lo) = dest(th_la, th_lo, out, 10.0);
                        let (ex, ey) = to(e_la, e_lo);
                        if (tx < 0.0 && ex < 0.0) || (ty < 0.0 && ey < 0.0) || (tx > wpx && ex > wpx) || (ty > hpx && ey > hpx) {
                            continue;
                        }
                        c.dash_line(tx, ty, ex, ey, col, 1.4 * s, 7.0 * s, 5.0 * s);
                        // kreski poprzeczne prostopadle do osi na ekranie (także na pochylonej mapie)
                        let l = ((ex - tx).powi(2) + (ey - ty).powi(2)).sqrt().max(1.0);
                        let (nx, ny) = (-(ey - ty) / l, (ex - tx) / l);
                        for k in 1..=10 {
                            let f = k as f32 / 10.0;
                            let (mx, my) = (tx + (ex - tx) * f, ty + (ey - ty) * f);
                            let len = if k % 5 == 0 { 7.0 } else { 3.5 } * s;
                            c.line(mx - nx * len, my - ny * len, mx + nx * len, my + ny * len, col, 1.4 * s);
                        }
                        if px_per_nm * 10.0 > 60.0 * s {
                            c.text_halo(&format!("{} {}", a.ident, id), ex, ey, 10.0 * s, col, halo, Align::Center, true);
                        }
                    }
                }
            }
        }
    }

    // ---------- VOR / NDB ----------
    if lay & (NAV_VOR | NAV_NDB) != 0 && v.zoom > 5.5 {
        if let Some(db) = navaids::db() {
            let mut roses: Vec<(f32, f32, f32)> = Vec::new();
            for (_, a) in db.within(v.lat, v.lon, view_radius).into_iter().take(250) {
                let is_ndb = a.kind.is_ndb();
                if (is_ndb && lay & NAV_NDB == 0) || (!is_ndb && lay & NAV_VOR == 0) || (is_ndb && v.zoom < 7.5) {
                    continue;
                }
                let (x, y) = to(a.lat, a.lon);
                if x < -80.0 * s || y < -80.0 * s || x > wpx + 80.0 * s || y > hpx + 80.0 * s {
                    continue;
                }
                let col = if is_ndb { 0xFF9ACD32 } else if dark { 0xFF2EC4D6 } else { 0xFF0B7A8C };
                if is_ndb {
                    for k in 0..12 {
                        let a2 = (k as f32 * 30.0).to_radians();
                        c.circle(x + a2.cos() * 7.0 * s, y + a2.sin() * 7.0 * s, 1.1 * s, col, 0.0);
                    }
                    c.circle(x, y, 2.6 * s, col, 0.0);
                } else {
                    // róża VOR z radialami względem deklinacji stacji
                    let r = (52.0 * s).max((10.0 * px_per_nm).min(140.0 * s));
                    // róże nie nachodzą na siebie (pierwszeństwo bliższych środka mapy)
                    let free = roses.iter().all(|(rx, ry, rr)| ((rx - x).powi(2) + (ry - y).powi(2)).sqrt() > (rr + r) * 0.92);
                    if lay & NAV_VOR_ROSE != 0 && v.zoom > 7.0 && roses.len() < 14 && a.kind.is_vor() && free {
                        roses.push((x, y, r));
                        c.save();
                        if let Some(t) = ground_tf(&v, a.lat, a.lon, s) {
                            c.concat(t);
                        }
                        c.circle(x, y, r, alpha(col, 0x90), 1.2 * s);
                        for d in (0..360).step_by(10) {
                            let ang = (d as f64 + a.mag_var) as f32;
                            let len = if d % 30 == 0 { 0.16 } else { 0.07 };
                            c.radial(x, y, ang, r * (1.0 - len), r, alpha(col, 0xC0), if d % 30 == 0 { 1.6 } else { 1.0 } * s);
                            if d % 30 == 0 && r > 45.0 * s {
                                let t = ang.to_radians();
                                let lr = r * 0.74;
                                c.text_halo(&(d / 10).to_string(), x + t.sin() * lr, y - t.cos() * lr, 9.5 * s, col, halo, Align::Center, false);
                            }
                        }
                        // strzałka północy magnetycznej
                        let t = (a.mag_var as f32).to_radians();
                        let (tx, ty) = (x + t.sin() * r, y - t.cos() * r);
                        c.poly(col, 0, 0.0, &[tx + t.sin() * 9.0 * s, ty - t.cos() * 9.0 * s, tx + t.cos() * 4.0 * s, ty + t.sin() * 4.0 * s, tx - t.cos() * 4.0 * s, ty - t.sin() * 4.0 * s]);
                        c.restore();
                    }
                    let hex: Vec<f32> = (0..6).flat_map(|k| {
                        let a2 = (60.0 * k as f32).to_radians();
                        [x + 7.0 * s * a2.cos(), y + 7.0 * s * a2.sin()]
                    }).collect();
                    c.poly(alpha(if dark { 0xFF0E1116 } else { 0xFFFFFFFF }, 0xC0), col, 1.8 * s, &hex);
                    c.circle(x, y, 1.8 * s, col, 0.0);
                    if matches!(a.kind, navaids::Kind::VorDme | navaids::Kind::Vortac) {
                        c.frame(x - 9.5 * s, y - 8.0 * s, x + 9.5 * s, y + 8.0 * s, col, 1.2 * s);
                    }
                }
                if v.zoom > 7.0 {
                    labels.push((x / s + 6.0, y / s + 12.0, format!("{} {}", a.ident, a.freq_text().replace(" MHz", "").replace(" kHz", "")), 1));
                }
            }
        }
    }

    // ---------- METAR: kategoria lotu i wiatr przy stacjach ----------
    if lay & NAV_METAR != 0 {
        let (la0, lo0, la1, lo1) = view_bounds(&v);
        crate::wxmap::ensure_metars(la0, lo0, la1, lo1);
        let list = crate::wxmap::metars();
        let mut placed: Vec<(f32, f32)> = Vec::new();
        let min_gap = if v.zoom > 8.5 { 18.0 } else { 26.0 } * s;
        for m in list.iter() {
            let (Some(la), Some(lo)) = (m.lat, m.lon) else { continue };
            let (x, y) = to(la, lo);
            if x < -30.0 * s || y < -30.0 * s || x > wpx + 30.0 * s || y > hpx + 30.0 * s {
                continue;
            }
            // przy małym zoomie nie wszystkie stacje – bez nakładania się kółek
            if placed.iter().any(|(px, py)| (px - x).abs() < min_gap && (py - y).abs() < min_gap) {
                continue;
            }
            placed.push((x, y));
            let col = crate::wxmap::category_color(&opentakeoff_core::aero::weather::flight_category(m));
            if let (Some(dir), Some(spd)) = (m.wind_dir, m.wind_kt) {
                if spd >= 3 && !m.wind_variable {
                    wind_barb(&mut c, x, y, v.screen_deg(dir as f64) as f32, spd, s, ink, halo);
                }
            }
            c.circle(x, y, 7.0 * s, halo, 0.0);
            c.circle(x, y, 5.5 * s, col, 0.0);
            if v.zoom > 7.5 {
                let wind = match (m.wind_dir, m.wind_kt, m.gust_kt) {
                    (_, Some(0), _) => "CALM".to_string(),
                    (Some(d), Some(w), g) => format!("{:03}/{w}{}", d, g.map(|g| format!("G{g}")).unwrap_or_default()),
                    (None, Some(w), _) if m.wind_variable => format!("VRB/{w}"),
                    _ => String::new(),
                };
                labels.push((x / s + 9.0, y / s - 8.0, format!("{} {}", m.station, wind).trim().to_string(), 1));
            }
        }
    }

    // ---------- VATSIM/IVAO: kontrolerzy przy lotniskach i samoloty ----------
    if lay & NAV_TRAFFIC != 0 {
        crate::wxmap::ensure_traffic();
        if let Some(t) = crate::wxmap::traffic() {
            let on_screen = |x: f32, y: f32| x > -20.0 * s && y > -20.0 * s && x < wpx + 20.0 * s && y < hpx + 20.0 * s;
            if v.zoom > 5.0 {
                if let Some(db) = airports::db() {
                    let mut by_apt: std::collections::BTreeMap<String, (f64, f64, Vec<&Station>)> = Default::default();
                    for st in t.stations.iter().filter(|st| st.at_airport()) {
                        if let Some(a) = st.airport_idents().iter().find_map(|i| db.get(i)) {
                            by_apt.entry(a.ident.clone()).or_insert_with(|| (a.lat, a.lon, Vec::new())).2.push(st);
                        }
                    }
                    for (la, lo, mut list) in by_apt.into_values() {
                        let (x, y) = to(la, lo);
                        if !on_screen(x, y) {
                            continue;
                        }
                        c.circle(x, y, 10.0 * s, halo, 4.0 * s);
                        c.circle(x, y, 10.0 * s, ATC_COLOR, 2.0 * s);
                        if v.zoom > 6.5 {
                            list.sort_by_key(|st| st.order());
                            let mut names: Vec<&str> = list.iter().map(|st| st.position.as_str()).collect();
                            names.dedup();
                            c.text_halo(&names.join(" "), x, y + 22.0 * s, 10.0 * s, ATC_COLOR, halo, Align::Center, true);
                        }
                    }
                }
            }
            for p in t.pilots.iter() {
                let (x, y) = to(p.lat, p.lon);
                if !on_screen(x, y) {
                    continue;
                }
                let r = if v.zoom > 6.5 { 8.0 } else { 5.0 } * s;
                let dir = (v.screen_deg(p.hdg) as f32).to_radians();
                let at = |a: f32, k: f32| (x + (dir + a).sin() * r * k, y - (dir + a).cos() * r * k);
                let ((nx, ny), (rx, ry), (tx, ty), (lx, ly)) = (at(0.0, 1.0), at(2.5, 1.0), at(std::f32::consts::PI, 0.45), at(-2.5, 1.0));
                c.poly(if p.network == Network::Vatsim { VATSIM_COLOR } else { IVAO_COLOR }, halo, 1.2 * s, &[nx, ny, rx, ry, tx, ty, lx, ly]);
                if v.zoom > 7.5 {
                    labels.push((x / s + 9.0, y / s + 4.0, format!("{} {}", p.callsign, flight_level(p.alt_ft)), 1));
                }
            }
        }
    }

    let (nav_tool, ref_pt, sel_radial, inbound, measure, hover) = NAV.with(|n| {
        let n = n.borrow();
        (n.tool, n.ref_pt.clone(), n.sel_radial, n.inbound, n.measure.clone(), n.hover)
    });

    // ---------- samolot: pierścienie, róża, wektor ----------
    if let Some(st) = snap {
        let (ax, ay) = to(st.position.lat, st.position.lon);
        let hdg_t = st.attitude.hdg_true_deg;
        let trk_t = st.attitude.track_true_deg;
        let gs = st.speed.gs_kt;
        // okrąg w terenie (na pochylonej mapie wychodzi spłaszczony i mniejszy w głębi)
        let (alat, alon) = (st.position.lat, st.position.lon);
        let ring = |nm: f64| -> Vec<f32> {
            (0..72)
                .flat_map(|k| {
                    let (la, lo) = dest(alat, alon, k as f64 * 5.0, nm);
                    let p = to(la, lo);
                    [p.0, p.1]
                })
                .collect()
        };
        if lay & NAV_RINGS != 0 {
            let target = wpx.min(hpx) / 8.0;
            let steps = [0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0];
            let step = steps.iter().copied().find(|st| st * px_per_nm >= target).unwrap_or(200.0);
            for k in 1..=4 {
                let nm = (step * k as f32) as f64;
                if let Some(p) = path_of(&ring(nm), true) {
                    c.stroke_path_dash(&p, alpha(ink, 0x70), 1.2 * s, 6.0 * s, 5.0 * s);
                }
                let lbl = if step < 1.0 { format!("{:.2} NM", step * k as f32) } else { format!("{} NM", step * k as f32) };
                let (lx, ly) = { let (la, lo) = dest(alat, alon, 135.0, nm); to(la, lo) };
                c.text_halo(&lbl, lx + 3.0 * s, ly, 10.0 * s, ink, halo, Align::Left, false);
            }
        }
        if lay & NAV_VECTOR != 0 && gs > 20.0 {
            // przewidywany tor: bieżąca prędkość nad ziemią i prędkość zakrętu
            let turn = st.avionics.as_ref().map(|a| a.turn_rate_dps).unwrap_or(0.0);
            let turn = if turn.abs() < 0.15 { 0.0 } else { turn };
            let (mut la, mut lo, mut t) = (st.position.lat, st.position.lon, trk_t);
            let mut pts = vec![(ax, ay)];
            let mut marks = Vec::new();
            for i in 1..=60 {
                t += turn * 5.0;
                let (a2, b2) = dest(la, lo, t, gs * 5.0 / 3600.0);
                la = a2;
                lo = b2;
                let p = to(la, lo);
                pts.push(p);
                if i == 12 || i == 24 || i == 60 {
                    marks.push((p, i / 12));
                }
            }
            let flat: Vec<f32> = pts.iter().flat_map(|(x, y)| [*x, *y]).collect();
            c.polyline(alpha(0xFF000000, 0x80), 4.0 * s, &flat);
            c.polyline(0xFF3CCF7A, 2.2 * s, &flat);
            for ((x, y), m) in marks {
                c.circle(x, y, 3.5 * s, 0xFF3CCF7A, 0.0);
                c.text_halo(&format!("{m}'"), x + 6.0 * s, y - 6.0 * s, 10.5 * s, 0xFF3CCF7A, halo, Align::Left, true);
            }
        }
        if lay & NAV_RANGE != 0 {
            // zasięg paliwa (GS × czas lotu na paliwie, także z rezerwą 45 min) i szybowania z wysokości AGL
            let ff: f64 = st.engines.iter().map(|e| e.fuel_flow_kg_h).sum();
            if ff > 1.0 && gs > 30.0 {
                let hours = st.fuel.total_kg / ff;
                for (h, lbl, col) in [(hours, tr("paliwo"), 0xD0FFB547u32), ((hours - 0.75).max(0.0), tr("z rezerwą 45 min"), 0xD03CCF7A)] {
                    let r = (gs * h) as f32 * px_per_nm;
                    if r > 8.0 * s && r < 40.0 * (wpx + hpx) {
                        if let Some(p) = path_of(&ring(gs * h), true) {
                            c.fill_path(&p, alpha(col, 0x18));
                            c.stroke_path_dash(&p, col, 2.0 * s, 10.0 * s, 6.0 * s);
                        }
                        let (lx, ly) = { let (la, lo) = dest(alat, alon, 0.0, gs * h); to(la, lo) };
                        c.text_halo(&format!("{} {:.0} NM", lbl, gs * h), lx, ly - 8.0 * s, 11.0 * s, col, halo, Align::Center, true);
                    }
                }
            }
            if !st.aircraft.on_ground && st.position.alt_agl_ft > 100.0 {
                let nm = st.position.alt_agl_ft * glide_ratio(st) / 6076.12;
                let r = nm as f32 * px_per_nm;
                if r > 6.0 * s {
                    if let Some(p) = path_of(&ring(nm), true) {
                        c.fill_path(&p, 0x184FD8EB);
                        c.stroke_path(&p, 0xE04FD8EB, 1.8 * s);
                    }
                    let (lx, ly) = { let (la, lo) = dest(alat, alon, 180.0, nm); to(la, lo) };
                    c.text_halo(&format!("{} {:.1} NM", tr("szybowanie"), nm), lx, ly + 12.0 * s, 11.0 * s, 0xFF4FD8EB, halo, Align::Center, true);
                }
            }
        }
        if lay & NAV_ROSE != 0 {
            let r = wpx.min(hpx) * 0.28;
            // na pochylonej mapie róża leży na ziemi wokół samolotu
            c.save();
            if let Some(t) = ground_tf(&v, alat, alon, s) {
                c.concat(t);
            }
            let rose_ink = if dark { 0xE6E8EEF6 } else { 0xE6202836 };
            c.circle(ax, ay, r, alpha(rose_ink, 0x60), 1.4 * s);
            for d in (0..360).step_by(5) {
                let ang = (d as f64 + var) as f32;
                let len = if d % 30 == 0 { 0.1 } else if d % 10 == 0 { 0.06 } else { 0.03 };
                c.radial(ax, ay, ang, r * (1.0 - len), r, rose_ink, if d % 10 == 0 { 1.6 } else { 1.0 } * s);
                if d % 30 == 0 {
                    let t = ang.to_radians();
                    let lr = r * 0.84;
                    let lbl = match d {
                        0 => "N".to_string(),
                        90 => "E".to_string(),
                        180 => "S".to_string(),
                        270 => "W".to_string(),
                        _ => (d / 10).to_string(),
                    };
                    c.text_halo(&lbl, ax + t.sin() * lr, ay - t.cos() * lr, 12.0 * s, if d == 0 { 0xFFFF5A5F } else { rose_ink }, halo, Align::Center, true);
                }
            }
            // kurs (żółta linia z okienkiem)
            c.radial(ax, ay, hdg_t as f32, 14.0 * s, r * 1.08, 0xFFFFD646, 2.2 * s);
            let t = (hdg_t as f32).to_radians();
            let (bx, by) = (ax + t.sin() * r * 1.17, ay - t.cos() * r * 1.17);
            let hdg_txt = format!("HDG {}", deg3(st.attitude.hdg_mag_deg));
            let bw = crate::avionics::gfx::text_width(&hdg_txt, 12.0 * s, crate::avionics::gfx::Face::CondBold) + 12.0 * s;
            c.round_rect(bx - bw / 2.0, by - 10.0 * s, bx + bw / 2.0, by + 10.0 * s, 4.0 * s, 0xE0101418, 0xFFFFD646, 1.2 * s);
            c.text_f(&hdg_txt, bx, by, 12.0 * s, 0xFFFFD646, Align::Center, crate::avionics::gfx::Face::CondBold);
            // tor (magentowy romb na obwodzie)
            if gs > 30.0 {
                c.save();
                c.rotate(trk_t as f32, ax, ay);
                c.poly(0xFFFF33E6, 0xFF000000, 1.0, &[ax, ay - r - 2.0 * s, ax + 5.0 * s, ay - r + 6.0 * s, ax, ay - r + 14.0 * s, ax - 5.0 * s, ay - r + 6.0 * s]);
                c.restore();
            }
            // nastawa kursu autopilota (cyjanowy bug)
            let bug = st.autopilot.hdg_deg;
            c.save();
            c.rotate((bug + var) as f32, ax, ay);
            c.poly(0xFF1FE6FF, 0xFF000000, 1.0, &[ax - 8.0 * s, ay - r - 6.0 * s, ax + 8.0 * s, ay - r - 6.0 * s, ax + 8.0 * s, ay - r + 2.0 * s, ax + 3.0 * s, ay - r + 2.0 * s, ax, ay - r + 6.0 * s, ax - 3.0 * s, ay - r + 2.0 * s, ax - 8.0 * s, ay - r + 2.0 * s]);
            c.restore();
            // namiar na następny punkt GPS
            if let Some(av) = &st.avionics {
                if av.gps.active_flight_plan && (av.gps.next_lat != 0.0 || av.gps.next_lon != 0.0) {
                    let b = bearing_deg(st.position.lat, st.position.lon, av.gps.next_lat, av.gps.next_lon) as f32;
                    c.save();
                    c.rotate(b, ax, ay);
                    c.poly(0, 0xFFFF33E6, 2.0 * s, &[ax, ay - r * 0.92, ax - 6.0 * s, ay - r * 0.78, ax + 6.0 * s, ay - r * 0.78]);
                    c.restore();
                }
            }
            c.restore();
        }
    }

    // ---------- Direct To ----------
    if let Some(d) = NAV.with(|n| n.borrow().direct.clone()) {
        let (dx, dy) = to(d.lat, d.lon);
        let col = 0xFFFF33E6;
        if let Some(st) = snap {
            let (ax, ay) = to(st.position.lat, st.position.lon);
            c.line(ax, ay, dx, dy, 0xA0000000, 5.0 * s);
            c.line(ax, ay, dx, dy, col, 2.6 * s);
            let brg = bearing_deg(st.position.lat, st.position.lon, d.lat, d.lon);
            let dist = distance_nm(st.position.lat, st.position.lon, d.lat, d.lon);
            let (mx, my) = ((ax + dx) / 2.0, (ay + dy) / 2.0);
            let ete = if st.speed.gs_kt > 30.0 { format!(" · {}", crate::fmt::ete(dist / st.speed.gs_kt * 3600.0)) } else { String::new() };
            c.text_halo(&format!("DCT {}°M · {:.1} NM{}", deg3(brg - var), dist, ete), mx + 8.0 * s, my, 13.0 * s, col, halo, Align::Left, true);
        }
        c.circle(dx, dy, 9.0 * s, alpha(col, 0x40), 0.0);
        c.circle(dx, dy, 9.0 * s, col, 2.2 * s);
        c.circle(dx, dy, 2.5 * s, col, 0.0);
        c.text_halo(&d.name, dx, dy + 20.0 * s, 12.0 * s, col, halo, Align::Center, true);
    }

    // ---------- narzędzie: radiale ----------
    if nav_tool == 1 {
        if let Some(r) = &ref_pt {
            let (rx, ry) = to(r.lat, r.lon);
            let col = 0xFF2EC4D6;
            let rr = (wpx.min(hpx) * 0.22).max(90.0 * s);
            c.save();
            if let Some(t) = ground_tf(&v, r.lat, r.lon, s) {
                c.concat(t);
            }
            c.circle(rx, ry, rr, alpha(col, 0xA0), 1.4 * s);
            for d in (0..360).step_by(5) {
                let ang = (d as f64 + r.var) as f32;
                let len = if d % 30 == 0 { 0.12 } else if d % 10 == 0 { 0.07 } else { 0.035 };
                c.radial(rx, ry, ang, rr * (1.0 - len), rr, col, if d % 10 == 0 { 1.5 } else { 0.9 } * s);
                if d % 30 == 0 {
                    let t = ang.to_radians();
                    c.text_halo(&format!("{:03}", if d == 0 { 360 } else { d }), rx + t.sin() * rr * 0.82, ry - t.cos() * rr * 0.82, 10.5 * s, col, halo, Align::Center, true);
                }
            }
            c.restore();
            c.circle(rx, ry, 5.0 * s, col, 0.0);
            c.text_halo(&r.name, rx, ry + rr * 0.25, 12.0 * s, col, halo, Align::Center, true);
            let o = snap.as_ref().map(|s| (s.position.lat, s.position.lon)).or(hover);
            if let Some((la, lo)) = o {
                let (px, py) = to(la, lo);
                let rad = bearing_deg(r.lat, r.lon, la, lo) - r.var;
                let dist = distance_nm(r.lat, r.lon, la, lo);
                c.dash_line(rx, ry, px, py, ink, 1.6 * s, 7.0 * s, 5.0 * s);
                let (mx, my) = ((rx + px) / 2.0, (ry + py) / 2.0);
                c.text_halo(&format!("R-{} · {:.1} NM", deg3(rad), dist), mx, my - 10.0 * s, 12.0 * s, ink, halo, Align::Center, true);
            }
            if let Some(sel) = sel_radial {
                let brg = sel as f64 + r.var;
                let len_nm = o.map(|(la, lo)| distance_nm(r.lat, r.lon, la, lo) * 1.6).unwrap_or(30.0).max(15.0) as f64;
                let (ela, elo) = dest(r.lat, r.lon, brg, len_nm);
                let (ex, ey) = to(ela, elo);
                c.line(rx, ry, ex, ey, 0xFFFF33E6, 2.6 * s);
                // grotki kierunku lotu po radialu
                for k in 1..=4 {
                    let f = k as f32 / 5.0;
                    let (gx, gy) = (rx + (ex - rx) * f, ry + (ey - ry) * f);
                    let ang = v.screen_deg(if inbound { brg + 180.0 } else { brg }) as f32;
                    c.save();
                    c.rotate(ang, gx, gy);
                    c.poly(0xFFFF33E6, 0, 0.0, &[gx, gy - 7.0 * s, gx - 5.0 * s, gy + 4.0 * s, gx + 5.0 * s, gy + 4.0 * s]);
                    c.restore();
                }
                let course = if inbound { norm360(sel as f64 + 180.0) } else { sel as f64 };
                let (lx, ly) = (rx + (ex - rx) * 0.55, ry + (ey - ry) * 0.55);
                c.text_halo(&format!("R-{} {} · {}°", deg3(sel as f64), if inbound { "IN" } else { "OUT" }, deg3(course)), lx + 8.0 * s, ly, 13.0 * s, 0xFFFF33E6, halo, Align::Left, true);
            }
        }
    }

    // ---------- narzędzie: pomiar ----------
    if nav_tool == 2 && !measure.is_empty() {
        let a = measure[0];
        let b = if measure.len() > 1 { Some(measure[1]) } else { hover };
        let (ax, ay) = to(a.0, a.1);
        c.circle(ax, ay, 4.0 * s, 0xFFFFB547, 0.0);
        if let Some(b) = b {
            let (bx, by) = to(b.0, b.1);
            c.line(ax, ay, bx, by, 0xFF000000, 4.0 * s);
            c.line(ax, ay, bx, by, 0xFFFFB547, 2.2 * s);
            c.circle(bx, by, 4.0 * s, 0xFFFFB547, 0.0);
            let d = distance_nm(a.0, a.1, b.0, b.1);
            let brg = bearing_deg(a.0, a.1, b.0, b.1);
            c.text_halo(&format!("{:.1} NM · {}°M", d, deg3(brg - var)), (ax + bx) / 2.0 + 8.0 * s, (ay + by) / 2.0, 13.0 * s, 0xFFFFB547, halo, Align::Left, true);
        }
    }

    // ---------- kołowanie: pasek u góry mapy ----------
    if let Some(st) = snap {
        let active = NAV.with(|n| n.borrow().taxi_active);
        if active && lay & NAV_LAYOUT_OFF == 0 {
            if let Some((lines, warn)) = taxi_lines(st) {
                let face = crate::avionics::gfx::Face::CondBold;
                let w = lines.iter().map(|l| crate::avionics::gfx::text_width(l, 13.0 * s, face)).fold(0.0f32, f32::max) + 24.0 * s;
                let h = (16.0 + 18.0 * lines.len() as f32) * s;
                let (l, t) = ((wpx - w) / 2.0, 10.0 * s);
                let edge = if warn { HOLD_RED } else if dark { 0x60FFFFFF } else { 0x50202836 };
                c.round_rect(l, t, l + w, t + h, 10.0 * s, if dark { 0xE6101418 } else { 0xF0FFFFFF }, edge, if warn { 2.0 } else { 1.0 } * s);
                for (i, line) in lines.iter().enumerate() {
                    let (size, col) = if i == 0 { (14.0, if warn { HOLD_RED } else { ink }) } else { (12.5, ink) };
                    c.text_f(line, wpx / 2.0, t + (17.0 + 18.0 * i as f32) * s, size * s, col, Align::Center, face);
                }
            }
        }
    }

    // ---------- wiatr i północ ----------
    if let Some(st) = snap {
        let (wx, wy) = (36.0 * s, 36.0 * s);
        c.circle(wx, wy, 26.0 * s, 0xC0101418, 0.0);
        c.circle(wx, wy, 26.0 * s, 0x50FFFFFF, 1.0);
        if st.environment.wind_spd_kt >= 1.0 {
            c.save();
            c.rotate(v.screen_deg(st.environment.wind_dir_deg + 180.0) as f32, wx, wy);
            c.line(wx, wy + 16.0 * s, wx, wy - 12.0 * s, 0xFFFFFFFF, 2.5 * s);
            c.poly(0xFFFFFFFF, 0, 0.0, &[wx, wy - 18.0 * s, wx - 6.0 * s, wy - 8.0 * s, wx + 6.0 * s, wy - 8.0 * s]);
            c.restore();
        }
        c.text_halo(&format!("{}°/{:.0} kt", deg3(st.environment.wind_dir_deg - var), st.environment.wind_spd_kt), wx, wy + 38.0 * s, 11.0 * s, ink, halo, Align::Center, true);
    }
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(c.pm.data(), c.pm.width(), c.pm.height());
    (slint::Image::from_rgba8_premultiplied(buf), labels)
}

/// Chorągiewka wiatru: drzewce w stronę, z której wieje, pełna kreska 10 kt, połówka 5 kt, trójkąt 50 kt.
#[allow(clippy::too_many_arguments)]
fn wind_barb(c: &mut Canvas, x: f32, y: f32, dir: f32, kt: i32, s: f32, ink: u32, halo: u32) {
    let len = 24.0 * s;
    let t = dir.to_radians();
    let (ux, uy) = (t.sin(), -t.cos());
    // prostopadle (po prawej stronie drzewca, jak na mapach półkuli północnej)
    let (px, py) = (-uy, ux);
    let (ex, ey) = (x + ux * len, y + uy * len);
    let mut lines: Vec<[f32; 4]> = vec![[x + ux * 6.0 * s, y + uy * 6.0 * s, ex, ey]];
    let mut tris: Vec<[f32; 6]> = Vec::new();
    let mut left = ((kt + 2) / 5) * 5;
    let mut pos = 0.0f32;
    let step = 4.0 * s;
    let feather = 10.0 * s;
    while left >= 50 {
        let (ax, ay) = (ex - ux * pos, ey - uy * pos);
        let (bx, by) = (ex - ux * (pos + step * 1.5), ey - uy * (pos + step * 1.5));
        tris.push([ax, ay, bx, by, ax + px * feather - ux * step * 0.2, ay + py * feather - uy * step * 0.2]);
        pos += step * 2.0;
        left -= 50;
    }
    while left >= 10 {
        let (ax, ay) = (ex - ux * pos, ey - uy * pos);
        lines.push([ax, ay, ax + px * feather + ux * 3.0 * s, ay + py * feather + uy * 3.0 * s]);
        pos += step;
        left -= 10;
    }
    if left >= 5 {
        if pos == 0.0 {
            pos = step;
        }
        let (ax, ay) = (ex - ux * pos, ey - uy * pos);
        lines.push([ax, ay, ax + px * feather * 0.5 + ux * 1.5 * s, ay + py * feather * 0.5 + uy * 1.5 * s]);
    }
    for l in &lines {
        c.line(l[0], l[1], l[2], l[3], halo, 3.6 * s);
    }
    for l in &lines {
        c.line(l[0], l[1], l[2], l[3], ink, 1.5 * s);
    }
    for t in &tris {
        c.poly(ink, halo, 1.0 * s, t);
    }
}

// ---------- mapa lotniska ----------

fn fmt_m(m: f64) -> String {
    if m >= 1000.0 {
        format!("{:.1} km", m / 1000.0)
    } else {
        format!("{} m", ((m / 10.0).round() * 10.0) as i64)
    }
}

/// Barwy mapy lotniska – takie same jak w telefonie.
struct AptInk {
    apron: u32,
    terminal: u32,
    hangar: u32,
    taxiway: u32,
    runway: u32,
    label: u32,
    label_halo: u32,
    name: u32,
    name_halo: u32,
}

fn apt_ink(dark: bool) -> AptInk {
    if dark {
        AptInk { apron: 0xFF262C34, terminal: 0xFF3A4352, hangar: 0xFF333A44, taxiway: 0xFF4A525E, runway: 0xFF6B7480, label: 0xFFFFD23F, label_halo: 0xFF000000, name: 0xFFC9D1DC, name_halo: 0xFF0E1216 }
    } else {
        AptInk { apron: 0xFFDCDFE4, terminal: 0xFFBFC6D1, hangar: 0xFFC9CED6, taxiway: 0xFFA9AFB8, runway: 0xFF7A818B, label: 0xFF1A1A1A, label_halo: 0xFFFFD23F, name: 0xFF3A4250, name_halo: 0xFFFFFFFF }
    }
}

const HOLD_RED: u32 = 0xFFE5484D;
const STAND_CYAN: u32 = 0xFF4FD1E8;
const GATE_AMBER: u32 = 0xFFFFB020;
const TAXI_MAGENTA: u32 = 0xFFFF33E6;

/// Punkt mapy na obrazie (piksele fizyczne).
fn screen_px(v: &View, s: f32, p: layout::LL) -> (f32, f32) {
    let (x, y) = v.to_screen(p.0, p.1);
    ((x * s as f64) as f32, (y * s as f64) as f32)
}

/// Mapa lotniska z OpenStreetMap (od przybliżenia 12): płyty, budynki, pasy, drogi kołowania z oznaczeniami,
/// miejsca oczekiwania, stanowiska i bramki.
fn draw_layouts(c: &mut Canvas, v: &View, s: f32, dark: bool) {
    if v.zoom < 12.0 {
        return;
    }
    let lays = layout::all();
    if lays.is_empty() {
        return;
    }
    let k = apt_ink(dark);
    let (wpx, hpx) = (c.width(), c.height());
    let to = |p: layout::LL| screen_px(v, s, p);
    let m_per_px = 156_543.03 * v.lat.to_radians().cos() / 2f64.powf(v.zoom);
    let px_m = s / m_per_px as f32;
    // Punkty na obrazie albo None, gdy całość jest poza widokiem
    let flat = |pts: &[layout::LL]| -> Option<Vec<f32>> {
        let f: Vec<f32> = pts
            .iter()
            .flat_map(|&p| {
                let (x, y) = to(p);
                [x, y]
            })
            .collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for q in f.chunks_exact(2) {
            x0 = x0.min(q[0]);
            x1 = x1.max(q[0]);
            y0 = y0.min(q[1]);
            y1 = y1.max(q[1]);
        }
        let m = 60.0 * s;
        (f.len() >= 4 && x1 >= -m && y1 >= -m && x0 <= wpx + m && y0 <= hpx + m).then_some(f)
    };
    for l in &lays {
        // płyty pod budynkami
        for kind in [AreaKind::Apron, AreaKind::Runway, AreaKind::Hangar, AreaKind::Terminal] {
            let col = match kind {
                AreaKind::Apron => k.apron,
                AreaKind::Runway => k.runway,
                AreaKind::Hangar => k.hangar,
                AreaKind::Terminal => k.terminal,
            };
            for a in l.areas.iter().filter(|a| a.kind == kind) {
                if let Some(f) = flat(&a.ring) {
                    c.poly(col, 0, 0.0, &f);
                }
            }
        }
        // nawierzchnie dróg i pasów w skali mapy
        for kind in [LineKind::Taxilane, LineKind::Taxiway, LineKind::Runway] {
            for ln in l.lines.iter().filter(|x| x.kind == kind) {
                let Some(f) = flat(&ln.pts) else { continue };
                let Some(p) = path_of(&f, false) else { continue };
                let wm = ln.width_m.unwrap_or(match kind {
                    LineKind::Runway => 45.0,
                    LineKind::Taxiway => 23.0,
                    _ => 15.0,
                });
                if kind == LineKind::Runway {
                    c.stroke_path(&p, k.runway, (wm as f32 * px_m).max(2.5 * s));
                } else {
                    c.stroke_path_round(&p, k.taxiway, (wm as f32 * px_m).max(1.5 * s));
                }
            }
        }
        // osie dróg (żółte), pasów (biała przerywana) i linie oczekiwania (czerwone)
        for ln in &l.lines {
            let draw = match ln.kind {
                LineKind::Taxiway | LineKind::Taxilane | LineKind::Hold => v.zoom >= 15.0,
                LineKind::Runway => v.zoom >= 14.0,
            };
            if !draw {
                continue;
            }
            let Some(f) = flat(&ln.pts) else { continue };
            let Some(p) = path_of(&f, false) else { continue };
            match ln.kind {
                LineKind::Taxiway | LineKind::Taxilane => c.stroke_path(&p, alpha(0xFFF2C230, 0xE0), 1.2 * s),
                LineKind::Runway => c.stroke_path_dash(&p, 0xD8FFFFFF, 1.4 * s, 6.0 * s, 5.0 * s),
                LineKind::Hold => c.stroke_path(&p, HOLD_RED, 2.6 * s),
            }
        }
        // stanowiska, bramki i miejsca oczekiwania
        if v.zoom >= 15.0 {
            let r = if v.zoom >= 17.0 { 4.5 } else { 2.6 } * s;
            for sp in &l.spots {
                let (x, y) = to((sp.lat, sp.lon));
                if x < -20.0 || y < -20.0 || x > wpx + 20.0 || y > hpx + 20.0 {
                    continue;
                }
                let col = match sp.kind {
                    SpotKind::Hold => HOLD_RED,
                    SpotKind::Stand => STAND_CYAN,
                    SpotKind::Gate => GATE_AMBER,
                };
                c.circle(x, y, r + 1.0 * s, k.name_halo, 0.0);
                c.circle(x, y, r, col, 0.0);
                if v.zoom >= 16.0 && !sp.code.is_empty() {
                    let t = if sp.kind == SpotKind::Gate { format!("{} {}", tr("Bramka"), sp.code) } else { sp.code.clone() };
                    c.text_halo(&t, x, y + r + 9.0 * s, 10.0 * s, col, k.name_halo, Align::Center, false);
                }
            }
        }
        // nazwy terminali i hangarów
        if v.zoom >= 15.0 {
            for a in l.areas.iter().filter(|a| matches!(a.kind, AreaKind::Terminal | AreaKind::Hangar) && !a.name.is_empty() && !a.ring.is_empty()) {
                let n = a.ring.len() as f64;
                let (la, lo) = (a.ring.iter().map(|p| p.0).sum::<f64>() / n, a.ring.iter().map(|p| p.1).sum::<f64>() / n);
                let (x, y) = to((la, lo));
                if x < 0.0 || y < 0.0 || x > wpx || y > hpx {
                    continue;
                }
                c.text_halo(&a.name, x, y, 11.0 * s, k.name, k.name_halo, Align::Center, false);
            }
        }
        // oznaczenia dróg kołowania (jak tabliczki: żółte na czarnym albo czarne na żółtym) i pasów
        let mut placed: Vec<(f32, f32, String)> = Vec::new();
        let seg = |a: (f32, f32), b: (f32, f32)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        for ln in &l.lines {
            let rwy = ln.kind == LineKind::Runway;
            if ln.code.is_empty() || ln.kind == LineKind::Hold || (rwy && v.zoom < 13.0) || (!rwy && v.zoom < 14.0) {
                continue;
            }
            let Some(f) = flat(&ln.pts) else { continue };
            let pts: Vec<(f32, f32)> = f.chunks_exact(2).map(|q| (q[0], q[1])).collect();
            let total: f32 = pts.windows(2).map(|w| seg(w[0], w[1])).sum();
            if total < 36.0 * s {
                continue;
            }
            let spacing = if rwy { 420.0 } else { 260.0 } * s;
            let count = ((total / spacing).floor() as usize).max(1);
            for i in 0..count {
                let target = total * (i as f32 + 0.5) / count as f32;
                let mut acc = 0.0;
                let mut at = pts[0];
                for w in pts.windows(2) {
                    let d = seg(w[0], w[1]);
                    if acc + d >= target && d > 0.0 {
                        let t = (target - acc) / d;
                        at = (w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t);
                        break;
                    }
                    acc += d;
                }
                if at.0 < 0.0 || at.1 < 0.0 || at.0 > wpx || at.1 > hpx {
                    continue;
                }
                let crowded = placed.iter().any(|(x, y, code)| {
                    let d = seg((*x, *y), at);
                    d < 22.0 * s || (code == &ln.code && d < 140.0 * s)
                });
                if crowded {
                    continue;
                }
                placed.push((at.0, at.1, ln.code.clone()));
                if rwy {
                    c.text_halo(&ln.code, at.0, at.1, 12.0 * s, 0xFFFFFFFF, 0xFF000000, Align::Center, true);
                } else {
                    let size = if v.zoom >= 16.0 { 13.0 } else { 11.0 } * s;
                    c.text_halo(&ln.code, at.0, at.1, size, k.label, k.label_halo, Align::Center, true);
                }
            }
        }
    }
}

/// Trasa kołowania: magenta z obwódką, przed przecinanymi pasami czerwone znaczniki „HOLD SHORT”.
fn draw_taxi_route(c: &mut Canvas, v: &View, s: f32, dark: bool, r: &layout::Route) {
    let f: Vec<f32> = r
        .pts
        .iter()
        .flat_map(|&p| {
            let (x, y) = screen_px(v, s, p);
            [x, y]
        })
        .collect();
    if let Some(p) = path_of(&f, false) {
        c.stroke_path_round(&p, if dark { 0xC00E1116 } else { 0xD0FFFFFF }, 8.0 * s);
        c.stroke_path_round(&p, TAXI_MAGENTA, 4.5 * s);
    }
    let halo = if dark { 0xC0000000 } else { 0xD0FFFFFF };
    let mut marks: Vec<(&layout::Mark, String)> = r.crossings.iter().map(|m| (m, format!("HOLD SHORT {}", m.label))).collect();
    if let Some(e) = &r.end {
        marks.push((e, if e.runway { format!("RWY {}", e.label) } else { e.label.clone() }));
    }
    for (m, label) in marks {
        let (x, y) = screen_px(v, s, (m.lat, m.lon));
        let col = if m.runway { HOLD_RED } else { TAXI_MAGENTA };
        c.circle(x, y, 7.5 * s, halo, 0.0);
        c.circle(x, y, 5.5 * s, col, 0.0);
        c.text_halo(&label, x, y - 13.0 * s, 12.0 * s, col, halo, Align::Center, true);
    }
}

/// Wiersze paska kołowania (pierwszy – gdzie jest samolot) i czy ostrzegać (pas tuż przed samolotem albo pod nim).
fn taxi_lines(st: &FlightState) -> Option<(Vec<String>, bool)> {
    let l = layout::at(st.position.lat, st.position.lon)?;
    let t = l.taxi_info(st.position.lat, st.position.lon, st.attitude.hdg_true_deg)?;
    let mut warn = false;
    let main = match (&t.on_runway, &t.on) {
        (Some(r), _) => {
            warn = true;
            trf!("Na pasie {r}")
        }
        (None, Some(o)) => match &t.next {
            Some((nx, d)) => format!("{} · {}", trf!("Na drodze {o}"), trf!("dalej {nx} za {d}", d = fmt_m(*d))),
            None => trf!("Na drodze {o}"),
        },
        _ => tr("Poza drogą kołowania").to_string(),
    };
    let mut out = vec![main];
    if let Some((rw, d)) = &t.runway_ahead {
        if *d < 150.0 {
            warn = true;
        }
        out.push(trf!("Przed tobą pas {rw} · {d}", d = fmt_m(*d)));
    }
    if let Some(d) = t.hold_ahead_m {
        if d < 40.0 {
            warn = true;
        }
        out.push(trf!("Miejsce oczekiwania · {d}", d = fmt_m(d)));
    }
    let route = NAV.with(|n| n.borrow().taxi_route.clone());
    if let Some(rem) = route.and_then(|r| r.remaining_from(st.position.lat, st.position.lon)) {
        out.push(trf!("Do celu {d}", d = fmt_m(rem)));
    }
    Some((out, warn))
}

/// Liczy trasę kołowania od samolotu (bez niego – od środka mapy).
fn plan_taxi(text: &str) {
    let snap = state().borrow().host.snapshot();
    let (la, lo) = snap.as_ref().map(|s| (s.position.lat, s.position.lon)).unwrap_or_else(|| NAV.with(|n| (n.borrow().view.lat, n.borrow().view.lon)));
    let t = text.trim().to_string();
    let (route, error) = if t.is_empty() {
        (None, None)
    } else {
        match layout::at(la, lo) {
            None => (None, Some(tr("Brak mapy lotniska w pobliżu – przybliż mapę do lotniska.").to_string())),
            Some(l) => match l.route((la, lo), &t) {
                Ok(r) => (Some(r), None),
                Err(e) => (None, Some(e)),
            },
        }
    };
    NAV.with(|n| {
        let mut n = n.borrow_mut();
        n.taxi_text = t.clone();
        n.taxi_route = route;
        n.taxi_error = error;
    });
    if let Some(u) = ui() {
        u.global::<App>().set_taxi_query(ss(t));
    }
}

// ---------- panel boczny ----------

fn side_hover() {
    let Some(u) = ui() else { return };
    let snap = state().borrow().host.snapshot();
    let txt = NAV.with(|n| {
        let n = n.borrow();
        n.hover.map(|(la, lo)| {
            let mut t = dms(la, lo);
            if let Some(s) = &snap {
                let var = mag_var(Some(s));
                t += &format!("\n{}°M · {:.1} NM {}", deg3(bearing_deg(s.position.lat, s.position.lon, la, lo) - var), distance_nm(s.position.lat, s.position.lon, la, lo), tr("od samolotu"));
            }
            t
        })
    });
    u.global::<App>().set_nav_hover(ss(txt.unwrap_or_default()));
}

fn side_panel(snap: &Option<FlightState>, tilted: bool) {
    let Some(u) = ui() else { return };
    let app = u.global::<App>();
    let set = state().borrow().s.clone();
    let units = crate::fmt::Units { meters: set.units_alt == 1, kmh: set.units_speed == 1 };
    let var = mag_var(snap.as_ref());
    let mut info: Vec<KV> = Vec::new();
    let kv = |k: &str, v: String| KV { k: ss(k), v: ss(v) };
    if let Some(s) = snap {
        info.push(kv(&tr("Pozycja"), dms(s.position.lat, s.position.lon)));
        info.push(kv(&tr("Wysokość"), format!("{} · AGL {}", units.alt_full(s.position.alt_ind_ft), units.alt_full(s.position.alt_agl_ft))));
        info.push(kv(&tr("Prędkość"), format!("GS {} · TAS {}", units.spd(s.speed.gs_kt), units.spd(s.speed.tas_kt))));
        info.push(kv(&tr("Kurs / ścieżka"), format!("{}°M / {}°M", deg3(s.attitude.hdg_mag_deg), deg3(s.attitude.track_true_deg - var))));
        info.push(kv(&tr("Wiatr"), format!("{}° / {:.0} kt", deg3(s.environment.wind_dir_deg - var), s.environment.wind_spd_kt)));
        info.push(kv(&tr("Deklinacja"), format!("{:+.1}°", var)));
        let e = sun_elev(s.position.lat, s.position.lon, subsolar(sim_unix(Some(s))));
        info.push(kv(&tr("Słońce"), format!("{:+.0}° · {}", e, sun_word(e))));
    }
    app.set_nav_info(model(info));

    let (la, lo, has_ac) = NAV.with(|n| origin(&n.borrow(), snap.as_ref()));
    let row = |name: String, a: String, b: String, level: f32, id: String| RowV { name: ss(name), a: ss(a), b: ss(b), level, id: ss(id) };
    let apts: Vec<RowV> = airports::db()
        .map(|db| {
            db.within(la, lo, 80.0, false)
                .into_iter()
                .filter(|(_, a)| a.kind <= 2)
                .take(7)
                .map(|(d, a)| row(format!("{} {}", a.ident, a.name), format!("{}° · {:.1} NM", deg3(bearing_deg(la, lo, a.lat, a.lon) - var), d), a.runways.first().map(|r| format!("RWY {}/{} · {} ft", r.le, r.he, r.length_ft)).unwrap_or_default(), (1.0 - d / 80.0) as f32, a.ident.clone()))
                .collect()
        })
        .unwrap_or_default();
    app.set_nav_airports(model(apts));
    let vors: Vec<RowV> = navaids::db()
        .map(|db| {
            db.within(la, lo, 120.0)
                .into_iter()
                .filter(|(_, a)| a.kind.is_vor() || a.kind.is_ndb())
                .take(7)
                .map(|(d, a)| {
                    let radial = bearing_deg(a.lat, a.lon, la, lo) - a.mag_var;
                    row(format!("{} {} · {}", a.ident, a.kind.label(), a.freq_text()), if a.kind.is_vor() { format!("R-{} · {:.1} NM", deg3(radial), d) } else { format!("{}° · {:.1} NM", deg3(bearing_deg(la, lo, a.lat, a.lon) - var), d) }, a.name.clone(), (1.0 - d / 120.0) as f32, a.ident.clone())
                })
                .collect()
        })
        .unwrap_or_default();
    app.set_nav_vors(model(vors));

    // karta narzędzia
    let (tool, title, rows) = NAV.with(|n| {
        let n = n.borrow();
        let mut rows: Vec<(String, String)> = Vec::new();
        let mut title = String::new();
        match n.tool {
            1 => {
                title = tr("Radiale").to_string();
                match &n.ref_pt {
                    None => rows.push((tr("Krok 1").to_string(), tr("Kliknij VOR, lotnisko albo dowolny punkt na mapie").to_string())),
                    Some(r) => {
                        rows.push((tr("Punkt").to_string(), r.name.clone()));
                        rows.push((tr("Deklinacja").to_string(), format!("{:+.1}°", r.var)));
                        let o = if has_ac { Some((la, lo)) } else { n.hover };
                        if let Some((pla, plo)) = o {
                            let rad = bearing_deg(r.lat, r.lon, pla, plo) - r.var;
                            let to = bearing_deg(pla, plo, r.lat, r.lon) - r.var;
                            let dist = distance_nm(r.lat, r.lon, pla, plo);
                            rows.push((if has_ac { tr("Samolot na radialu") } else { tr("Kursor na radialu") }.to_string(), format!("R-{} · {:.1} NM", deg3(rad), dist)));
                            rows.push((tr("Kurs do punktu").to_string(), format!("{}°", deg3(to))));
                            if let (Some(sel), Some(s)) = (n.sel_radial, snap.as_ref()) {
                                let off = norm180(rad - sel as f64).to_radians();
                                let cw = dist * off.sin();
                                let out = dist * off.cos();
                                let course = if n.inbound { norm360(sel as f64 + 180.0) } else { sel as f64 };
                                let xtk = if n.inbound { -cw } else { cw };
                                let behind = out < -0.3;
                                let intercept = if behind { 0.0 } else { (xtk.abs() * 30.0).min(45.0) };
                                let track = if behind { to } else { norm360(course - xtk.signum() * intercept) };
                                let tas = s.speed.tas_kt;
                                let wfrom = s.environment.wind_dir_deg - var;
                                let wca = if tas > 40.0 { ((s.environment.wind_spd_kt * (wfrom - track).to_radians().sin()) / tas).clamp(-1.0, 1.0).asin().to_degrees() } else { 0.0 };
                                rows.push((tr("Wybrany radial").to_string(), format!("R-{} {}", deg3(sel as f64), if n.inbound { "IN" } else { "OUT" })));
                                rows.push((tr("Kurs po radialu").to_string(), format!("{}°", deg3(course))));
                                rows.push((tr("Odchylenie boczne").to_string(), format!("{:.2} NM {}", xtk.abs(), if xtk > 0.0 { tr("w prawo") } else { tr("w lewo") })));
                                if behind {
                                    rows.push((tr("Uwaga").to_string(), tr("Samolot po złej stronie punktu – leć najpierw do punktu").to_string()));
                                } else if xtk.abs() < 0.3 {
                                    rows.push((tr("Stan").to_string(), tr("Na radialu").to_string()));
                                }
                                rows.push((tr("Kąt przechwycenia").to_string(), format!("{intercept:.0}°")));
                                rows.push((tr("Ścieżka do przechwycenia").to_string(), format!("{}°", deg3(track))));
                                rows.push((tr("Kurs z poprawką na wiatr").to_string(), format!("{}° (WCA {:+.0}°)", deg3(track + wca), wca)));
                            } else if n.sel_radial.is_none() {
                                rows.push((tr("Krok 2").to_string(), tr("Kliknij na mapie, aby wybrać radial").to_string()));
                            } else if let Some(sel) = n.sel_radial {
                                rows.push((tr("Wybrany radial").to_string(), format!("R-{} {}", deg3(sel as f64), if n.inbound { "IN" } else { "OUT" })));
                            }
                        }
                    }
                }
            }
            2 => {
                title = tr("Pomiar").to_string();
                match n.measure.len() {
                    0 => rows.push((tr("Krok 1").to_string(), tr("Kliknij punkt początkowy").to_string())),
                    _ => {
                        let a = n.measure[0];
                        rows.push((tr("Od").to_string(), dms(a.0, a.1)));
                        if let Some(b) = n.measure.get(1).copied().or(n.hover) {
                            let d = distance_nm(a.0, a.1, b.0, b.1);
                            let brg = bearing_deg(a.0, a.1, b.0, b.1);
                            rows.push((tr("Do").to_string(), dms(b.0, b.1)));
                            rows.push((tr("Odległość").to_string(), format!("{:.2} NM · {:.1} km", d, d * 1.852)));
                            rows.push((tr("Namiar").to_string(), format!("{}°M ({}°T)", deg3(brg - var), deg3(brg))));
                            rows.push((tr("Namiar odwrotny").to_string(), format!("{}°M", deg3(brg + 180.0 - var))));
                            if let Some(s) = snap.as_ref().filter(|s| s.speed.gs_kt > 30.0) {
                                rows.push((tr("Czas przy obecnej GS").to_string(), crate::fmt::ete(d / s.speed.gs_kt * 3600.0)));
                            }
                        }
                    }
                }
            }
            3 => {
                title = "Direct To".to_string();
                rows.push((tr("Krok 1").to_string(), tr("Kliknij lotnisko, pomoc nawigacyjną albo dowolny punkt na mapie").to_string()));
            }
            _ => {
                if let Some(p) = &n.pick {
                    title = tr("Wskazany obiekt").to_string();
                    rows = p.clone();
                }
            }
        }
        (n.tool, title, rows)
    });
    let direct = NAV.with(|n| n.borrow().direct.clone());
    app.set_nav_direct(model(direct.as_ref().map(|d| direct_rows(snap.as_ref(), d)).unwrap_or_default().into_iter().map(|(k, v)| KV { k: ss(k), v: ss(v) }).collect()));
    app.set_nav_tool_title(ss(title));
    app.set_nav_tool(model(rows.into_iter().map(|(k, v)| KV { k: ss(k), v: ss(v) }).collect()));
    let lay = set.nav_layers;
    // ---------- kołowanie ----------
    let (vlat, vlon, vzoom, taxi_route, taxi_error) = NAV.with(|n| {
        let n = n.borrow();
        (n.view.lat, n.view.lon, n.view.zoom, n.taxi_route.clone(), n.taxi_error.clone())
    });
    let taxi_layout = if lay & NAV_LAYOUT_OFF != 0 {
        None
    } else {
        snap.as_ref().and_then(|s| layout::at(s.position.lat, s.position.lon)).or_else(|| if vzoom >= 12.5 { layout::at(vlat, vlon) } else { None })
    };
    let mut taxi_info: Vec<KV> = Vec::new();
    if let Some(s) = snap.as_ref().filter(|_| NAV.with(|n| n.borrow().taxi_active)) {
        if let Some((lines, _)) = taxi_lines(s) {
            taxi_info = lines.into_iter().enumerate().map(|(i, l)| kv(if i == 0 { tr("Teraz") } else { "" }, l)).collect();
        }
    }
    let mut taxi_rows: Vec<KV> = Vec::new();
    if let Some(e) = &taxi_error {
        taxi_rows.push(kv(tr("Uwaga"), e.clone()));
    }
    if let Some(r) = &taxi_route {
        taxi_rows.push(kv(tr("Trasa"), if r.via.is_empty() { "—".to_string() } else { r.via.join(" → ") }));
        let min = (r.length_m / (15.0 * 1852.0 / 60.0)).round().max(1.0) as i64;
        taxi_rows.push(kv(tr("Długość"), trf!("{len} · ok. {min} min przy 15 kt", len = fmt_m(r.length_m))));
        if !r.crossings.is_empty() {
            taxi_rows.push(kv(tr("Przecina pas"), r.crossings.iter().map(|m| m.label.clone()).collect::<Vec<_>>().join(", ")));
        }
        if let Some(e) = r.end.as_ref().filter(|e| e.runway) {
            taxi_rows.push(kv(tr("Na końcu"), trf!("zatrzymaj się przed pasem {p}", p = e.label)));
        }
    }
    let ends = taxi_layout.as_ref().map(|l| l.runway_ends.clone()).unwrap_or_default();
    let taxi_title = match &taxi_layout {
        Some(l) => l.ident.clone(),
        None if taxi_route.is_some() || taxi_error.is_some() => "—".to_string(),
        None if layout::loading() && vzoom >= 12.5 => tr("pobieranie…").to_string(),
        None => String::new(),
    };
    app.set_taxi_airport(ss(taxi_title));
    app.set_taxi_runways_a(model(ends.iter().take(4).map(|e| ss(e)).collect()));
    app.set_taxi_runways_b(model(ends.iter().skip(4).take(4).map(|e| ss(e)).collect()));
    app.set_taxi_info(model(taxi_info));
    app.set_taxi_rows(model(taxi_rows));
    let (inbound, has_ref, has_sel) = NAV.with(|n| {
        let n = n.borrow();
        (n.inbound, n.ref_pt.is_some(), n.sel_radial.is_some())
    });
    app.set_nav(NavV {
        apt: lay & NAV_APT != 0,
        vor: lay & NAV_VOR != 0,
        ndb: lay & NAV_NDB != 0,
        vor_rose: lay & NAV_VOR_ROSE != 0,
        rose: lay & NAV_ROSE != 0,
        rings: lay & NAV_RINGS != 0,
        vector: lay & NAV_VECTOR != 0,
        track: lay & NAV_TRACK != 0,
        route: lay & NAV_ROUTE != 0,
        curtain: lay & NAV_CURTAIN != 0,
        rwy: lay & NAV_RWY != 0,
        tool,
        tilted,
        inbound,
        has_ref,
        has_sel,
        has_data: snap.is_some(),
        plan: set.nav_plan,
        shots: set.nav_shots,
        radar: lay & NAV_RADAR != 0,
        metar: lay & NAV_METAR != 0,
        traffic: lay & NAV_TRAFFIC != 0,
        range: lay & NAV_RANGE != 0,
        appr: lay & NAV_APPR != 0,
        night: lay & NAV_NIGHT != 0,
        grid: lay & NAV_GRID != 0,
        layout: lay & NAV_LAYOUT_OFF == 0,
        taxi: lay & NAV_TAXI_OFF == 0,
        style: set.map_style,
        has_direct: direct.is_some(),
        wx: ss(wx_status(lay)),
    });
}

/// Dopasowuje widok do punktów (trasa planu) – bez śledzenia samolotu.
pub fn fit_points(pts: &[(f64, f64)]) {
    if let Some(b) = map::bounds(pts.iter().copied()) {
        NAV.with(|n| {
            let mut n = n.borrow_mut();
            n.view.fit(b);
            n.view.follow = false;
            n.view.user_moved = true;
        });
        if let Some(u) = ui() {
            u.global::<App>().set_follow(false);
        }
    }
}

/// Pokazuje miejsce na mapie (zrzut ekranu, punkt planu) – bez śledzenia samolotu.
pub fn show_at(lat: f64, lon: f64) {
    NAV.with(|n| {
        let mut n = n.borrow_mut();
        n.view.lat = lat;
        n.view.lon = lon;
        n.view.zoom = n.view.zoom.max(11.0);
        n.view.follow = false;
        n.view.user_moved = true;
    });
    if let Some(u) = ui() {
        u.global::<App>().set_follow(false);
    }
}

/// Etykiety mapy z obrazu (nieużywane poza 2D).
#[allow(dead_code)]
pub fn reset() {
    NAV.with(|n| n.borrow_mut().view.follow = true);
}

/// Pochylenie mapy (°, 0 – płaska); używane przy zrzutach testowych interfejsu.
pub fn set_tilt(t: f64) {
    NAV.with(|n| n.borrow_mut().view.tilt = t.clamp(0.0, map::MAX_TILT));
}
