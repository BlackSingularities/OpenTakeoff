//! Analiza całego lotu z zapisanego toru: bramki stabilnego podejścia (1000 i 500 ft), przekroczenia prędkości
//! klap i ograniczenia 250 kt, przechyły, przeciążenia, szybkie opadanie przy ziemi i odchyłki od planu.

use super::landing;
use super::model::{FlightLog, TrackPoint};
use crate::lang::tr;
use crate::trf;

/// Wynik jednej kontroli albo jedno zdarzenie na torze.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub t: i64,
    /// Koniec zdarzenia (równy `t` dla chwili).
    pub end: i64,
    /// Krótki opis (także na mapie).
    pub title: String,
    pub note: String,
    /// 0 dobrze, 1 uwaga, 2 źle.
    pub tone: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    /// Bramki podejść, po kolei.
    pub gates: Vec<Item>,
    /// Przekroczenia i odchyłki po czasie.
    pub events: Vec<Item>,
}

/// Prędkości maksymalne dla kolejnych położeń dźwigni klap (od pierwszego wysunięcia). None – typ nieznany.
fn flap_limits(aircraft: &str) -> Option<&'static [i32]> {
    let t = aircraft.to_uppercase();
    let has = |names: &[&str]| names.iter().any(|n| t.contains(n));
    if has(&["A321", "A21N"]) {
        Some(&[235, 215, 195, 190])
    } else if has(&["A318", "A319", "A320", "A20N", "A19N"]) {
        Some(&[230, 200, 185, 177])
    } else if has(&["A330", "A339", "A333", "A332"]) {
        Some(&[240, 196, 186, 180])
    } else if has(&["A350", "A359", "A35K"]) {
        Some(&[255, 212, 195, 186])
    } else if has(&["A380", "A388"]) {
        Some(&[263, 220, 196, 182])
    } else if has(&["737", "B738", "B739", "B38M"]) {
        Some(&[250, 250, 250, 210, 200, 190, 175, 162])
    } else if has(&["777", "77W", "B77"]) {
        Some(&[265, 245, 230, 225, 200, 180])
    } else if has(&["CESSNA 172", "C172", "172 SKYHAWK", "SKYHAWK"]) {
        Some(&[110, 85, 85])
    } else {
        None
    }
}

/// Odcinki toru, na których warunek trwał co najmniej `min_ms`; przerwy do `gap_ms` nie dzielą odcinka.
fn runs(track: &[TrackPoint], min_ms: i64, gap_ms: i64, cond: impl Fn(&TrackPoint) -> bool) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (i, p) in track.iter().enumerate() {
        if !cond(p) {
            continue;
        }
        match out.last_mut() {
            Some(l) if l.1 + 1 == i || p.t - track[l.1].t <= gap_ms => l.1 = i,
            _ => out.push((i, i)),
        }
    }
    out.retain(|(a, b)| track[*b].t - track[*a].t >= min_ms);
    out
}

fn unit(lat: f64, lon: f64) -> [f64; 3] {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
const EARTH_NM: f64 = 3440.065;
fn dist_nm(a: [f64; 3], b: [f64; 3]) -> f64 {
    len(cross(a, b)).atan2(dot(a, b)) * EARTH_NM
}

/// Odległość od najbliższego odcinka planu (NM), po kole wielkim.
fn off_route(plan: &[[f64; 3]], p: [f64; 3]) -> f64 {
    plan.windows(2)
        .map(|w| {
            let n = cross(w[0], w[1]);
            let l = len(n);
            let ends = dist_nm(w[0], p).min(dist_nm(w[1], p));
            if l < 1e-9 {
                return ends;
            }
            let n = [n[0] / l, n[1] / l, n[2] / l];
            if dot(cross(w[0], p), n) >= 0.0 && dot(cross(p, w[1]), n) >= 0.0 {
                dot(p, n).clamp(-1.0, 1.0).asin().abs() * EARTH_NM
            } else {
                ends
            }
        })
        .fold(f64::INFINITY, f64::min)
}

/// Chwile przyziemień: przejście z powietrza na ziemię (odbicia w ciągu 30 s to jedno lądowanie).
fn touchdowns(t: &[TrackPoint]) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for i in 1..t.len() {
        if t[i].on_ground == Some(true) && t[i - 1].on_ground == Some(false) && out.last().map_or(true, |l| t[i].t - t[*l].t > 30_000) {
            out.push(i);
        }
    }
    out
}

