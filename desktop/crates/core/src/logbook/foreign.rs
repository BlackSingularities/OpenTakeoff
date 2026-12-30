//! Import dzienników z innych programów (Volanta, SimToolkitPro i podobne): CSV, JSON, GPX oraz ZIP z takimi
//! plikami. Programy nazywają kolumny różnie i zmieniają je między wersjami, więc importer szuka pól po
//! wielu nazwach (wielkość liter, spacje i podkreślenia bez znaczenia). Ten sam lot dostaje zawsze ten sam
//! identyfikator – także w telefonie (`LogbookImporter.kt`) – więc ponowny import niczego nie dubluje.

use std::collections::HashMap;
use std::io::{Cursor, Read};

use serde_json::Value;
use sha1::{Digest, Sha1};

use super::model::{FlightLog, TrackPoint};
use crate::navdata::math::distance_nm;

const START: &[&str] = &[
    "start", "starttime", "departuretime", "actualdeparturetime", "departuredatetime", "offblocktime", "offblock", "blockoff", "blockofftime", "outtime", "takeofftime", "takeoff", "departedat", "startedat",
    "departureat", "starttimeutc", "departuretimeutc", "timedeparture", "deptime", "deptimehhmm", "deptimeutc", "actualdep", "datetime", "flightdate", "departuredate", "depdate", "depdateddmmyy", "startdate", "date", "dateutc",
    "createdat",
];
const DATE: &[&str] = &["date", "dateutc", "flightdate", "departuredate", "depdate", "depdateddmmyy", "startdate", "day"];
/// Data do godziny lądowania: własna, a gdy jej nie ma – data lotu.
const END_DATE: &[&str] = &[
    "arrdate", "arrdateddmmyy", "arrivaldate", "enddate", "landingdate", "date", "dateutc", "flightdate", "departuredate", "depdate", "depdateddmmyy", "startdate", "day",
];
const END: &[&str] = &[
    "end", "endtime", "arrivaltime", "actualarrivaltime", "arrivaldatetime", "onblocktime", "onblock", "blockon", "blockontime", "intime", "landingtime", "arrivedat", "endedat", "arrivalat", "endtimeutc", "arrivaltimeutc",
    "timearrival", "arrtime", "arrtimehhmm", "arrtimeutc", "actualarr",
];
const FROM: &[&str] = &[
    "from", "fromicao", "origin", "originicao", "originicaocode", "originident", "departure", "departureicao", "departureicaocode", "departureairport", "departureairporticao", "departureident", "originairport",
    "originairporticao", "dep", "depicao", "depairport", "adep", "orig", "origicao",
];
const TO: &[&str] = &[
    "to", "toicao", "destination", "destinationicao", "destinationicaocode", "destinationident", "arrival", "arrivalicao", "arrivalicaocode", "arrivalairport", "arrivalairporticao", "arrivalident", "destinationairport",
    "destinationairporticao", "arr", "arricao", "arrairport", "ades", "dest", "desticao",
];
const AIRCRAFT: &[&str] = &[
    "aircraft", "aircraftname", "aircrafttitle", "aircrafttype", "aircraftmodel", "aircrafttypename", "aircrafticao", "aircrafticaocode", "aircrafttypeicao", "aircraftcode", "plane", "airplane", "airframe", "airframename",
    "airframeicao", "actype", "model", "type", "registration", "aircraftregistration", "aircraftreg",
];
const MINUTES: &[&str] = &["durationmin", "durationminutes", "duration", "flighttime", "blocktime", "totaltime", "airtime", "flightduration", "flighttimeminutes", "elapsed"];
const SECONDS: &[&str] = &["durations", "durationsec", "durationseconds", "flighttimeseconds"];
const DISTANCE: &[&str] = &["distancenm", "distance", "dist", "distancenauticalmiles", "distanceflown", "flightdistance"];
const ALTITUDE: &[&str] = &["maxaltft", "maxaltitude", "maxalt", "altitude", "cruisealtitude", "cruisingaltitude", "cruisealt"];
const LISTS: &[&str] = &["flights", "logbook", "data", "items", "records", "entries", "results", "pireps"];
const TRACKS: &[&str] = &["track", "path", "positions", "trackpoints", "trail", "points", "flightpath"];
const DAY_MS: i64 = 86_400_000;
const MAX_ENTRY: u64 = 64 * 1024 * 1024;

