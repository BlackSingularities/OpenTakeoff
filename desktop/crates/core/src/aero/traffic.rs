//! Ruch w sieciach VATSIM i IVAO z ich publicznych danych (bez klucza i konta): samoloty, kontrolerzy
//! z częstotliwościami i ATIS. Nazwisk i numerów użytkowników nie czytamy.

use std::time::Duration;

use serde::{Deserialize, Deserializer};

const VATSIM: &str = "https://data.vatsim.net/v3/vatsim-data.json";
const IVAO: &str = "https://api.ivao.aero/v2/tracker/whazzup";
/// Częstotliwość zastępcza VATSIM: stanowisko zalogowane, ale nieobsługiwane.
const NO_FREQ: f64 = 199.998;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Network {
    Vatsim,
    Ivao,
}

impl Network {
    pub fn name(self) -> &'static str {
        match self {
            Network::Vatsim => "VATSIM",
            Network::Ivao => "IVAO",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pilot {
    pub network: Network,
    pub callsign: String,
    pub lat: f64,
    pub lon: f64,
    pub alt_ft: i32,
    pub gs_kt: i32,
    pub hdg: f64,
    pub aircraft: String,
    pub dep: String,
    pub arr: String,
}

/// Stanowisko kontroli albo ATIS (`position` = „ATIS”).
#[derive(Clone, Debug, PartialEq)]
pub struct Station {
    pub network: Network,
    pub callsign: String,
    /// Człon znaku przed pierwszym „_”: kod lotniska albo sektora.
    pub place: String,
    /// DEL, GND, TWR, APP, DEP, CTR, FSS, ATIS…
    pub position: String,
    pub freq_mhz: f64,
    /// Litera bieżącego ATIS, gdy jest.
    pub atis_code: String,
    pub atis: String,
}

impl Station {
    /// Możliwe kody lotniska: „EPWA_TWR” → EPWA; w USA „LAX_TWR” → KLAX.
    pub fn airport_idents(&self) -> Vec<String> {
        match self.place.len() {
            4 => vec![self.place.clone()],
            3 => vec![format!("K{}", self.place)],
            _ => Vec::new(),
        }
    }

    /// Stanowisko lotniskowe – da się je pokazać przy lotnisku. Sektory (CTR, FSS) obejmują całe obszary.
    pub fn at_airport(&self) -> bool {
        matches!(self.position.as_str(), "DEL" | "GND" | "TWR" | "APP" | "DEP" | "ATIS")
    }

    /// Kolejność na liście: od ATIS i zgody na lot do zbliżania.
    pub fn order(&self) -> u8 {
        ["ATIS", "DEL", "GND", "TWR", "DEP", "APP"].iter().position(|p| *p == self.position).unwrap_or(9) as u8
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Traffic {
    pub pilots: Vec<Pilot>,
    pub stations: Vec<Station>,
}

/// `null` i brak pola znaczą to samo: wartość domyślna.
fn or_default<'de, D: Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<T, D::Error> {
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

fn station(network: Network, callsign: &str, freq_mhz: f64, atis: &[String], atis_code: &str) -> Option<Station> {
    let callsign = callsign.trim().to_uppercase();
    let (place, position) = (callsign.split('_').next()?.to_string(), callsign.rsplit('_').next()?.to_string());
    if place == callsign || position == "OBS" || position == "SUP" || !(100.0..NO_FREQ - 0.0005).contains(&freq_mhz) {
        return None;
    }
    Some(Station { network, place, position, freq_mhz, atis_code: atis_code.to_string(), atis: atis.join(" ").trim().to_string(), callsign })
}

fn valid(lat: f64, lon: f64) -> bool {
    (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) && (lat != 0.0 || lon != 0.0)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct VPlan {
    #[serde(deserialize_with = "or_default")]
    aircraft_short: String,
    #[serde(deserialize_with = "or_default")]
    departure: String,
    #[serde(deserialize_with = "or_default")]
    arrival: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct VPilot {
    #[serde(deserialize_with = "or_default")]
    callsign: String,
    #[serde(deserialize_with = "or_default")]
    latitude: f64,
    #[serde(deserialize_with = "or_default")]
    longitude: f64,
    #[serde(deserialize_with = "or_default")]
    altitude: f64,
    #[serde(deserialize_with = "or_default")]
    groundspeed: f64,
    #[serde(deserialize_with = "or_default")]
    heading: f64,
    #[serde(deserialize_with = "or_default")]
    flight_plan: VPlan,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct VStation {
    #[serde(deserialize_with = "or_default")]
    callsign: String,
    #[serde(deserialize_with = "or_default")]
    frequency: String,
    /// 0 – obserwator.
    facility: Option<i64>,
    #[serde(deserialize_with = "or_default")]
    atis_code: String,
    #[serde(deserialize_with = "or_default")]
    text_atis: Vec<String>,
}

#[derive(Deserialize)]
struct VFile {
    pilots: Vec<VPilot>,
    #[serde(default)]
    controllers: Vec<VStation>,
    #[serde(default)]
    atis: Vec<VStation>,
}

pub fn parse_vatsim(text: &str) -> Result<Traffic, String> {
    let f: VFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let pilots = f
        .pilots
        .into_iter()
        .filter(|p| valid(p.latitude, p.longitude))
        .map(|p| Pilot {
            network: Network::Vatsim,
            callsign: p.callsign,
            lat: p.latitude,
            lon: p.longitude,
            alt_ft: p.altitude as i32,
            gs_kt: p.groundspeed as i32,
            hdg: p.heading,
            aircraft: p.flight_plan.aircraft_short,
            dep: p.flight_plan.departure,
            arr: p.flight_plan.arrival,
        })
        .collect();
    let freq = |s: &VStation| s.frequency.trim().parse().unwrap_or(0.0);
    // Opis kontrolera (`text_atis`) to jego wizytówka, nie ATIS – czytamy tylko z listy `atis`.
    let mut stations: Vec<Station> = f.controllers.iter().filter(|c| c.facility != Some(0)).filter_map(|c| station(Network::Vatsim, &c.callsign, freq(c), &[], "")).collect();
    stations.extend(f.atis.iter().filter_map(|a| station(Network::Vatsim, &a.callsign, freq(a), &a.text_atis, &a.atis_code)));
    Ok(Traffic { pilots, stations })
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct IPlan {
    #[serde(deserialize_with = "or_default")]
    aircraft_id: String,
    #[serde(deserialize_with = "or_default")]
    departure_id: String,
    #[serde(deserialize_with = "or_default")]
    arrival_id: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ITrack {
    #[serde(deserialize_with = "or_default")]
    latitude: f64,
    #[serde(deserialize_with = "or_default")]
    longitude: f64,
    #[serde(deserialize_with = "or_default")]
    altitude: f64,
    #[serde(deserialize_with = "or_default")]
    ground_speed: f64,
    #[serde(deserialize_with = "or_default")]
    heading: f64,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct IPilot {
    #[serde(deserialize_with = "or_default")]
    callsign: String,
    #[serde(deserialize_with = "or_default")]
    flight_plan: IPlan,
    last_track: Option<ITrack>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ISession {
    #[serde(deserialize_with = "or_default")]
    frequency: f64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct IAtis {
    #[serde(deserialize_with = "or_default")]
    lines: Vec<String>,
    #[serde(deserialize_with = "or_default")]
    revision: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct IAtc {
    #[serde(deserialize_with = "or_default")]
    callsign: String,
    #[serde(deserialize_with = "or_default")]
    atc_session: ISession,
    #[serde(deserialize_with = "or_default")]
    atis: IAtis,
}

#[derive(Deserialize)]
struct IClients {
    pilots: Vec<IPilot>,
    #[serde(default)]
    atcs: Vec<IAtc>,
}

#[derive(Deserialize)]
struct IFile {
    clients: IClients,
}

pub fn parse_ivao(text: &str) -> Result<Traffic, String> {
    let f: IFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let pilots = f
        .clients
        .pilots
        .into_iter()
        .filter_map(|p| {
            let t = p.last_track.filter(|t| valid(t.latitude, t.longitude))?;
            Some(Pilot {
                network: Network::Ivao,
                callsign: p.callsign,
                lat: t.latitude,
                lon: t.longitude,
                alt_ft: t.altitude as i32,
                gs_kt: t.ground_speed as i32,
                hdg: t.heading,
                aircraft: p.flight_plan.aircraft_id,
                dep: p.flight_plan.departure_id,
                arr: p.flight_plan.arrival_id,
            })
        })
        .collect();
    // W IVAO ATIS należy do stanowiska kontroli, nie jest osobną stacją.
    let stations = f.clients.atcs.iter().filter_map(|a| station(Network::Ivao, &a.callsign, a.atc_session.frequency, &a.atis.lines, &a.atis.revision)).collect();
    Ok(Traffic { pilots, stations })
}

fn get(url: &str) -> Result<String, String> {
    ureq::get(url)
        .set("User-Agent", "OpenTakeoff-Windows")
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| e.to_string())?
        .into_string()
        .map_err(|e| e.to_string())
}

/// Obie sieci naraz. Awaria jednej nie ukrywa drugiej: błąd tylko wtedy, gdy nie odpowiada żadna.
pub fn fetch() -> Result<Traffic, String> {
    let ivao = std::thread::spawn(|| get(IVAO).and_then(|t| parse_ivao(&t)));
    let vatsim = get(VATSIM).and_then(|t| parse_vatsim(&t));
    let ivao = ivao.join().unwrap_or_else(|_| Err("IVAO".into()));
    for (n, r) in [("VATSIM", &vatsim), ("IVAO", &ivao)] {
        if let Err(e) = r {
            crate::log::warn(&format!("ruch {n}: {e}"));
        }
    }
    match (vatsim, ivao) {
        (Ok(mut a), Ok(b)) => {
            a.pilots.extend(b.pilots);
            a.stations.extend(b.stations);
            Ok(a)
        }
        (Ok(a), Err(_)) | (Err(_), Ok(a)) => Ok(a),
        (Err(e), Err(_)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vatsim_feed() {
        let t = parse_vatsim(
            r#"{"general":{"version":3},
            "pilots":[
              {"cid":1,"name":"X","callsign":"LOT3EK","latitude":52.1,"longitude":20.9,"altitude":3500,"groundspeed":180,"heading":330,"transponder":"1000",
               "flight_plan":{"aircraft_short":"B738","departure":"EPKK","arrival":"EPWA","route":"DCT"}},
              {"callsign":"SPABC","latitude":50.0,"longitude":19.0,"altitude":1200,"groundspeed":90,"heading":10,"flight_plan":null},
              {"callsign":"NOPOS","latitude":0,"longitude":0,"altitude":0,"groundspeed":0,"heading":0}],
            "controllers":[
              {"callsign":"EPWA_TWR","frequency":"118.305","facility":4,"text_atis":["Witam","discord"]},
              {"callsign":"LAX_1_GND","frequency":"121.750","facility":3,"text_atis":null},
              {"callsign":"EPWW_CTR","frequency":"125.450","facility":6,"text_atis":null},
              {"callsign":"XX_OBS","frequency":"199.998","facility":0,"text_atis":null},
              {"callsign":"EPKK_APP","frequency":"199.998","facility":5,"text_atis":null}],
            "atis":[{"callsign":"EPWA_ATIS","frequency":"120.455","facility":4,"atis_code":"K","text_atis":["EPWA INFO K","RWY 33"]}]}"#,
        )
        .unwrap();
        assert_eq!(t.pilots.len(), 2);
        assert_eq!((t.pilots[0].aircraft.as_str(), t.pilots[0].dep.as_str(), t.pilots[0].arr.as_str()), ("B738", "EPKK", "EPWA"));
        assert_eq!(t.pilots[1].aircraft, "");
        let calls: Vec<&str> = t.stations.iter().map(|s| s.callsign.as_str()).collect();
        assert_eq!(calls, ["EPWA_TWR", "LAX_1_GND", "EPWW_CTR", "EPWA_ATIS"]);
        assert_eq!(t.stations[0].atis, "", "wizytówka kontrolera to nie ATIS");
        assert_eq!((t.stations[1].position.as_str(), t.stations[1].airport_idents()), ("GND", vec!["KLAX".to_string()]));
        assert!(!t.stations[2].at_airport());
        assert_eq!((t.stations[3].atis_code.as_str(), t.stations[3].atis.as_str()), ("K", "EPWA INFO K RWY 33"));
    }

    #[test]
    fn ivao_feed() {
        let t = parse_ivao(
            r#"{"updatedAt":"2026-12-30T04:00:00Z","clients":{
            "pilots":[
              {"id":1,"callsign":"RYR1","flightPlan":{"aircraftId":"B738","departureId":"EPMO","arrivalId":null},
               "lastTrack":{"latitude":52.5,"longitude":20.6,"altitude":12000,"groundSpeed":310,"heading":200,"onGround":false}},
              {"id":2,"callsign":"NOTRACK","flightPlan":null,"lastTrack":null}],
            "atcs":[{"callsign":"EPKK_TWR","atcSession":{"frequency":123.25,"position":"TWR"},"atis":{"lines":["Balice","info B"],"revision":"B"}},
                    {"callsign":"EPGD_TWR","atcSession":{"frequency":118.1,"position":"TWR"},"atis":null}]}}"#,
        )
        .unwrap();
        assert_eq!(t.pilots.len(), 1);
        assert_eq!((t.pilots[0].gs_kt, t.pilots[0].arr.as_str()), (310, ""));
        assert_eq!(t.stations.len(), 2);
        assert_eq!((t.stations[0].atis_code.as_str(), t.stations[0].atis.as_str()), ("B", "Balice info B"));
    }

    #[test]
    fn broken_feed_is_an_error() {
        assert!(parse_vatsim("<html>").is_err());
        assert!(parse_ivao("{}").is_err());
    }
}