fn gate(t: &[TrackPoint], td: usize, from: usize, height: i32, uses_gear: bool) -> Option<Item> {
    let ground = t[td].alt_ft;
    let hat = |p: &TrackPoint| p.alt_ft - ground;
    let j = (from..td).rev().find(|&j| hat(&t[j]) >= height)?;
    // Rzadki zapis albo start z przyziemieniem obok – punkt musi leżeć przy bramce
    if hat(&t[j]) > height + 300 {
        return None;
    }
    let p = &t[j];
    // Prędkość podejścia: mediana z ostatnich 300 ft przed wyrównaniem
    let mut v: Vec<i32> = t[j..td].iter().filter(|p| (50..=300).contains(&hat(p))).filter_map(|p| p.ias_kt).collect();
    v.sort_unstable();
    let vapp = v.get(v.len() / 2).copied();
    let mut bad: Vec<String> = Vec::new();
    if let (Some(v), Some(ias)) = (vapp, p.ias_kt) {
        let d = ias - v;
        if d > if height >= 1000 { 30 } else { 15 } {
            bad.push(trf!("za szybko o {d} kt"));
        } else if d < -10 {
            let d = -d;
            bad.push(trf!("za wolno o {d} kt"));
        }
    }
    let limit = if height >= 1000 { -1200 } else { -1000 };
    if let Some(vs) = p.vs_fpm {
        if vs < limit {
            bad.push(trf!("opadanie {vs} ft/min"));
        } else if vs > 200 {
            bad.push(tr("wznoszenie").to_string());
        }
    }
    if let Some(b) = p.bank_deg {
        if b.abs() > if height >= 1000 { 15.0 } else { 7.0 } {
            bad.push(trf!("przechył {b}°", b = b.abs().round() as i32));
        }
    }
    if uses_gear && p.gear == Some(false) {
        bad.push(tr("podwozie schowane").to_string());
    }
    if height < 1000 {
        if let (Some(a), Some(b)) = (p.flaps, t[td].flaps) {
            if a < b {
                bad.push(tr("klapy jeszcze nie do lądowania").to_string());
            }
        }
    }
    let values: Vec<String> = [p.ias_kt.map(|x| format!("{x} kt")), p.vs_fpm.map(|x| format!("{x} ft/min"))].into_iter().flatten().collect();
    let values = values.join(", ");
    let tone = if bad.is_empty() { 0 } else if height >= 1000 { 1 } else { 2 };
    Some(Item {
        t: p.t,
        end: p.t,
        title: if bad.is_empty() { trf!("{height} ft: stabilnie") } else { trf!("{height} ft: niestabilnie") },
        note: if bad.is_empty() { values } else { format!("{} ({values})", bad.join(", ")) },
        tone,
    })
}