/// Skąd brać położenie lotnisk (baza OurAirports).
pub struct Airports<'a> {
    /// Kod → (kod ICAO, szerokość, długość).
    pub find: &'a dyn Fn(&str) -> Option<(String, f64, f64)>,
    /// Lotnisko przy punkcie – do śladów GPX.
    pub near: &'a dyn Fn(f64, f64) -> Option<String>,
}

#[derive(Debug, Default)]
pub struct Decoded {
    pub flights: Vec<FlightLog>,
    /// Wpisy, w których nie dało się odczytać daty.
    pub no_date: usize,
    /// Wpisy z datą, ale bez znanego lotniska (i bez toru lotu).
    pub no_airport: usize,
}

impl Decoded {
    /// Wpisy, których nie dało się użyć.
    pub fn unusable(&self) -> usize {
        self.no_date + self.no_airport
    }

    fn add(&mut self, other: Decoded) {
        for f in other.flights {
            if !self.flights.iter().any(|x| x.id == f.id) {
                self.flights.push(f);
            }
        }
        self.no_date += other.no_date;
        self.no_airport += other.no_airport;
    }
}

/// Czyta plik z innego programu. Err – to nie jest dziennik lotów.
pub fn decode(bytes: &[u8], airports: &Airports) -> Result<Decoded, String> {
    if bytes.starts_with(b"PK\x03\x04") {
        return zip(bytes, airports);
    }
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}').trim();
    let out = match text.chars().next() {
        Some('{' | '[') => json(text, airports)?,
        Some('<') => gpx(text, airports)?,
        Some(_) => csv_text(text, airports)?,
        None => Decoded::default(),
    };
    if out.flights.is_empty() && out.unusable() == 0 {
        return Err(crate::lang::tr("W pliku nie ma lotów").into());
    }
    Ok(out)
}

fn zip(bytes: &[u8], airports: &Airports) -> Result<Decoded, String> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let mut out = Decoded::default();
    for i in 0..z.len() {
        let mut data = Vec::new();
        {
            let Ok(f) = z.by_index(i) else { continue };
            let Ok(name) = f.name().map(|n| n.to_lowercase()) else { continue };
            if ![".json", ".csv", ".gpx"].iter().any(|e| name.ends_with(e)) {
                continue;
            }
            if f.take(MAX_ENTRY).read_to_end(&mut data).is_err() {
                continue;
            }
        }
        // Pliki poboczne (ustawienia, opisy) nie są błędem
        if let Ok(d) = decode(&data, airports) {
            out.add(d);
        }
    }
    if out.flights.is_empty() && out.unusable() == 0 {
        return Err(crate::lang::tr("W pliku nie ma lotów").into());
    }
    Ok(out)
}

fn gpx(text: &str, airports: &Airports) -> Result<Decoded, String> {
    let mut f = super::export::from_gpx(text)?;
    f.from = f.track.first().and_then(|p| (airports.near)(p.lat, p.lon));
    f.to = f.track.last().and_then(|p| (airports.near)(p.lat, p.lon));
    f.id = stable_id(f.start, f.from.as_deref().unwrap_or(""), f.to.as_deref().unwrap_or(""));
    Ok(Decoded { flights: vec![f], ..Default::default() })
}

type Row = HashMap<String, String>;

/// Nazwa pola bez wielkości liter, spacji i znaków („Departure ICAO” → „departureicao”).
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase()
}

fn csv_text(text: &str, airports: &Airports) -> Result<Decoded, String> {
    let head = text.lines().next().unwrap_or("");
    let sep = [b',', b';', b'\t'].into_iter().max_by_key(|s| head.bytes().filter(|b| b == s).count()).unwrap_or(b',');
    let mut r = csv::ReaderBuilder::new().delimiter(sep).flexible(true).from_reader(text.as_bytes());
    let header: Vec<String> = r.headers().map_err(|e| e.to_string())?.iter().map(norm).collect();
    if !header.iter().any(|h| FROM.contains(&h.as_str()) || TO.contains(&h.as_str())) {
        return Err(crate::lang::tr("W pliku nie ma lotów").into());
    }
    let mut out = Decoded::default();
    for rec in r.records().flatten() {
        let mut row = Row::new();
        for (h, v) in header.iter().zip(rec.iter()) {
            row.entry(h.clone()).or_insert_with(|| v.trim().to_string());
        }
        push(&mut out, &row, Vec::new(), airports);
    }
    Ok(out)
}

fn json(text: &str, airports: &Airports) -> Result<Decoded, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Decoded::default();
    for item in list(&v, 0) {
        let Some(obj) = item.as_object() else { continue };
        let mut row = Row::new();
        flatten("", item, &mut row, 0);
        let points = obj.iter().find(|(k, _)| TRACKS.contains(&norm(k).as_str())).and_then(|(_, v)| v.as_array()).map(|a| a.iter().filter_map(point).collect()).unwrap_or_default();
        push(&mut out, &row, points, airports);
    }
    Ok(out)
}

/// Lista lotów w pliku JSON: sama tablica, tablica pod znaną nazwą albo pojedynczy lot.
fn list(v: &Value, depth: u8) -> Vec<&Value> {
    if let Some(a) = v.as_array() {
        return a.iter().collect();
    }
    let Some(o) = v.as_object() else { return Vec::new() };
    if depth < 3 {
        if let Some((_, inner)) = o.iter().find(|(k, x)| LISTS.contains(&norm(k).as_str()) && (x.is_array() || x.is_object())) {
            return list(inner, depth + 1);
        }
    }
    vec![v]
}

fn flatten(prefix: &str, v: &Value, row: &mut Row, depth: u8) {
    match v {
        Value::Object(o) if depth < 4 => {
            for (k, x) in o {
                flatten(&format!("{prefix}{}", norm(k)), x, row, depth + 1);
            }
        }
        Value::String(s) => {
            row.entry(prefix.to_string()).or_insert_with(|| s.trim().to_string());
        }
        Value::Number(n) => {
            row.entry(prefix.to_string()).or_insert_with(|| n.to_string());
        }
        _ => {}
    }
}

fn point(v: &Value) -> Option<TrackPoint> {
    let o = v.as_object()?;
    let get = |names: &[&str]| o.iter().find(|(k, _)| names.contains(&norm(k).as_str())).map(|(_, x)| x);
    let num = |names: &[&str]| get(names).and_then(|x| x.as_f64().or_else(|| x.as_str()?.trim().parse().ok()));
    let (lat, lon) = (num(&["lat", "latitude"])?, num(&["lon", "lng", "long", "longitude"])?);
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    let t = get(&["t", "time", "timestamp", "date", "datetime"]).and_then(|x| match x {
        Value::String(s) => moment(s).and_then(|m| m.at),
        Value::Number(n) => moment(&n.to_string()).and_then(|m| m.at),
        _ => None,
    });
    Some(TrackPoint {
        t: t.unwrap_or(0),
        lat,
        lon,
        alt_ft: num(&["alt", "altitude", "altft", "altitudeft", "altmsl", "elevation"]).unwrap_or(0.0).round() as i32,
        gs_kt: num(&["gs", "gskt", "groundspeed", "speed"]).unwrap_or(0.0).round() as i32,
        ..Default::default()
    })
}

fn first<'a>(row: &'a Row, names: &[&str]) -> Option<&'a str> {
    names.iter().filter_map(|n| row.get(*n)).map(|s| s.as_str()).find(|s| !s.is_empty() && !s.eq_ignore_ascii_case("null"))
}

fn number(s: &str) -> Option<f64> {
    let t: String = s.trim().replace(',', ".").chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    t.parse().ok().filter(|x: &f64| x.is_finite())
}

/// Chwila: z godziną, sama data albo sama godzina (ms od północy).
struct Moment {
    at: Option<i64>,
    date_only: bool,
    time_of_day: Option<i64>,
}