/// Pełna analiza lotu. `plan` – punkty trasy z planu (pusty, gdy lot był bez planu).
pub fn build(f: &FlightLog, plan: &[(f64, f64)]) -> Review {
    let t = &f.track;
    let mut r = Review::default();
    if t.len() < 30 {
        return r;
    }
    let uses_gear = t.iter().any(|p| p.gear == Some(false));
    let mut from = 0;
    for td in touchdowns(t) {
        for h in [1000, 500] {
            r.gates.extend(gate(t, td, from, h, uses_gear));
        }
        from = td;
    }

    let air = |p: &TrackPoint| p.on_ground != Some(true);
    let peak = |a: usize, b: usize, f: &dyn Fn(&TrackPoint) -> f64| t[a..=b].iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    let ev = &mut r.events;
    let mut push = |a: usize, b: usize, title: String, note: String, tone: i32| ev.push(Item { t: t[a].t, end: t[b].t, title, note, tone });

    // Klapy: każde położenie ma swoją prędkość (znana tylko dla części typów)
    if let Some(limits) = f.aircraft.as_deref().and_then(flap_limits) {
        let over = |p: &TrackPoint| -> Option<i32> {
            let limit = *limits.get(usize::try_from(p.flaps? - 1).ok()?)?;
            Some(p.ias_kt? - limit)
        };
        for (a, b) in runs(t, 3_000, 10_000, |p| air(p) && over(p).is_some_and(|d| d > 5)) {
            let Some(w) = t[a..=b].iter().max_by_key(|p| over(p).unwrap_or(i32::MIN)) else { continue };
            let (n, d) = (w.flaps.unwrap_or(0), over(w).unwrap_or(0));
            push(a, b, tr("Za szybko na klapach").to_string(), trf!("położenie {n}: {d} kt ponad dopuszczalną"), if d > 15 { 2 } else { 1 });
        }
    }
    // 250 kt poniżej 10 000 ft
    for (a, b) in runs(t, 10_000, 20_000, |p| air(p) && p.alt_ft < 9_800 && p.ias_kt.is_some_and(|v| v > 260)) {
        let v = peak(a, b, &|p| p.ias_kt.unwrap_or(0) as f64) as i32;
        push(a, b, tr("Ponad 250 kt poniżej 10 000 ft").to_string(), trf!("do {v} kt"), 1);
    }
    for (a, b) in runs(t, 2_000, 10_000, |p| air(p) && p.bank_deg.is_some_and(|v| v.abs() > 35.0)) {
        let v = peak(a, b, &|p| p.bank_deg.unwrap_or(0.0).abs() as f64).round() as i32;
        push(a, b, tr("Duży przechył").to_string(), trf!("do {v}°"), if v > 45 { 2 } else { 1 });
    }
    for (a, b) in runs(t, 0, 10_000, |p| air(p) && p.g_load.is_some_and(|g| g > 2.0 || g < 0.2)) {
        let Some(w) = t[a..=b].iter().filter_map(|p| p.g_load).max_by(|x, y| (x - 1.0).abs().total_cmp(&(y - 1.0).abs())) else { continue };
        push(a, b, tr("Przeciążenie").to_string(), format!("{w:.1} g"), if !(0.0..=2.5).contains(&w) { 2 } else { 1 });
    }
    for (a, b) in runs(t, 3_000, 10_000, |p| air(p) && p.agl_ft.is_some_and(|h| h < 1_000) && p.vs_fpm.is_some_and(|v| v < -1_500)) {
        let v = peak(a, b, &|p| -(p.vs_fpm.unwrap_or(0) as f64)) as i32;
        push(a, b, tr("Szybkie opadanie blisko ziemi").to_string(), trf!("do {v} ft/min"), 2);
    }
    // Odchyłki od planu: pomijamy okolice obu lotnisk (wektorowanie, kręgi)
    if plan.len() >= 2 {
        let route: Vec<[f64; 3]> = plan.iter().map(|p| unit(p.0, p.1)).collect();
        let (first, last) = (route[0], route[route.len() - 1]);
        let off: Vec<f64> = t
            .iter()
            .map(|p| {
                let u = unit(p.lat, p.lon);
                if dist_nm(u, first) < 25.0 || dist_nm(u, last) < 25.0 {
                    0.0
                } else {
                    off_route(&route, u)
                }
            })
            .collect();
        let far = |p: &TrackPoint| off[t.partition_point(|x| x.t < p.t).min(off.len() - 1)] > 5.0;
        for (a, b) in runs(t, 60_000, 60_000, far) {
            let d = off[a..=b].iter().cloned().fold(0.0, f64::max).round() as i32;
            push(a, b, tr("Poza trasą planu").to_string(), trf!("do {d} NM od planu"), if d > 20 { 2 } else { 1 });
        }
    }
    r.events.sort_by_key(|e| e.t);
    // Ocena lądowania jako ostatnia pozycja listy podejść
    for l in f.all_landings() {
        if let Some(at) = l.at {
            let tone = if l.score >= 75 { 0 } else if l.score >= 50 { 1 } else { 2 };
            r.gates.push(Item { t: at, end: at, title: trf!("Przyziemienie: {s}", s = l.score), note: format!("{}, {} ft/min", landing::grade_of(l.score), l.vs_fpm), tone });
        }
    }
    r.gates.sort_by_key(|g| g.t);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zniżanie 3° z 1500 ft co sekundę, potem dobieg.
    fn approach(edit: impl Fn(i32, &mut TrackPoint)) -> FlightLog {
        let mut track = Vec::new();
        for i in 0..140i32 {
            let h = (1_500 - i * 12).max(0);
            let mut p = TrackPoint {
                t: i as i64 * 1_000,
                lat: 52.0 + i as f64 * 0.0006,
                lon: 20.0,
                alt_ft: 300 + h,
                gs_kt: 140,
                ias_kt: Some(138),
                vs_fpm: Some(-720),
                bank_deg: Some(1.0),
                agl_ft: Some(h),
                g_load: Some(1.0),
                on_ground: Some(h == 0),
                flaps: Some(4),
                gear: Some(true),
                ..Default::default()
            };
            edit(h, &mut p);
            track.push(p);
        }
        FlightLog { aircraft: Some("Airbus A320neo".into()), track, ..Default::default() }
    }

    #[test]
    fn stable_approach() {
        let r = build(&approach(|_, _| {}), &[]);
        assert_eq!(r.gates.iter().map(|g| g.tone).collect::<Vec<_>>(), vec![0, 0], "{r:?}");
        assert!(r.events.is_empty(), "{r:?}");
    }

    #[test]
    fn fast_and_unconfigured() {
        // Do 600 ft szybko, klapy 4 przy 200 kt, potem klapy dopiero na 400 ft
        let r = build(
            &approach(|h, p| {
                if h > 600 {
                    p.ias_kt = Some(200);
                }
                if (400..600).contains(&h) {
                    p.flaps = Some(3);
                }
                if h > 1_200 {
                    p.gear = Some(false);
                }
            }),
            &[],
        );
        assert_eq!(r.gates.iter().map(|g| g.tone).collect::<Vec<_>>(), vec![1, 2], "{r:?}");
        assert_eq!(r.events.len(), 1, "{r:?}");
        assert_eq!(r.events[0].tone, 2);
    }

    #[test]
    fn bank_and_route() {
        let r = build(&approach(|h, p| if (1_100..1_200).contains(&h) { p.bank_deg = Some(-40.0) }), &[]);
        assert_eq!(r.events.len(), 1, "{r:?}");
        // Równik: 1° szerokości to 60 NM
        let route = [unit(0.0, 0.0), unit(0.0, 10.0)];
        assert!((off_route(&route, unit(1.0, 5.0)) - 60.04).abs() < 0.1);
        assert!((off_route(&route, unit(0.0, 11.0)) - 60.04).abs() < 0.1);
    }
}