fn time_of_day(s: &str) -> Option<i64> {
    let up = s.trim().to_uppercase();
    let up = up.strip_suffix("UTC").or_else(|| up.strip_suffix("GMT")).unwrap_or(&up).trim_end_matches('Z').trim();
    let (body, pm, am) = match (up.strip_suffix("PM"), up.strip_suffix("AM")) {
        (Some(x), _) => (x.trim(), true, false),
        (_, Some(x)) => (x.trim(), false, true),
        _ => (up, false, false),
    };
    let p: Vec<&str> = body.split(':').collect();
    if p.len() < 2 || p.len() > 3 {
        return None;
    }
    let mut h: i64 = p[0].parse().ok()?;
    let m: i64 = p[1].parse().ok()?;
    let sec: f64 = p.get(2).map(|x| x.parse::<f64>()).transpose().ok()?.unwrap_or(0.0);
    if pm && h < 12 {
        h += 12;
    }
    if am && h == 12 {
        h = 0;
    }
    if !(0..24).contains(&h) || !(0..60).contains(&m) || !(0.0..61.0).contains(&sec) {
        return None;
    }
    Some(h * 3_600_000 + m * 60_000 + sec as i64 * 1000)
}

/// Godzina bez dwukropka: „1200”, „0935”, „935” (SimToolkitPro).
fn hhmm(s: &str) -> Option<i64> {
    if !(3..=4).contains(&s.len()) || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n: i64 = s.parse().ok()?;
    let (h, m) = (n / 100, n % 100);
    (h < 24 && m < 60).then_some(h * 3_600_000 + m * 60_000)
}

/// Data z angielską nazwą miesiąca („3 May 2024 10:15”, „May 3, 2024”): dzień (ms) i reszta z godziną.
fn named_month(s: &str) -> Option<(i64, String)> {
    const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    let words: Vec<&str> = s.split([' ', ',', '-', '/', '.']).filter(|w| !w.is_empty()).collect();
    let is_month = |w: &str| {
        let w = w.to_lowercase();
        if w.len() < 3 { None } else { MONTHS.iter().position(|m| m.starts_with(&w)) }
    };
    let month = words.iter().find_map(|w| is_month(w))? as i64 + 1;
    let time_at = words.iter().position(|w| w.contains(':')).unwrap_or(words.len());
    let nums: Vec<i64> = words[..time_at].iter().filter_map(|w| w.parse().ok()).collect();
    let [a, b] = nums[..] else { return None };
    let (y, d) = if a > 31 { (a, b) } else { (b, a) };
    Some((date(&format!("{d}/{month}/{}", if y < 100 { y + 2000 } else { y }))?, words[time_at..].join(" ")))
}

fn date(s: &str) -> Option<i64> {
    let p: Vec<i64> = s.split(['-', '/', '.']).map(|x| x.parse().ok()).collect::<Option<Vec<i64>>>()?;
    let [a, b, c] = p[..] else { return None };
    let (y, m, d) = if a > 31 {
        (a, b, c)
    } else if b > 12 {
        // miesiąc/dzień/rok (zapis amerykański rozpoznajemy po dniu > 12)
        (c, a, b)
    } else {
        (c, b, a)
    };
    let y = if y < 100 { y + 2000 } else { y };
    if !(1990..=2100).contains(&y) {
        return None;
    }
    chrono::NaiveDate::from_ymd_opt(y as i32, u32::try_from(m).ok()?, u32::try_from(d).ok()?)?.and_hms_opt(0, 0, 0).map(|x| x.and_utc().timestamp_millis())
}

fn moment(s: &str) -> Option<Moment> {
    let s = s.trim();
    let full = |at| Some(Moment { at: Some(at), date_only: false, time_of_day: None });
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.') && s.matches('.').count() <= 1 {
        let n: f64 = s.parse().ok()?;
        return match n as i64 {
            x if x >= 100_000_000_000 => full(x),
            x if x >= 600_000_000 => full(x * 1000),
            _ => hhmm(s).map(|t| Moment { at: None, date_only: false, time_of_day: Some(t) }),
        };
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(s) {
        return full(d.timestamp_millis());
    }
    if let Some(t) = time_of_day(s) {
        return Some(Moment { at: None, date_only: false, time_of_day: Some(t) });
    }
    let (day, t) = match named_month(s) {
        Some(x) => x,
        None => {
            // Przecinek po dacie: „03/05/2024, 10:15”
            let (d, t) = match s.find(['T', ' ']) {
                Some(i) => (&s[..i], s[i + 1..].trim()),
                None => (s, ""),
            };
            (date(d.trim_end_matches(','))?, t.to_string())
        }
    };
    match time_of_day(&t).or_else(|| hhmm(&t)) {
        Some(t) => full(day + t),
        None => Some(Moment { at: Some(day), date_only: true, time_of_day: None }),
    }
}

/// Czas z pierwszego pasującego pola. Godzina bez daty bierze datę z pól `dates` albo z `base`.
fn when(row: &Row, names: &[&str], dates: &[&str], base: Option<i64>) -> Option<i64> {
    let mut day: Option<i64> = None;
    for n in names {
        let Some(m) = first(row, &[*n]).and_then(moment) else { continue };
        if let Some(t) = m.time_of_day {
            let d = dates.iter().find_map(|n| first(row, &[*n]).and_then(moment).and_then(|x| x.at)).map(|x| x - x.rem_euclid(DAY_MS)).or(base.map(|b| b - b.rem_euclid(DAY_MS)));
            if let Some(d) = d {
                return Some(d + t);
            }
        } else if m.date_only {
            day = day.or(m.at);
        } else {
            return m.at;
        }
    }
    day
}

/// Czas trwania (ms): „1:35”, „1h 35m”, minuty albo ułamek godziny („1.6”).
fn duration(row: &Row) -> Option<i64> {
    if let Some(s) = first(row, SECONDS).and_then(number) {
        return Some((s * 1000.0) as i64);
    }
    let s = first(row, MINUTES)?.to_lowercase();
    if s.contains(':') {
        let p: Vec<i64> = s.split(':').map(|x| x.trim().parse().ok()).collect::<Option<Vec<_>>>()?;
        return Some((p[0] * 3600 + p.get(1).copied().unwrap_or(0) * 60 + p.get(2).copied().unwrap_or(0)) * 1000);
    }
    if let Some((h, m)) = s.split_once('h') {
        return Some(((number(h)? * 60.0 + number(m.trim()).unwrap_or(0.0)) * 60_000.0) as i64);
    }
    let n = number(&s)?;
    let hours = (s.contains('.') || s.contains(',')) && n < 24.0;
    Some((n * if hours { 3_600_000.0 } else { 60_000.0 }) as i64)
}

/// Identyfikator zależny tylko od lotu (kształt UUID): ten sam wpis zawsze dostaje ten sam.
pub fn stable_id(start: i64, from: &str, to: &str) -> String {
    let h: String = Sha1::digest(format!("{}|{from}|{to}", start / 60_000).as_bytes()).iter().take(16).map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// Kod lotniska z pola, w którym bywa też nazwa („EPWA - Warsaw Chopin”, „Warsaw (EPWA)”).
fn airport(s: &str, airports: &Airports) -> Option<(String, f64, f64)> {
    (airports.find)(s).or_else(|| s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| (3..=4).contains(&w.len()) && w.chars().all(|c| !c.is_ascii_lowercase())).find_map(|w| (airports.find)(w)))
}

fn push(out: &mut Decoded, row: &Row, track: Vec<TrackPoint>, airports: &Airports) {
    match flight(row, track, airports) {
        Some(f) => {
            if !out.flights.iter().any(|x| x.id == f.id) {
                out.flights.push(f);
            }
        }
        // Wiersz bez lotniska i bez daty to nie lot (podsumowanie, pusty wiersz)
        None if first(row, FROM).is_none() && first(row, TO).is_none() => {}
        None if when(row, START, DATE, None).is_none() => out.no_date += 1,
        None => out.no_airport += 1,
    }
}

fn flight(row: &Row, mut track: Vec<TrackPoint>, airports: &Airports) -> Option<FlightLog> {
    let start = when(row, START, DATE, None)?;
    let dur = duration(row).filter(|d| *d > 0 && *d < 2 * DAY_MS);
    let mut end = when(row, END, END_DATE, Some(start)).filter(|e| *e != start);
    if let Some(e) = end {
        if e < start {
            // Godziny bez daty: lądowanie po północy
            end = Some(e + DAY_MS).filter(|e| *e > start);
        }
    }
    let end = end.filter(|e| e - start < 2 * DAY_MS).or(dur.map(|d| start + d)).unwrap_or(start + 60_000).max(start + 60_000);

    let place = |names| first(row, names).map(|s| (s.to_string(), airport(s, airports)));
    let (from, to) = (place(FROM), place(TO));
    let from_pos = from.as_ref().and_then(|x| x.1.clone());
    let to_pos = to.as_ref().and_then(|x| x.1.clone());
    let code = |x: Option<(String, Option<(String, f64, f64)>)>| x.map(|(raw, a)| a.map(|a| a.0).unwrap_or_else(|| raw.to_uppercase()));
    let mut distance = first(row, DISTANCE).and_then(number).unwrap_or(0.0);

    if track.len() >= 2 {
        // Punkty bez czasu: równomiernie między startem a lądowaniem
        let timed = track.iter().all(|p| p.t > 0) && track.windows(2).all(|w| w[0].t <= w[1].t);
        if !timed {
            let n = (track.len() - 1) as i64;
            for (i, p) in track.iter_mut().enumerate() {
                p.t = start + (end - start) * i as i64 / n;
            }
        }
        if distance <= 0.0 {
            distance = track.windows(2).map(|w| distance_nm(w[0].lat, w[0].lon, w[1].lat, w[1].lon)).sum();
        }
    } else {
        // Bez toru: prosta między lotniskami
        let a = from_pos.as_ref().or(to_pos.as_ref())?;
        let b = to_pos.as_ref().unwrap_or(a);
        let straight = distance_nm(a.1, a.2, b.1, b.2);
        if distance <= 0.0 {
            distance = straight;
        }
        let gs = (distance / ((end - start) as f64 / 3_600_000.0)).round().clamp(0.0, 2000.0) as i32;
        track = vec![
            TrackPoint { t: start, lat: a.1, lon: a.2, gs_kt: gs, on_ground: Some(true), ..Default::default() },
            TrackPoint { t: end, lat: b.1, lon: b.2, gs_kt: gs, on_ground: Some(true), ..Default::default() },
        ];
    }
    let max_alt = first(row, ALTITUDE).and_then(number).map(|x| if x < 600.0 { x * 100.0 } else { x }).unwrap_or(0.0) as i32;
    let (from, to) = (code(from), code(to));
    Some(FlightLog {
        id: stable_id(start, from.as_deref().unwrap_or(""), to.as_deref().unwrap_or("")),
        start,
        end,
        aircraft: first(row, AIRCRAFT).map(|s| s.to_string()),
        from,
        to,
        max_alt_ft: max_alt.max(track.iter().map(|p| p.alt_ft).max().unwrap_or(0)),
        distance_nm: distance.round() as i32,
        track,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Result<Decoded, String> {
        let find = |s: &str| match s.trim() {
            "EPWA" => Some(("EPWA".to_string(), 52.1657, 20.9671)),
            "EPGD" => Some(("EPGD".to_string(), 54.3776, 18.4662)),
            _ => None,
        };
        let near = |_: f64, _: f64| Some("EPWA".to_string());
        decode(text.as_bytes(), &Airports { find: &find, near: &near })
    }

    #[test]
    fn csv_with_dates_and_minutes() {
        let d = run("Date,Origin ICAO,Destination ICAO,Aircraft,Duration,Distance\n2024-05-03 10:15,EPWA,EPGD,\"A320, Fenix\",55,170\n2024-05-04 10:00,ZZZZ,YYYY,A320,50,100\n").unwrap();
        assert_eq!((d.flights.len(), d.no_date, d.no_airport), (1, 0, 1));
        let f = &d.flights[0];
        assert_eq!((f.from.as_deref(), f.to.as_deref(), f.aircraft.as_deref()), (Some("EPWA"), Some("EPGD"), Some("A320, Fenix")));
        assert_eq!((f.start, f.duration_min(), f.distance_nm), (1_714_731_300_000, 55, 170));
        assert_eq!(f.track.len(), 2);
    }

    #[test]
    fn csv_with_separate_hours_over_midnight() {
        let d = run("date;departure;arrival;departure_time;arrival_time\n03.05.2024;EPWA - Warsaw;EPGD;23:30;00:25\n").unwrap();
        let f = &d.flights[0];
        assert_eq!(f.start, 1_714_779_000_000);
        assert_eq!(f.duration_min(), 55);
        assert_eq!(f.from.as_deref(), Some("EPWA"));
        assert!((140..=170).contains(&f.distance_nm), "{}", f.distance_nm);
    }

    /// Nagłówek i zapis dat z prawdziwego eksportu SimToolkitPro („My Logbook” → „Export CSV”).
    #[test]
    fn simtoolkitpro_csv() {
        let d = run("DepartureICAO,ArrivalICAO,AircraftReg,AirframeICAO,Callsign,FlightNo,Network,DepDate (DD/MM/YY),DepTime (HHMM),ArrDate (DD/MM/YY),ArrTime (HHMM)\n\
            EPWA,EPGD,SP-ABC,A320,LOT1,LO1,,03/05/2024,1015,03/05/2024,1110\n\
            EPGD,EPWA,SP-ABC,A320,LOT2,LO2,VATSIM,03/05/24,2330,04/05/24,0025\n\
            EPGD,EPWA,SP-ABC,A320,LOT3,LO3,,,,,\n")
        .unwrap();
        assert_eq!((d.flights.len(), d.no_date, d.no_airport), (2, 1, 0));
        let (a, b) = (&d.flights[0], &d.flights[1]);
        assert_eq!((a.start, a.duration_min(), a.aircraft.as_deref()), (1_714_731_300_000, 55, Some("A320")));
        assert_eq!((a.from.as_deref(), a.to.as_deref()), (Some("EPWA"), Some("EPGD")));
        assert_eq!((b.start, b.duration_min()), (1_714_779_000_000, 55));
    }

    #[test]
    fn date_formats() {
        for s in ["2024-05-03T10:15:00Z", "03/05/2024, 10:15", "03/05/2024 1015", "3 May 2024 10:15", "May 3, 2024 10:15 AM", "03-May-24 10:15 UTC", "2024-05-03 10:15:00 UTC"] {
            assert_eq!(moment(s).and_then(|m| m.at), Some(1_714_731_300_000), "{s}");
        }
        assert!(moment("2561").is_none() && moment("12").is_none());
        assert_eq!(moment("0935").and_then(|m| m.time_of_day), Some(34_500_000));
    }

    #[test]
    fn json_nested_with_track() {
        let d = run(r#"{"data":{"flights":[{"origin":{"icao":"EPWA"},"destination":{"icao":"EPGD"},"aircraft":{"name":"A320"},"departureTime":"2024-05-03T10:15:00Z","arrivalTime":1714734600,
            "track":[{"lat":52.1,"lon":20.9,"alt":300},{"lat":53.0,"lon":19.5,"alt":24000},{"lat":54.3,"lon":18.4,"alt":500}]}]}}"#)
        .unwrap();
        let f = &d.flights[0];
        assert_eq!((f.duration_min(), f.max_alt_ft, f.track.len()), (55, 24_000, 3));
        assert!(f.start < f.track[1].t && f.track[1].t < f.end);
        assert_eq!(f.aircraft.as_deref(), Some("A320"));
    }

    #[test]
    fn same_flight_same_id() {
        let csv = "date,from,to,duration\n2024-05-03 10:15,EPWA,EPGD,1:10\n2024-05-03 10:15,EPWA,EPGD,1:10\n";
        let (a, b) = (run(csv).unwrap(), run(csv).unwrap());
        assert_eq!(a.flights.len(), 1);
        assert_eq!(a.flights[0].id, b.flights[0].id);
        assert_eq!(a.flights[0].id, "e186aca9-39da-3afa-7ec2-c37488cbbaef");
        assert_eq!(a.flights[0].duration_min(), 70);
    }

    #[test]
    fn rejects_other_files() {
        assert!(run("").is_err());
        assert!(run("ala,ma,kota\n1,2,3\n").is_err());
        assert!(run("{\"a\":1}").is_err());
    }

    #[test]
    fn zipped() {
        use std::io::Write;
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        z.start_file("logbook.csv", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"date,from,to\n2024-05-03,EPWA,EPGD\n").unwrap();
        z.start_file("settings.json", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"{\"theme\":\"dark\"}").unwrap();
        let bytes = z.finish().unwrap().into_inner();
        let find = |s: &str| Some((s.to_string(), 52.0, 21.0));
        let near = |_: f64, _: f64| None;
        assert_eq!(decode(&bytes, &Airports { find: &find, near: &near }).unwrap().flights.len(), 1);
    }
}
