//! Profile samolotów z własną logiką (FlyByWire, Fenix, PMDG, iniBuilds…). Takie samoloty nie trzymają
//! nastaw i trybów autopilota w zwykłych SimVarach, tylko w zmiennych lokalnych (L:Vars), a przyciski mają
//! własne zdarzenia. Profil mówi, skąd czytać wartości i co wykonać zamiast standardowej komendy.
//!
//! Nazwy zmiennych i zdarzeń: dokumentacja FlyByWire oraz publiczna baza HubHop (MobiFlight).
//! Czego profil nie opisuje, działa standardowo. Gdy zmienne nie odpowiadają (`Addon::apply` zwraca
//! false – np. inny dodatek o podobnej nazwie), cały profil jest pomijany.

use opentakeoff_core::proto::FlightState;

/// Pole stanu lotu, które profil może nadpisać.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F {
    Ap,
    Fd,
    Athr,
    Hdg,
    Alt,
    Vs,
    Spd,
    MHdg,
    MNav,
    MApr,
    MLoc,
    MAlt,
    MVs,
    MFlc,
    FlapsIndex,
    Spoilers,
    SpoilersArmed,
    Beacon,
    Strobe,
    NavLight,
    Landing,
    Taxi,
    Wing,
    N1(usize),
    N2(usize),
    Egt(usize),
    Ff(usize),
}

impl F {
    /// Wartość liczbowa (reszta to włączone/wyłączone).
    fn numeric(self) -> bool {
        matches!(self, F::Hdg | F::Alt | F::Vs | F::Spd | F::FlapsIndex | F::Spoilers | F::N1(_) | F::N2(_) | F::Egt(_) | F::Ff(_))
    }
}

/// Odczyt: pole, zmienna (L: albo „A:…” = SimVar w stopach), mnożnik, przedział wartości „włączone”.
/// Kilka odczytów tego samego pola: liczby się sumują (cyfry okienka), stany łączą przez „lub”.
pub struct Read(pub F, pub &'static str, pub f64, pub f64, pub f64);

const BIG: f64 = 1e12;

const fn n(f: F, v: &'static str) -> Read {
    Read(f, v, 1.0, 0.0, BIG)
}
const fn digit(f: F, v: &'static str, k: f64) -> Read {
    Read(f, v, k, 0.0, BIG)
}
/// Lampka: włączona, gdy wartość > 0.
const fn lit(f: F, v: &'static str) -> Read {
    Read(f, v, 1.0, 0.01, BIG)
}
const fn rng(f: F, v: &'static str, lo: f64, hi: f64) -> Read {
    Read(f, v, 1.0, lo, hi)
}

#[derive(Clone, Copy, Debug)]
pub enum Act {
    /// Zdarzenie SimConnect ze stałą.
    K(&'static str, u32),
    /// Zdarzenie SimConnect z wartością komendy.
    KVal(&'static str),
    /// Zapis L:Var.
    Set(&'static str, f64),
    /// Zapis wartości komendy do L:Var.
    SetVal(&'static str),
    /// Przycisk: pierwsza wartość, a po chwili druga (wciśnięty → puszczony).
    Press(&'static str, f64, f64),
    /// Licznik wciśnięć (Fenix): +1 przy wciśnięciu i +1 przy puszczeniu.
    Count(&'static str),
    /// Dodanie do L:Var (pokrętła z licznikiem obrotu).
    Add(&'static str, f64),
    /// Przełącznik między dwiema wartościami.
    Toggle(&'static str, f64, f64),
    /// Przerwa (ms).
    Wait(u64),
}

use Act::*;

/// Pokrętło bez możliwości wpisania wartości: obracamy, aż okienko pokaże zadaną.
pub struct Dial {
    pub f: F,
    pub inc: Act,
    pub dec: Act,
    /// Jeden ząbek pokrętła w jednostkach nastawy.
    pub unit: f64,
    /// Najwięcej ząbków naraz.
    pub burst: u32,
    /// Wykonywane raz, przed obracaniem.
    pub prep: &'static [Act],
}

const fn dial(f: F, inc: Act, dec: Act, unit: f64, burst: u32) -> Dial {
    Dial { f, inc, dec, unit, burst, prep: &[] }
}

pub struct Addon {
    pub name: &'static str,
    /// Wystarczy jedna grupa; w grupie muszą wystąpić wszystkie fragmenty (małe litery).
    pub matches: &'static [&'static [&'static str]],
    pub reads: &'static [Read],
    pub acts: &'static [(&'static str, &'static [Act])],
    pub dials: &'static [Dial],
}

impl Addon {
    /// Wszystkie zdarzenia SimConnect profilu (do przypisania po połączeniu).
    pub fn events(&self) -> Vec<&'static str> {
        let acts = self.acts.iter().flat_map(|(_, a)| a.iter()).chain(self.dials.iter().flat_map(|d| d.prep.iter().chain([&d.inc, &d.dec])));
        acts.filter_map(|a| match *a {
            K(e, _) | KVal(e) => Some(e),
            _ => None,
        })
        .collect()
    }

    /// Pokrętło nastawy, jeśli profil je opisuje.
    pub fn dial(&self, f: F) -> Option<&'static Dial> {
        self.dials.iter().find(|d| d.f == f)
    }

    pub fn acts(&self, cmd: &str) -> Option<&'static [Act]> {
        self.acts.iter().find(|(c, _)| *c == cmd).map(|(_, a)| *a)
    }

    /// Wszystkie zmienne do subskrypcji (odczyty oraz liczniki, do których się dodaje).
    pub fn variables(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = Vec::new();
        let mut push = |v: &'static str| {
            if !out.contains(&v) {
                out.push(v);
            }
        };
        self.reads.iter().for_each(|r| push(r.1));
        let acts = self.acts.iter().flat_map(|(_, a)| a.iter()).chain(self.dials.iter().flat_map(|d| [&d.inc, &d.dec]));
        for a in acts {
            if let Count(v) | Add(v, _) | Toggle(v, _, _) = *a {
                push(v);
            }
        }
        out
    }

    /// Nadpisuje stan wartościami z samolotu. `get` zwraca wartość zmiennej (None – jeszcze nie przyszła).
    pub fn apply(&self, get: impl Fn(&str) -> Option<f64>, s: &mut FlightState) -> bool {
        // Okienko wysokości nigdy nie pokazuje zera: zero = samolot nie zna tych zmiennych
        if self.reads.iter().any(|r| r.0 == F::Alt) && self.number(F::Alt, &get).is_none_or(|v| v < 1.0) {
            return false;
        }
        let mut done: Vec<F> = Vec::new();
        for r in self.reads {
            if done.contains(&r.0) {
                continue;
            }
            done.push(r.0);
            if r.0.numeric() {
                if let Some(v) = self.number(r.0, &get) {
                    set_number(s, r.0, v);
                }
            } else {
                let mut known = false;
                let mut on = false;
                for x in self.reads.iter().filter(|x| x.0 == r.0) {
                    if let Some(v) = get(x.1) {
                        known = true;
                        on |= v >= x.3 && v <= x.4;
                    }
                }
                if known {
                    set_flag(s, r.0, on);
                }
            }
        }
        true
    }

    fn number(&self, f: F, get: &impl Fn(&str) -> Option<f64>) -> Option<f64> {
        let mut sum = 0.0;
        let mut any = false;
        for r in self.reads.iter().filter(|r| r.0 == f) {
            let v = get(r.1)?;
            if !v.is_finite() {
                return None;
            }
            // −1 i podobne = kreski w okienku (prędkość pionowa może być ujemna naprawdę)
            if v < 0.0 && f != F::Vs {
                continue;
            }
            any = true;
            sum += v * r.2;
        }
        any.then_some(sum)
    }
}

fn set_number(s: &mut FlightState, f: F, v: f64) {
    let ap = &mut s.autopilot;
    match f {
        F::Hdg if v <= 360.0 => ap.hdg_deg = v.round(),
        F::Alt if v <= 60_000.0 => ap.alt_ft = v.round(),
        F::Vs if v.abs() <= 10_000.0 => ap.vs_fpm = v.round(),
        // Poniżej 10 to liczba Macha – protokół ma węzły, zostaje wartość symulatora
        F::Spd if (10.0..=500.0).contains(&v) => ap.spd_kt = v.round(),
        F::FlapsIndex => s.controls.flaps_index = v.round() as i32,
        F::Spoilers => s.controls.spoilers_pct = v.round(),
        F::N1(i) | F::N2(i) | F::Egt(i) | F::Ff(i) if v > 0.0 => {
            if let Some(e) = s.engines.get_mut(i) {
                match f {
                    F::N1(_) => e.n1_pct = (v * 10.0).round() / 10.0,
                    F::N2(_) => e.n2_pct = (v * 10.0).round() / 10.0,
                    F::Egt(_) => e.egt_c = v.round(),
                    _ => e.fuel_flow_kg_h = v.round(),
                }
            }
        }
        _ => {}
    }
}

fn set_flag(s: &mut FlightState, f: F, on: bool) {
    let ap = &mut s.autopilot;
    let m = &mut ap.modes;
    match f {
        F::Ap => ap.master = on,
        F::Fd => ap.fd = on,
        F::Athr => ap.athr = on,
        F::MHdg => m.hdg = on,
        F::MNav => m.nav = on,
        F::MApr => m.apr = on,
        F::MLoc => m.loc = on,
        F::MAlt => m.alt = on,
        F::MVs => m.vs = on,
        F::MFlc => m.flc = on,
        F::SpoilersArmed => s.controls.spoilers_armed = on,
        F::Beacon => s.lights.beacon = on,
        F::Strobe => s.lights.strobe = on,
        F::NavLight => s.lights.nav = on,
        F::Landing => s.lights.landing = on,
        F::Taxi => s.lights.taxi = on,
        F::Wing => s.lights.wing = on,
        _ => {}
    }
}

/// Komenda nastawy: (pole, 0 = wpisanie wartości, ±1 = jeden ząbek).
pub fn dial_command(cmd: &str) -> Option<(F, i32)> {
    Some(match cmd {
        "HEADING_BUG_SET" => (F::Hdg, 0),
        "HEADING_BUG_INC" => (F::Hdg, 1),
        "HEADING_BUG_DEC" => (F::Hdg, -1),
        "AP_ALT_VAR_SET_ENGLISH" => (F::Alt, 0),
        "AP_ALT_VAR_INC" => (F::Alt, 1),
        "AP_ALT_VAR_DEC" => (F::Alt, -1),
        "AP_VS_VAR_SET_ENGLISH" => (F::Vs, 0),
        "AP_VS_VAR_INC" => (F::Vs, 1),
        "AP_VS_VAR_DEC" => (F::Vs, -1),
        "AP_SPD_VAR_SET" => (F::Spd, 0),
        "AP_SPD_VAR_INC" => (F::Spd, 1),
        "AP_SPD_VAR_DEC" => (F::Spd, -1),
        _ => return None,
    })
}

/// Różnica do zadanej wartości (kurs – krótszą drogą).
pub fn diff(f: F, target: f64, now: f64) -> f64 {
    if f == F::Hdg {
        (target - now + 540.0).rem_euclid(360.0) - 180.0
    } else {
        target - now
    }
}

/// Profil dla samolotu z nazwy i ścieżki (wielkość liter bez znaczenia).
pub fn detect(text: &str) -> Option<&'static Addon> {
    let t = text.to_lowercase();
    ADDONS.iter().find(|a| a.matches.iter().any(|g| g.iter().all(|w| t.contains(w))))
}

// ---------- FlyByWire i pochodne ----------

const FBW_ACTS: &[(&str, &[Act])] = &[
    ("AP_MASTER", &[K("A32NX.FCU_AP_1_PUSH", 0)]),
    ("AUTOPILOT_OFF", &[K("A32NX.FCU_AP_DISCONNECT_PUSH", 0)]),
    ("AUTO_THROTTLE_ARM", &[K("A32NX.FCU_ATHR_PUSH", 0)]),
    ("TOGGLE_FLIGHT_DIRECTOR", &[K("A32NX.FCU_EFIS_L_FD_PUSH", 0), K("A32NX.FCU_EFIS_R_FD_PUSH", 0)]),
    ("AP_HDG_HOLD", &[K("A32NX.FCU_HDG_PULL", 0)]),
    ("AP_NAV1_HOLD", &[K("A32NX.FCU_HDG_PUSH", 0)]),
    ("AP_LOC_HOLD", &[K("A32NX.FCU_LOC_PUSH", 0)]),
    ("AP_APR_HOLD", &[K("A32NX.FCU_APPR_PUSH", 0)]),
    ("AP_ALT_HOLD", &[K("A32NX.FCU_VS_PUSH", 0)]),
    ("AP_VS_HOLD", &[K("A32NX.FCU_VS_PULL", 0)]),
    ("FLIGHT_LEVEL_CHANGE", &[K("A32NX.FCU_ALT_PULL", 0)]),
    ("AP_PANEL_SPEED_HOLD", &[K("A32NX.FCU_SPD_PULL", 0)]),
    ("AP_AIRSPEED_HOLD", &[K("A32NX.FCU_SPD_PULL", 0)]),
    ("AP_PANEL_MACH_HOLD", &[K("A32NX.FCU_SPD_MACH_TOGGLE_PUSH", 0)]),
    ("HEADING_BUG_SET", &[KVal("A32NX.FCU_HDG_SET")]),
    ("HEADING_BUG_INC", &[K("A32NX.FCU_HDG_INC", 0)]),
    ("HEADING_BUG_DEC", &[K("A32NX.FCU_HDG_DEC", 0)]),
    ("AP_ALT_VAR_SET_ENGLISH", &[KVal("A32NX.FCU_ALT_SET")]),
    ("AP_ALT_VAR_INC", &[K("A32NX.FCU_ALT_INC", 0)]),
    ("AP_ALT_VAR_DEC", &[K("A32NX.FCU_ALT_DEC", 0)]),
    ("AP_VS_VAR_SET_ENGLISH", &[KVal("A32NX.FCU_VS_SET")]),
    ("AP_VS_VAR_INC", &[K("A32NX.FCU_VS_INC", 0)]),
    ("AP_VS_VAR_DEC", &[K("A32NX.FCU_VS_DEC", 0)]),
    ("AP_SPD_VAR_SET", &[KVal("A32NX.FCU_SPD_SET")]),
    ("AP_SPD_VAR_INC", &[K("A32NX.FCU_SPD_INC", 0)]),
    ("AP_SPD_VAR_DEC", &[K("A32NX.FCU_SPD_DEC", 0)]),
];

// Tryby FMA: boczny 10/11 HDG/TRK, 20 NAV, 30+ LOC; pionowy 10/11 ALT, 12/13 OP CLB/DES, 14/15 VS/FPA, 30+ GS
macro_rules! fbw_reads {
    ($($extra:expr),* $(,)?) => {
        &[
            lit(F::Ap, "A32NX_AUTOPILOT_1_ACTIVE"),
            lit(F::Ap, "A32NX_AUTOPILOT_2_ACTIVE"),
            lit(F::Athr, "A32NX_AUTOTHRUST_STATUS"),
            rng(F::MHdg, "A32NX_FMA_LATERAL_MODE", 9.5, 11.5),
            rng(F::MNav, "A32NX_FMA_LATERAL_MODE", 19.5, 20.5),
            rng(F::MLoc, "A32NX_FMA_LATERAL_MODE", 29.5, 31.5),
            rng(F::MAlt, "A32NX_FMA_VERTICAL_MODE", 9.5, 11.5),
            rng(F::MAlt, "A32NX_FMA_VERTICAL_MODE", 19.5, 21.5),
            rng(F::MFlc, "A32NX_FMA_VERTICAL_MODE", 11.5, 13.5),
            rng(F::MVs, "A32NX_FMA_VERTICAL_MODE", 13.5, 15.5),
            lit(F::MApr, "A32NX_FCU_APPR_MODE_ACTIVE"),
            n(F::FlapsIndex, "A32NX_FLAPS_HANDLE_INDEX"),
            Read(F::Spoilers, "A32NX_SPOILERS_HANDLE_POSITION", 100.0, 0.0, BIG),
            lit(F::SpoilersArmed, "A32NX_SPOILERS_ARMED"),
            n(F::N1(0), "A32NX_ENGINE_N1:1"),
            n(F::N1(1), "A32NX_ENGINE_N1:2"),
            n(F::N2(0), "A32NX_ENGINE_N2:1"),
            n(F::N2(1), "A32NX_ENGINE_N2:2"),
            n(F::Egt(0), "A32NX_ENGINE_EGT:1"),
            n(F::Egt(1), "A32NX_ENGINE_EGT:2"),
            n(F::Ff(0), "A32NX_ENGINE_FF:1"),
            n(F::Ff(1), "A32NX_ENGINE_FF:2"),
            $($extra),*
        ]
    };
}

// ---------- iniBuilds ----------

const INI_DIALS: &[Dial] = &[
    dial(F::Hdg, Set("INI_HEADING_DIAL_UP_COMMAND", 1.0), Set("INI_HEADING_DIAL_DN_COMMAND", 1.0), 1.0, 1),
    dial(F::Alt, Set("INI_ALTITUDE_DIAL_UP_COMMAND", 1.0), Set("INI_ALTITUDE_DIAL_DN_COMMAND", 1.0), 100.0, 1),
    dial(F::Vs, Set("INI_VVI_DIAL_UP_COMMAND", 1.0), Set("INI_VVI_DIAL_DN_COMMAND", 1.0), 100.0, 1),
    dial(F::Spd, Set("INI_AIRSPEED_DIAL_UP_COMMAND", 1.0), Set("INI_AIRSPEED_DIAL_DN_COMMAND", 1.0), 1.0, 1),
];

// ---------- PMDG: zdarzenia przez ROTOR_BRAKE (numer przełącznika × 100 + 01 klik, 07/08 kółko) ----------

const fn pm(code: u32) -> Act {
    K("ROTOR_BRAKE", code)
}

/// Przycisk Aerosoft/BlueBird/CRJ: 1 i po chwili 0.
const fn btn(v: &'static str) -> Act {
    Press(v, 1.0, 0.0)
}

/// Zdarzenie TFDi MD-11 (wciśnięcie, potem puszczenie).
const fn md(code: f64) -> Act {
    Press("CEVENT", code, code + 1.0)
}

const fn ifly(code: f64) -> Act {
    Set("VC_Automatic_Flight_trigger_VAL", code)
}

/// Lewy klik w panelu FGCP Maddoga.
const fn fgcp(i: f64) -> Act {
    Set("fgcp_event", 536_870_912.0 + i)
}

pub static ADDONS: &[Addon] = &[
    Addon {
        name: "FlyByWire A380X",
        matches: &[&["flybywire", "a380"], &["a380x"]],
        reads: fbw_reads!(Read(F::Alt, "A:AUTOPILOT ALTITUDE LOCK VAR:3", 1.0, 0.0, BIG), n(F::Hdg, "A32NX_AUTOPILOT_HEADING_SELECTED"), n(F::Spd, "A32NX_AUTOPILOT_SPEED_SELECTED"), n(F::Vs, "A32NX_AUTOPILOT_VS_SELECTED")),
        acts: FBW_ACTS,
        dials: &[],
    },
    Addon {
        name: "Headwind A330-900",
        matches: &[&["headwind"], &["a339x"]],
        reads: fbw_reads!(Read(F::Alt, "A:AUTOPILOT ALTITUDE LOCK VAR:3", 1.0, 0.0, BIG), n(F::Hdg, "A32NX_AUTOPILOT_HEADING_SELECTED"), n(F::Spd, "A32NX_AUTOPILOT_SPEED_SELECTED"), n(F::Vs, "A32NX_AUTOPILOT_VS_SELECTED")),
        acts: FBW_ACTS,
        dials: &[],
    },
    Addon {
        name: "FlyByWire A32NX",
        matches: &[&["flybywire"], &["a32nx"]],
        reads: fbw_reads!(
            n(F::Alt, "A32NX_FCU_AFS_DISPLAY_ALT_VALUE"),
            n(F::Hdg, "A32NX_FCU_AFS_DISPLAY_HDG_TRK_VALUE"),
            n(F::Spd, "A32NX_FCU_AFS_DISPLAY_SPD_MACH_VALUE"),
            n(F::Vs, "A32NX_FCU_AFS_DISPLAY_VS_FPA_VALUE"),
            lit(F::Fd, "A32NX_FCU_EFIS_L_FD_LIGHT_ON"),
        ),
        acts: FBW_ACTS,
        dials: &[],
    },
    Addon {
        name: "Fenix A319/A320/A321",
        matches: &[&["fenix"], &["fnx"]],
        reads: &[
            n(F::Alt, "N_FCU_ALTITUDE"),
            n(F::Hdg, "N_FCU_HEADING"),
            n(F::Spd, "N_FCU_SPEED"),
            n(F::Vs, "N_FCU_VS"),
            lit(F::Ap, "I_FCU_AP1"),
            lit(F::Ap, "I_FCU_AP2"),
            lit(F::Athr, "I_FCU_ATHR"),
            lit(F::Fd, "I_FCU_EFIS1_FD"),
            lit(F::MLoc, "I_FCU_LOC"),
            lit(F::MApr, "I_FCU_APPR"),
            lit(F::MNav, "I_FCU_HEADING_MANAGED"),
            rng(F::MHdg, "B_FCU_HEADING_DASHED", -0.5, 0.5),
            rng(F::MVs, "B_FCU_VERTICALSPEED_DASHED", -0.5, 0.5),
            lit(F::Beacon, "S_OH_EXT_LT_BEACON"),
            rng(F::Strobe, "S_OH_EXT_LT_STROBE", 1.5, 2.5),
            lit(F::NavLight, "S_OH_EXT_LT_NAV_LOGO"),
            lit(F::Wing, "S_OH_EXT_LT_WING"),
            rng(F::Landing, "S_OH_EXT_LT_LANDING_L", 1.5, 2.5),
            lit(F::Taxi, "S_OH_EXT_LT_NOSE"),
        ],
        acts: &[
            ("AP_MASTER", &[Count("S_FCU_AP1")]),
            ("AUTOPILOT_OFF", &[btn("S_FC_CAPT_INST_DISCONNECT")]),
            ("AUTO_THROTTLE_ARM", &[Count("S_FCU_ATHR")]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[Count("S_FCU_EFIS1_FD"), Count("S_FCU_EFIS2_FD")]),
            ("AP_HDG_HOLD", &[Add("S_FCU_HEADING", 1.0)]),
            ("AP_NAV1_HOLD", &[Add("S_FCU_HEADING", -1.0)]),
            ("AP_LOC_HOLD", &[Count("S_FCU_LOC")]),
            ("AP_APR_HOLD", &[Count("S_FCU_APPR")]),
            ("AP_ALT_HOLD", &[Add("S_FCU_VERTICAL_SPEED", -1.0)]),
            ("AP_VS_HOLD", &[Add("S_FCU_VERTICAL_SPEED", 1.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[Add("S_FCU_ALTITUDE", 1.0)]),
            ("AP_PANEL_SPEED_HOLD", &[Add("S_FCU_SPEED", 1.0)]),
            ("AP_AIRSPEED_HOLD", &[Add("S_FCU_SPEED", 1.0)]),
            ("AP_PANEL_MACH_HOLD", &[Count("S_FCU_SPD_MACH")]),
            ("TOGGLE_BEACON_LIGHTS", &[Toggle("S_OH_EXT_LT_BEACON", 0.0, 1.0)]),
            ("STROBES_TOGGLE", &[Toggle("S_OH_EXT_LT_STROBE", 0.0, 2.0)]),
            ("TOGGLE_NAV_LIGHTS", &[Toggle("S_OH_EXT_LT_NAV_LOGO", 0.0, 2.0)]),
            ("TOGGLE_LOGO_LIGHTS", &[Toggle("S_OH_EXT_LT_NAV_LOGO", 0.0, 2.0)]),
            ("TOGGLE_WING_LIGHTS", &[Toggle("S_OH_EXT_LT_WING", 0.0, 1.0)]),
            ("LANDING_LIGHTS_TOGGLE", &[Toggle("S_OH_EXT_LT_LANDING_L", 1.0, 2.0), Toggle("S_OH_EXT_LT_LANDING_R", 1.0, 2.0)]),
            ("TOGGLE_TAXI_LIGHTS", &[Toggle("S_OH_EXT_LT_NOSE", 0.0, 1.0)]),
        ],
        dials: &[
            dial(F::Hdg, Add("E_FCU_HEADING", 1.0), Add("E_FCU_HEADING", -1.0), 1.0, 10),
            Dial { f: F::Alt, inc: Add("E_FCU_ALTITUDE", 1.0), dec: Add("E_FCU_ALTITUDE", -1.0), unit: 100.0, burst: 10, prep: &[Set("S_FCU_ALTITUDE_SCALE", 0.0)] },
            dial(F::Vs, Add("E_FCU_VS", 1.0), Add("E_FCU_VS", -1.0), 100.0, 5),
            dial(F::Spd, Add("E_FCU_SPEED", 1.0), Add("E_FCU_SPEED", -1.0), 1.0, 10),
        ],
    },
    Addon {
        name: "FSLabs A320/A321",
        matches: &[&["fslabs"], &["flight sim labs"], &["flightsimlabs"]],
        reads: &[
            n(F::Alt, "FSL_FCU_ALT"),
            n(F::Hdg, "FSL_FCU_HDG"),
            n(F::Spd, "FSL_FCU_SPD"),
            n(F::Vs, "FSL_FCU_VS"),
            lit(F::Ap, "VC_GSLD_FCU_AP1_Brt_Lt"),
            lit(F::Ap, "VC_GSLD_FCU_AP2_Brt_Lt"),
            lit(F::Athr, "VC_GSLD_FCU_ATHR_Brt_Lt"),
            lit(F::MLoc, "VC_GSLD_FCU_LOC_Brt_Lt"),
            lit(F::MApr, "VC_GSLD_FCU_APPR_Brt_Lt"),
            lit(F::MNav, "FSL_FCU_HDG_MANAGED"),
            rng(F::MHdg, "FSL_FCU_HDG_DASHED", -0.5, 0.5),
            rng(F::MVs, "FSL_FCU_VS_DASHED", -0.5, 0.5),
        ],
        acts: &[
            ("AP_HDG_HOLD", &[K("FSL.EVENT.FCU.HDG.PULL", 0)]),
            ("AP_NAV1_HOLD", &[K("FSL.EVENT.FCU.HDG.PUSH", 0)]),
            ("FLIGHT_LEVEL_CHANGE", &[K("FSL.EVENT.FCU.ALT.PULL", 0)]),
            ("AP_PANEL_SPEED_HOLD", &[K("FSL.EVENT.FCU.SPD.PULL", 0)]),
            ("AP_AIRSPEED_HOLD", &[K("FSL.EVENT.FCU.SPD.PULL", 0)]),
            ("AP_PANEL_MACH_HOLD", &[K("FSL.EVENT.FCU.SPDMACH.PRESS", 0)]),
        ],
        dials: &[
            dial(F::Hdg, K("FSL.EVENT.FCU.HDG.INC", 0), K("FSL.EVENT.FCU.HDG.DEC", 0), 1.0, 5),
            Dial { f: F::Alt, inc: K("FSL.EVENT.FCU.ALT.INC", 0), dec: K("FSL.EVENT.FCU.ALT.DEC", 0), unit: 100.0, burst: 5, prep: &[K("FSL.EVENT.FCU.ALT.100", 0)] },
            dial(F::Vs, K("FSL.EVENT.FCU.VS.INC", 0), K("FSL.EVENT.FCU.VS.DEC", 0), 100.0, 3),
            dial(F::Spd, K("FSL.EVENT.FCU.SPD.INC", 0), K("FSL.EVENT.FCU.SPD.DEC", 0), 1.0, 5),
        ],
    },
    Addon {
        name: "Aerosoft A340-600",
        matches: &[&["aerosoft", "a340"], &["a340-600"]],
        reads: &[
            n(F::Alt, "TLS_FCU_ALT_WINDOW_VALUE"),
            n(F::Hdg, "TLS_FCU_HDG_WINDOW_VALUE"),
            n(F::Spd, "TLS_FCU_SPD_WINDOW_VALUE"),
            n(F::Vs, "TLS_FCU_VS_WINDOW_VALUE"),
            lit(F::Ap, "AB_AP_AP1_LIGHT_ON"),
            lit(F::Ap, "AB_AP_AP2_LIGHT_ON"),
            lit(F::Athr, "AB_AP_ATHR_LIGHT_ON"),
            lit(F::MLoc, "AB_AP_LOC_LIGHT_ON"),
            lit(F::MApr, "AB_AP_APPR_LIGHT_ON"),
            lit(F::MAlt, "AB_AP_ALT_LIGHT_ON"),
            lit(F::MNav, "TLS_FCU_HDG_MANAGED"),
        ],
        acts: &[
            ("AP_MASTER", &[btn("AB_AP_AP1_BTN_TRIG")]),
            ("AUTO_THROTTLE_ARM", &[btn("AB_AP_ATHR_BTN_TRIG")]),
            ("AP_LOC_HOLD", &[btn("AB_AP_LOC_BTN_TRIG")]),
            ("AP_APR_HOLD", &[btn("AB_AP_APPR_BTN_TRIG")]),
            ("AP_ALT_HOLD", &[btn("AB_AP_ALT_BTN_TRIG")]),
            ("AP_HDG_HOLD", &[Set("AB_AP_HDGmode", -1.0)]),
            ("AP_NAV1_HOLD", &[Set("AB_AP_HDGmode", 1.0)]),
            ("AP_VS_HOLD", &[Set("AB_AP_VSmode", -1.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[Set("AB_AP_ALTmode", -1.0)]),
            ("AP_PANEL_SPEED_HOLD", &[Set("AB_AP_SPDmode", -1.0)]),
            ("AP_AIRSPEED_HOLD", &[Set("AB_AP_SPDmode", -1.0)]),
            ("AP_PANEL_MACH_HOLD", &[btn("AB_AP_SPDMACH_BTN_TRIG")]),
        ],
        dials: &[
            dial(F::Hdg, Add("ASAB_FCU_HDG_DELTA", 1.0), Add("ASAB_FCU_HDG_DELTA", -1.0), 1.0, 5),
            dial(F::Alt, Add("ASAB_FCU_ALT_DELTA", 1.0), Add("ASAB_FCU_ALT_DELTA", -1.0), 100.0, 5),
            dial(F::Vs, Add("ASAB_FCU_VS_DELTA", 1.0), Add("ASAB_FCU_VS_DELTA", -1.0), 100.0, 3),
            dial(F::Spd, Add("ASAB_FCU_SPEED_DELTA", 1.0), Add("ASAB_FCU_SPEED_DELTA", -1.0), 1.0, 5),
        ],
    },
    Addon {
        name: "iniBuilds A300-600",
        matches: &[&["a300"]],
        reads: &[
            n(F::Alt, "INI_ALTITUDE_DIAL"),
            n(F::Hdg, "INI_HEADING_DIAL"),
            n(F::Spd, "INI_AIRSPEED_DIAL"),
            n(F::Vs, "INI_VVI_DIAL"),
            lit(F::Ap, "INI_ap1_on"),
            lit(F::Ap, "INI_ap2_on"),
            lit(F::MAlt, "INI_MCU_ALTTUDE_HOLD_LIGHT"),
            lit(F::MFlc, "INI_MCU_LEVEL_CHANGE_LIGHT"),
            lit(F::MHdg, "INI_MCU_HDG_SEL_LIGHT"),
            lit(F::MNav, "INI_MCU_NAV_LIGHT"),
            lit(F::MLoc, "INI_MCU_LOC_LIGHT"),
        ],
        acts: &[
            ("AP_MASTER", &[Set("INI_AP1_BUTTON", 1.0)]),
            ("AUTOPILOT_OFF", &[K("AUTOPILOT_OFF", 1)]),
            ("AUTO_THROTTLE_ARM", &[Set("AP8_BUTTON", 1.0)]),
            ("AP_ALT_HOLD", &[Set("AP1_BUTTON", 1.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[Set("AP2_BUTTON", 1.0)]),
            ("AP_LOC_HOLD", &[Set("AP6_BUTTON", 1.0)]),
            ("AP_APR_HOLD", &[Set("AP7_BUTTON", 1.0)]),
            ("AP_VS_HOLD", &[Set("AP9_BUTTON", 1.0)]),
            ("AP_HDG_HOLD", &[Set("INI_FCU_SELECTED_HEADING_BUTTON", 1.0)]),
            ("AP_NAV1_HOLD", &[Set("INI_FCU_MANAGED_HEADING_BUTTON", 1.0)]),
            ("AP_PANEL_SPEED_HOLD", &[Set("INI_FCU_SELECTED_SPEED_BUTTON", 1.0)]),
            ("AP_PANEL_MACH_HOLD", &[Set("INI_SPD_MACH_BUTTON", 1.0)]),
        ],
        dials: INI_DIALS,
    },
    Addon {
        name: "iniBuilds A310-300",
        matches: &[&["a310"]],
        reads: &[
            n(F::Alt, "A310_ALTITUDE_DIAL"),
            n(F::Hdg, "A310_HEADING_DIAL"),
            n(F::Spd, "A310_AIRSPEED_DIAL"),
            n(F::Vs, "A310_VVI_DIAL"),
            lit(F::Ap, "A310_ap1_on"),
            lit(F::Ap, "A310_ap2_on"),
            lit(F::MAlt, "A310_MCU_ALTTUDE_HOLD_LIGHT"),
            lit(F::MFlc, "A310_MCU_LEVEL_CHANGE_LIGHT"),
            lit(F::MHdg, "A310_MCU_HDG_SEL_LIGHT"),
            lit(F::MNav, "A310_MCU_NAV_LIGHT"),
            lit(F::MLoc, "A310_MCU_LOC_LIGHT"),
        ],
        acts: &[
            ("AP_MASTER", &[Set("A310_AP1_BUTTON", 1.0)]),
            ("AUTOPILOT_OFF", &[K("AUTOPILOT_OFF", 1)]),
            ("AUTO_THROTTLE_ARM", &[Set("AP8_BUTTON", 1.0)]),
            ("AP_ALT_HOLD", &[Set("AP1_BUTTON", 1.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[Set("AP2_BUTTON", 1.0)]),
            ("AP_LOC_HOLD", &[Set("AP6_BUTTON", 1.0)]),
            ("AP_APR_HOLD", &[Set("AP7_BUTTON", 1.0)]),
            ("AP_VS_HOLD", &[Set("AP9_BUTTON", 1.0)]),
            ("AP_HDG_HOLD", &[Set("A310_FCU_SELECTED_HEADING_BUTTON", 1.0)]),
            ("AP_NAV1_HOLD", &[Set("A310_FCU_MANAGED_HEADING_BUTTON", 1.0)]),
            ("AP_PANEL_SPEED_HOLD", &[Set("A310_FCU_SELECTED_SPEED_BUTTON", 1.0)]),
        ],
        dials: &[
            dial(F::Hdg, Set("A310_HEADING_DIAL_UP_COMMAND", 1.0), Set("A310_HEADING_DIAL_DN_COMMAND", 1.0), 1.0, 1),
            dial(F::Alt, Set("A310_ALTITUDE_DIAL_UP_COMMAND", 1.0), Set("A310_ALTITUDE_DIAL_DN_COMMAND", 1.0), 100.0, 1),
            dial(F::Vs, Set("A310_VVI_DIAL_UP_COMMAND", 1.0), Set("A310_VVI_DIAL_DN_COMMAND", 1.0), 100.0, 1),
            dial(F::Spd, Set("A310_AIRSPEED_DIAL_UP_COMMAND", 1.0), Set("A310_AIRSPEED_DIAL_DN_COMMAND", 1.0), 1.0, 1),
        ],
    },
    // A320neo V2, A321LR, A330, A340, A350, A380, Beluga, A400M – wspólna rodzina zmiennych INI_
    Addon {
        name: "iniBuilds Airbus",
        matches: &[&["inibuilds"], &["a319"], &["a320"], &["a321"], &["a330"], &["a340"], &["a350"], &["a380"], &["beluga"], &["a400m"]],
        reads: &[
            n(F::Alt, "INI_ALTITUDE_DIAL"),
            n(F::Hdg, "INI_HEADING_DIAL"),
            n(F::Spd, "INI_AIRSPEED_DIAL"),
            n(F::Vs, "INI_VVI_DIAL"),
            lit(F::Ap, "INI_ap1_on"),
            lit(F::Ap, "INI_ap2_on"),
            lit(F::Athr, "INI_ATHR_LIGHT"),
            lit(F::MLoc, "INI_MCU_LOC_LIGHT"),
            lit(F::MLoc, "INI_LOCALIZER_BUTTON"),
            lit(F::MApr, "INI_MCU_LAND_LIGHT"),
            lit(F::MApr, "INI_APPROACH_BUTTON"),
        ],
        acts: &[
            ("AP_MASTER", &[Set("INI_AP1_BUTTON", 1.0)]),
            ("AUTOPILOT_OFF", &[K("AUTOPILOT_OFF", 1)]),
            ("AUTO_THROTTLE_ARM", &[Set("AP8_BUTTON", 1.0)]),
            ("AP_LOC_HOLD", &[Set("AP6_BUTTON", 1.0)]),
            ("AP_APR_HOLD", &[Set("AP7_BUTTON", 1.0)]),
            ("AP_VS_HOLD", &[Set("AP9_BUTTON", 1.0)]),
            ("AP_ALT_HOLD", &[Set("INI_FCU_PUSH_COMMAND", 1.0)]),
            ("AP_HDG_HOLD", &[Set("INI_FCU_SELECTED_HEADING_BUTTON", 1.0)]),
            ("AP_NAV1_HOLD", &[Set("INI_FCU_MANAGED_HEADING_BUTTON", 1.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[Set("INI_FCU_ALTITUDE_PULL_COMMAND", 1.0)]),
            ("AP_PANEL_SPEED_HOLD", &[Set("INI_FCU_SELECTED_SPEED_BUTTON", 1.0)]),
            ("AP_AIRSPEED_HOLD", &[Set("INI_FCU_SELECTED_SPEED_BUTTON", 1.0)]),
            ("AP_PANEL_MACH_HOLD", &[Set("INI_SPD_MACH_BUTTON", 1.0)]),
        ],
        dials: INI_DIALS,
    },
    Addon {
        name: "PMDG 737",
        matches: &[&["pmdg", "737"]],
        reads: &[
            n(F::Alt, "ngx_ALTwindow"),
            n(F::Hdg, "ngx_HDGwindow"),
            n(F::Spd, "ngx_SPDwindow"),
            n(F::Vs, "ngx_VSwindow"),
            lit(F::Ap, "ngx_MCP_CMDA"),
            lit(F::Ap, "ngx_MCP_CMDB"),
            lit(F::Athr, "ngx_MCP_ATArm"),
            lit(F::Fd, "ngx_MCP_FDLeft"),
            lit(F::MHdg, "ngx_MCP_HdgSel"),
            lit(F::MNav, "ngx_MCP_LNav"),
            lit(F::MLoc, "ngx_MCP_VORLock"),
            lit(F::MApr, "ngx_MCP_App"),
            lit(F::MAlt, "ngx_MCP_AltHold"),
            lit(F::MFlc, "ngx_MCP_LvlChg"),
            lit(F::MVs, "switch_3951_73X"),
        ],
        acts: &[
            ("AP_MASTER", &[pm(40201)]),
            ("AUTOPILOT_OFF", &[pm(40601), Wait(600), pm(40601)]),
            ("AUTO_THROTTLE_ARM", &[pm(38001)]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[pm(37801), pm(40701)]),
            ("AP_HDG_HOLD", &[pm(39201)]),
            ("AP_NAV1_HOLD", &[pm(39701)]),
            ("AP_LOC_HOLD", &[pm(39601)]),
            ("AP_APR_HOLD", &[pm(39301)]),
            ("AP_ALT_HOLD", &[pm(39401)]),
            ("AP_VS_HOLD", &[pm(39501)]),
            ("FLIGHT_LEVEL_CHANGE", &[pm(39101)]),
            ("AP_N1_HOLD", &[pm(38101)]),
            ("AP_PANEL_SPEED_HOLD", &[pm(38201)]),
            ("AP_PANEL_MACH_HOLD", &[pm(38301)]),
            ("LANDING_LIGHTS_TOGGLE", &[pm(11301), pm(11401)]),
            ("TOGGLE_TAXI_LIGHTS", &[pm(11701)]),
            ("TOGGLE_LOGO_LIGHTS", &[pm(12201)]),
            ("TOGGLE_WING_LIGHTS", &[pm(12501)]),
        ],
        dials: &[
            dial(F::Hdg, pm(39007), pm(39008), 1.0, 5),
            dial(F::Alt, pm(40007), pm(40008), 100.0, 5),
            dial(F::Vs, pm(40108), pm(40107), 100.0, 3),
            dial(F::Spd, pm(38407), pm(38408), 1.0, 5),
        ],
    },
    Addon {
        name: "PMDG 777",
        matches: &[&["pmdg", "777"]],
        reads: &[
            n(F::Alt, "ngx_ALTwindow"),
            n(F::Hdg, "ngx_HDGwindow"),
            n(F::Spd, "ngx_SPDwindow"),
            n(F::Vs, "ngx_VSwindow"),
            lit(F::Ap, "switch_2031_a"),
            lit(F::Athr, "switch_2071_a"),
            rng(F::Fd, "switch_202_a", -0.5, 0.5),
            lit(F::MNav, "switch_2111_a"),
            lit(F::MFlc, "switch_2131_a"),
            lit(F::MHdg, "switch_2191_a"),
            lit(F::MVs, "switch_2231_a"),
            lit(F::MAlt, "switch_2261_a"),
            lit(F::MLoc, "switch_2271_a"),
            lit(F::MApr, "switch_2281_a"),
        ],
        acts: &[
            ("AP_MASTER", &[pm(20301)]),
            ("AUTOPILOT_OFF", &[pm(21401), Wait(600), pm(21401)]),
            ("AUTO_THROTTLE_ARM", &[pm(20401)]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[pm(20201), pm(23001)]),
            ("AP_HDG_HOLD", &[pm(21801)]),
            ("AP_NAV1_HOLD", &[pm(21101)]),
            ("AP_LOC_HOLD", &[pm(22701)]),
            ("AP_APR_HOLD", &[pm(22801)]),
            ("AP_ALT_HOLD", &[pm(22601)]),
            ("AP_VS_HOLD", &[pm(22301)]),
            ("FLIGHT_LEVEL_CHANGE", &[pm(21301)]),
            ("AP_PANEL_SPEED_HOLD", &[pm(20801)]),
            ("LANDING_LIGHTS_TOGGLE", &[pm(2201), pm(2301), pm(2401)]),
            ("TOGGLE_TAXI_LIGHTS", &[pm(12101)]),
            ("STROBES_TOGGLE", &[pm(12201)]),
            ("TOGGLE_BEACON_LIGHTS", &[pm(11401)]),
        ],
        dials: &[
            dial(F::Hdg, pm(218_007), pm(218_008), 1.0, 5),
            dial(F::Alt, pm(225_007), pm(225_008), 100.0, 5),
            dial(F::Vs, pm(22208), pm(22207), 100.0, 3),
            dial(F::Spd, pm(21007), pm(21008), 1.0, 5),
        ],
    },
    Addon {
        name: "iFly 737 MAX 8",
        matches: &[&["ifly"]],
        reads: &[
            lit(F::Ap, "VC_CMD_A_SW_LIGHT_VAL"),
            lit(F::Ap, "VC_CMD_B_SW_LIGHT_VAL"),
            lit(F::Athr, "VC_AT_ARM_LIGHT_VAL"),
            lit(F::MHdg, "VC_HDG_SEL_SW_LIGHT_VAL"),
            lit(F::MNav, "VC_LNAV_SW_LIGHT_VAL"),
            lit(F::MLoc, "VC_VOR_LOC_SW_LIGHT_VAL"),
            lit(F::MApr, "VC_APP_SW_LIGHT_VAL"),
            lit(F::MAlt, "VC_ALT_HLD_SW_LIGHT_VAL"),
            lit(F::MVs, "VC_VS_SW_LIGHT_VAL"),
            lit(F::MFlc, "VC_LVL_CHG_SW_LIGHT_VAL"),
            Read(F::Alt, "A:AUTOPILOT ALTITUDE LOCK VAR:3", 1.0, 0.0, BIG),
        ],
        acts: &[
            ("AP_MASTER", &[ifly(7.0)]),
            ("AP_HDG_HOLD", &[ifly(51.0)]),
            ("AP_NAV1_HOLD", &[ifly(5.0)]),
            ("AP_LOC_HOLD", &[ifly(29.0)]),
            ("AP_APR_HOLD", &[ifly(53.0)]),
            ("AP_ALT_HOLD", &[ifly(55.0)]),
            ("AP_VS_HOLD", &[ifly(57.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[ifly(49.0)]),
            ("AP_N1_HOLD", &[ifly(45.0)]),
            ("AP_PANEL_SPEED_HOLD", &[ifly(47.0)]),
        ],
        dials: &[
            dial(F::Hdg, ifly(28.0), ifly(27.0), 1.0, 1),
            dial(F::Alt, ifly(32.0), ifly(31.0), 100.0, 1),
            dial(F::Vs, ifly(36.0), ifly(35.0), 100.0, 1),
        ],
    },
    Addon {
        name: "TFDi MD-11",
        matches: &[&["tfdi"], &["md-11"], &["md11"]],
        reads: &[
            n(F::Alt, "MD11_AFS_ALT"),
            n(F::Hdg, "MD11_AFS_HDG"),
            n(F::Spd, "MD11_AFS_SPD"),
            n(F::Vs, "MD11_AFS_VS"),
            lit(F::Ap, "MD11_AFS_STATE"),
            lit(F::Athr, "MD11_ATS_STATE"),
        ],
        acts: &[
            ("AP_MASTER", &[md(86094.0)]),
            ("AUTOPILOT_OFF", &[md(94727.0)]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[md(94220.0)]),
            ("AP_NAV1_HOLD", &[md(86090.0)]),
            ("AP_HDG_HOLD", &[md(86076.0)]),
            ("AP_PANEL_SPEED_HOLD", &[md(86068.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[md(86082.0)]),
        ],
        dials: &[
            dial(F::Hdg, Set("CEVENT", 86074.0), Set("CEVENT", 86075.0), 1.0, 1),
            dial(F::Alt, Set("CEVENT", 86080.0), Set("CEVENT", 86081.0), 100.0, 1),
            dial(F::Vs, Set("CEVENT", 86086.0), Set("CEVENT", 86087.0), 100.0, 1),
            dial(F::Spd, Set("CEVENT", 86066.0), Set("CEVENT", 86067.0), 1.0, 1),
        ],
    },
    Addon {
        name: "Leonardo Maddog MD-80",
        matches: &[&["maddog"], &["md-82"], &["md-83"], &["md-88"]],
        reads: &[lit(F::Ap, "CM1_fma_adv11")],
        acts: &[
            ("AP_MASTER", &[fgcp(19.0)]),
            ("AUTOPILOT_OFF", &[Set("cockpit_event", 536_870_920.0)]),
            ("AUTO_THROTTLE_ARM", &[fgcp(7.0)]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[fgcp(0.0), fgcp(1.0)]),
            ("AP_HDG_HOLD", &[fgcp(13.0)]),
            ("AP_NAV1_HOLD", &[fgcp(8.0)]),
            ("AP_LOC_HOLD", &[fgcp(9.0)]),
            ("AP_APR_HOLD", &[fgcp(10.0)]),
            ("AP_VS_HOLD", &[fgcp(15.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[fgcp(16.0)]),
            ("AP_ALT_HOLD", &[fgcp(18.0)]),
            ("AP_PANEL_SPEED_HOLD", &[fgcp(3.0)]),
            ("AP_PANEL_MACH_HOLD", &[fgcp(4.0)]),
        ],
        dials: &[
            dial(F::Hdg, Set("fgcp_event", 16397.0), Set("fgcp_event", 8205.0), 1.0, 1),
            dial(F::Alt, Set("fgcp_event", 16407.0), Set("fgcp_event", 8215.0), 100.0, 1),
            dial(F::Vs, Set("fgcp_event", 8206.0), Set("fgcp_event", 16398.0), 100.0, 1),
            dial(F::Spd, Set("fgcp_event", 16390.0), Set("fgcp_event", 8198.0), 1.0, 1),
        ],
    },
    Addon {
        name: "BlueBird 757",
        matches: &[&["757"]],
        reads: &[
            n(F::Alt, "BBS_AP_TARGET_ALTITUDE"),
            n(F::Hdg, "BBS_AP_TARGET_HEADING"),
            n(F::Vs, "BBS_AP_TARGET_VS"),
            lit(F::Ap, "B757_MCP_CMD_1_BUTTON"),
            lit(F::Ap, "B757_MCP_CMD_2_BUTTON"),
            lit(F::Ap, "B757_MCP_CMD_3_BUTTON"),
            lit(F::MNav, "B757_MCP_LNAV_BUTTON"),
            lit(F::MApr, "B757_MCP_APP_BUTTON"),
            lit(F::MLoc, "B757_MCP_LOC_BUTTON"),
            lit(F::MAlt, "B757_MCP_HOLD_2_BUTTON"),
            lit(F::MVs, "B757_MCP_VS_BUTTON"),
            lit(F::MFlc, "B757_MCP_FLCH_BUTTON"),
        ],
        acts: &[
            ("AP_MASTER", &[btn("B757_MCP_CMD_1_BUTTON_PRESS")]),
            ("AUTOPILOT_OFF", &[Set("B757_MCP_btn_autopilot_disengage", 1.0), K("AUTOPILOT_OFF", 0), Wait(600), Set("B757_MCP_btn_autopilot_disengage", 0.0)]),
            ("AP_HDG_HOLD", &[btn("B757_MCP_HDG_SEL")]),
            ("AP_NAV1_HOLD", &[btn("B757_MCP_LNAV_BUTTON_PRESS")]),
            ("AP_APR_HOLD", &[btn("B757_MCP_APP_BUTTON_PRESS")]),
            ("AP_ALT_HOLD", &[btn("B757_MCP_HOLD_2_BUTTON_PRESS")]),
            ("AP_VS_HOLD", &[btn("B757_MCP_VS_BUTTON_PRESS")]),
            ("FLIGHT_LEVEL_CHANGE", &[btn("B757_MCP_FLCH_BUTTON_PRESS")]),
            ("AP_PANEL_SPEED_HOLD", &[btn("B757_MCP_SPD_BUTTON_PRESS")]),
            ("AP_N1_HOLD", &[btn("B757_MCP_THR_BUTTON_PRESS")]),
            ("AP_PANEL_MACH_HOLD", &[btn("B757_MCP_AP_SPD_MACH_SW")]),
        ],
        dials: &[
            dial(F::Hdg, K("HEADING_BUG_INC", 0), K("HEADING_BUG_DEC", 0), 1.0, 5),
            dial(F::Alt, K("AP_ALT_VAR_INC", 0), K("AP_ALT_VAR_DEC", 0), 100.0, 5),
            dial(F::Vs, K("AP_VS_VAR_INC", 0), K("AP_VS_VAR_DEC", 0), 100.0, 3),
        ],
    },
    Addon {
        name: "FSS Embraer E-Jet",
        matches: &[&["e170"], &["e175"], &["e190"], &["e195"], &["fss", "e1"]],
        reads: &[n(F::Alt, "FSS_EXX_FGC_ROT_VAL_ALT"), n(F::Hdg, "FSS_EXX_FGC_ROT_VAL_HDG"), n(F::Spd, "FSS_EXX_FGC_ROT_VAL_SPD"), n(F::Vs, "FSS_EXX_FGC_ROT_VAL_VS"), lit(F::Ap, "FSS_EXX_FGC_LT_AP")],
        // Przyciski tego samolotu działają tylko z wnętrza kabiny – zostają komendy standardowe
        acts: &[],
        dials: &[
            dial(F::Hdg, Add("FSS_EXX_FGC_ROT_POS_HDG", 0.028), Add("FSS_EXX_FGC_ROT_POS_HDG", -0.028), 1.0, 5),
            dial(F::Alt, Add("FSS_EXX_FGC_ROT_POS_ALT", 0.002_777_8), Add("FSS_EXX_FGC_ROT_POS_ALT", -0.002_777_8), 100.0, 10),
            dial(F::Vs, Add("FSS_EXX_FGC_ROT_POS_VS", 0.028), Add("FSS_EXX_FGC_ROT_POS_VS", -0.028), 100.0, 3),
            dial(F::Spd, Add("FSS_EXX_FGC_ROT_POS_SPD", 0.028), Add("FSS_EXX_FGC_ROT_POS_SPD", -0.028), 1.0, 5),
        ],
    },
    Addon {
        name: "Aerosoft CRJ",
        matches: &[&["crj"]],
        reads: &[
            n(F::Alt, "ASCRJ_FCP_ALT_INFO"),
            n(F::Hdg, "ASCRJ_FCP_HDG_INFO"),
            lit(F::Ap, "ASCRJ_FCP_AP_ENG_LED"),
            lit(F::MHdg, "ASCRJ_FCP_HDG_LED"),
            lit(F::MNav, "ASCRJ_FCP_NAV_LED"),
            lit(F::MApr, "ASCRJ_FCP_APPR_LED"),
            lit(F::MAlt, "ASCRJ_FCP_ALT_LED"),
            lit(F::MVs, "ASCRJ_FCP_VS_LED"),
            lit(F::MFlc, "ASCRJ_FCP_SPEED_LED"),
        ],
        acts: &[
            ("AP_MASTER", &[btn("ASCRJ_FCP_AP_ENG")]),
            ("AUTOPILOT_OFF", &[btn("ASCRJ_FCP_AP_DISC"), Wait(600), btn("ASCRJ_FCP_AP_DISC")]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[btn("ASCRJ_FCP_FD1")]),
            ("AP_HDG_HOLD", &[btn("ASCRJ_FCP_HDG")]),
            ("AP_NAV1_HOLD", &[btn("ASCRJ_FCP_NAV")]),
            ("AP_APR_HOLD", &[btn("ASCRJ_FCP_APPR")]),
            ("AP_BC_HOLD", &[btn("ASCRJ_FCP_BC")]),
            ("AP_ALT_HOLD", &[btn("ASCRJ_FCP_ALT")]),
            ("AP_VS_HOLD", &[btn("ASCRJ_FCP_VS")]),
            ("FLIGHT_LEVEL_CHANGE", &[btn("ASCRJ_FCP_SPEED")]),
            ("AP_SPD_VAR_INC", &[Set("ASCRJ_FCP_SPEED_CHANGE", 1.0)]),
            ("AP_SPD_VAR_DEC", &[Set("ASCRJ_FCP_SPEED_CHANGE", -1.0)]),
        ],
        dials: &[
            dial(F::Hdg, Add("ASCRJ_FCP_HDG_CHANGE", 1.0), Add("ASCRJ_FCP_HDG_CHANGE", -1.0), 1.0, 5),
            dial(F::Alt, Add("ASCRJ_FCP_ALT_CHANGE", 1.0), Add("ASCRJ_FCP_ALT_CHANGE", -1.0), 100.0, 5),
            dial(F::Vs, Add("ASCRJ_FCP_WHEEL_CHANGE", 1.0), Add("ASCRJ_FCP_WHEEL_CHANGE", -1.0), 100.0, 3),
        ],
    },
    Addon {
        name: "ATR 42/72-600",
        matches: &[&["atr 42"], &["atr 72"], &["atr42"], &["atr72"], &["atr-42"], &["atr-72"]],
        reads: &[n(F::Alt, "MSATR_FGCP_SELALT"), n(F::Hdg, "MSATR_SEL_HDG")],
        acts: &[
            ("AP_MASTER", &[Toggle("MSATR_FGCP_AP", 0.0, 1.0)]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[Toggle("MSATR_FGCP_FD1", 0.0, 1.0), Toggle("MSATR_FGCP_FD2", 0.0, 1.0)]),
            ("YAW_DAMPER_TOGGLE", &[Set("MSATR_FGCP_YD", 1.0)]),
            ("AP_HDG_HOLD", &[Set("MSATR_FGCP_HDG", 1.0)]),
            ("AP_NAV1_HOLD", &[Set("MSATR_FGCP_NAV", 1.0)]),
            ("AP_APR_HOLD", &[Set("MSATR_FGCP_APP", 1.0)]),
            ("AP_BC_HOLD", &[Set("MSATR_FGCP_BC", 1.0)]),
            ("AP_ALT_HOLD", &[Set("MSATR_FGCP_ALT", 1.0)]),
            ("AP_VS_HOLD", &[Set("MSATR_FGCP_VS", 1.0)]),
            ("FLIGHT_LEVEL_CHANGE", &[Set("MSATR_FGCP_IAS", 1.0)]),
            ("HEADING_BUG_SET", &[SetVal("MSATR_SEL_HDG"), Set("MSATR_SEL_HDG_CHANGED", 1.0)]),
            ("AP_SPD_VAR_INC", &[Add("MSATR_FGCP_TGT_DELTA", 1.0)]),
            ("AP_SPD_VAR_DEC", &[Add("MSATR_FGCP_TGT_DELTA", -1.0)]),
            ("AP_VS_VAR_INC", &[Add("MSATR_FCGP_PITCH_WHEEL_DELTA", 1.0)]),
            ("AP_VS_VAR_DEC", &[Add("MSATR_FCGP_PITCH_WHEEL_DELTA", -1.0)]),
        ],
        dials: &[dial(F::Alt, Add("MSATR_FGCP_ALTSEL_DELTA", 1.0), Add("MSATR_FGCP_ALTSEL_DELTA", -1.0), 100.0, 5)],
    },
    Addon {
        name: "Just Flight Avro RJ",
        matches: &[&["avro", "rj"], &["rj70"], &["rj85"], &["rj100"]],
        reads: &[
            lit(F::Ap, "MCP_Mode_NAV1_il1"),
            lit(F::Athr, "MCP_Mode_AT_il1"),
            lit(F::MHdg, "MCP_Mode_HDG_iL"),
            lit(F::MNav, "MCP_Mode_LNAV_iL"),
            lit(F::MLoc, "MCP_Mode_VL_il"),
            lit(F::MApr, "MCP_Mode_APP_il"),
            lit(F::MAlt, "MCP_Mode_ALT_iL"),
            lit(F::MVs, "MCP_Mode_VS_iL"),
            lit(F::MFlc, "MCP_Mode_LvlChg_il"),
        ],
        acts: &[
            ("AP_MASTER", &[btn("MCP_Mode_NAV1")]),
            ("AUTO_THROTTLE_ARM", &[btn("MCP_AT_switch")]),
            ("TOGGLE_FLIGHT_DIRECTOR", &[btn("MCP_FD_L_switch"), btn("MCP_FD_R_switch")]),
            ("AP_HDG_HOLD", &[btn("MCP_Mode_HDG")]),
            ("AP_NAV1_HOLD", &[btn("MCP_Mode_LNAV")]),
            ("AP_LOC_HOLD", &[btn("MCP_Mode_VL")]),
            ("AP_APR_HOLD", &[btn("MCP_Mode_APP")]),
            ("AP_ALT_HOLD", &[btn("MCP_Mode_ALT")]),
            ("AP_VS_HOLD", &[btn("MCP_Mode_VS")]),
            ("FLIGHT_LEVEL_CHANGE", &[btn("MCP_Mode_LvlChg")]),
            ("AP_PANEL_SPEED_HOLD", &[btn("MCP_Mode_Thrust")]),
        ],
        dials: &[
            dial(F::Hdg, Add("MCP_HDG_sel", 1.0), Add("MCP_HDG_sel", -1.0), 1.0, 3),
            dial(F::Alt, Add("MCP_Alt_sel_knob", 1.0), Add("MCP_Alt_sel_knob", -1.0), 100.0, 3),
        ],
    },
    Addon {
        name: "Just Flight BAe 146",
        matches: &[&["bae 146"], &["bae146"], &["bae-146"], &["146-200"], &["146-300"], &["146-100"]],
        reads: &[
            lit(F::Ap, "MCP_Mode_AP_iL"),
            lit(F::MHdg, "MCP_Mode_HDG_iL"),
            lit(F::MNav, "MCP_Mode_LNAV_iL"),
            lit(F::MLoc, "MCP_Mode_VL_il"),
            lit(F::MApr, "MCP_Mode_GSL_il"),
            lit(F::MAlt, "MCP_Mode_ALT_iL"),
            lit(F::MVs, "MCP_Mode_VS_iL"),
            lit(F::MFlc, "MCP_Mode_IAS_iL"),
        ],
        acts: &[
            ("AP_HDG_HOLD", &[btn("MCP_Mode_HDG")]),
            ("AP_NAV1_HOLD", &[btn("MCP_Mode_LNAV")]),
            ("AP_LOC_HOLD", &[btn("MCP_Mode_VL")]),
            ("AP_APR_HOLD", &[btn("MCP_Mode_GSL")]),
            ("AP_ALT_HOLD", &[btn("MCP_Mode_ALT")]),
            ("AP_VS_HOLD", &[btn("MCP_Mode_VS")]),
            ("FLIGHT_LEVEL_CHANGE", &[btn("MCP_Mode_IAS")]),
            ("AP_PANEL_MACH_HOLD", &[btn("MCP_Mode_MACH")]),
        ],
        dials: &[],
    },
    Addon {
        name: "Just Flight Fokker 70/100",
        matches: &[&["fokker 100"], &["fokker 70"], &["fokker f100"], &["just flight", "f100"], &["justflight", "f100"]],
        reads: &[
            digit(F::Hdg, "AFCAS_HDG_WINDOW_1", 100.0),
            digit(F::Hdg, "AFCAS_HDG_WINDOW_2", 10.0),
            digit(F::Hdg, "AFCAS_HDG_WINDOW_3", 1.0),
            digit(F::Spd, "AFCAS_SPD_WINDOW_1", 100.0),
            digit(F::Spd, "AFCAS_SPD_WINDOW_2", 10.0),
            digit(F::Spd, "AFCAS_SPD_WINDOW_3", 1.0),
            digit(F::Alt, "AFCAS_ALT_WINDOW_1", 10_000.0),
            digit(F::Alt, "AFCAS_ALT_WINDOW_2", 1_000.0),
            digit(F::Alt, "AFCAS_ALT_WINDOW_3", 100.0),
        ],
        acts: &[
            ("AP_MASTER", &[btn("AFCAS_AP1_Switch")]),
            ("AUTOPILOT_OFF", &[btn("AFCAS_APDisc_Switch")]),
            ("AUTO_THROTTLE_ARM", &[btn("AFCAS_ATS_Switch")]),
            ("AP_NAV1_HOLD", &[btn("AFCAS_NAV_Switch")]),
            ("AP_LOC_HOLD", &[btn("AFCAS_VL_Switch")]),
            ("FLIGHT_LEVEL_CHANGE", &[btn("AFCAS_LVLCH_Switch")]),
            ("AP_HDG_HOLD", &[Set("AFCAS_HDG_PUSHPULL", -1.0)]),
            ("AP_PANEL_SPEED_HOLD", &[Set("AFCAS_SPD_PUSHPULL", -1.0)]),
        ],
        dials: &[
            dial(F::Hdg, Add("AFCAS_HDG_KNOB_ROTATE", 1.0), Add("AFCAS_HDG_KNOB_ROTATE", -1.0), 1.0, 1),
            dial(F::Alt, Add("AFCAS_ALT_KNOB_ROTATE", 1.0), Add("AFCAS_ALT_KNOB_ROTATE", -1.0), 100.0, 1),
            dial(F::Spd, Add("AFCAS_SPD_KNOB_ROTATE", 1.0), Add("AFCAS_SPD_KNOB_ROTATE", -1.0), 1.0, 1),
        ],
    },
    Addon {
        name: "Synaptic A220",
        matches: &[&["synaptic"], &["a220"], &["a22x"]],
        reads: &[lit(F::Ap, "A22X AP Master"), lit(F::MHdg, "A22X FG Heading"), lit(F::MNav, "A22X FG LNAV"), lit(F::MApr, "A22X FG Approach"), lit(F::MAlt, "A22X FG Altitude")],
        acts: &[("TOGGLE_FLIGHT_DIRECTOR", &[Set("A22X L Flight Director", 1.0), Set("A22X R Flight Director", 1.0)])],
        dials: &[],
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn name(t: &str) -> Option<&'static str> {
        detect(t).map(|a| a.name)
    }

    #[test]
    fn recognises_aircraft() {
        assert_eq!(name("Airbus A320neo FlyByWire Simulations"), Some("FlyByWire A32NX"));
        assert_eq!(name("SimObjects\\Airplanes\\FlyByWire_A380_842\\aircraft.cfg"), Some("FlyByWire A380X"));
        assert_eq!(name("FNX320CFM Lufthansa"), Some("Fenix A319/A320/A321"));
        assert_eq!(name("PMDG 737-800 Ryanair"), Some("PMDG 737"));
        assert_eq!(name("PMDG 777-300ER"), Some("PMDG 777"));
        assert_eq!(name("iniBuilds A350-900"), Some("iniBuilds Airbus"));
        assert_eq!(name("Airbus A310-300"), Some("iniBuilds A310-300"));
        assert_eq!(name("Aerosoft CRJ 700"), Some("Aerosoft CRJ"));
        assert_eq!(name("Cessna Skyhawk G1000"), None);
        assert_eq!(name("Boeing 747-8i"), None);
    }

    #[test]
    fn every_command_is_known() {
        for a in ADDONS {
            for (c, acts) in a.acts {
                assert!(opentakeoff_core::commands::find(c).is_some(), "{}: {c}", a.name);
                assert!(!acts.is_empty(), "{}: {c}", a.name);
            }
            for d in a.dials {
                assert!(d.unit > 0.0 && d.burst >= 1, "{}", a.name);
            }
        }
    }

    #[test]
    fn overrides_state_only_when_alive() {
        let a = detect("Fenix A320").unwrap();
        let mut s = FlightState::default();
        assert!(!a.apply(|_| Some(0.0), &mut s), "zerowe okienko wysokości = profil nieczynny");
        let v: HashMap<&str, f64> = [("N_FCU_ALTITUDE", 12_000.0), ("N_FCU_HEADING", 270.0), ("N_FCU_SPEED", 0.78), ("N_FCU_VS", -800.0), ("I_FCU_AP2", 1.0)].into();
        s.autopilot.spd_kt = 250.0;
        assert!(a.apply(|k| Some(v.get(k).copied().unwrap_or(0.0)), &mut s));
        assert_eq!((s.autopilot.alt_ft, s.autopilot.hdg_deg, s.autopilot.vs_fpm), (12_000.0, 270.0, -800.0));
        assert_eq!(s.autopilot.spd_kt, 250.0, "liczba Macha nie nadpisuje węzłów");
        assert!(s.autopilot.master && !s.autopilot.athr);
    }

    #[test]
    fn window_digits_add_up() {
        let a = detect("Fokker 100").unwrap();
        let v: HashMap<&str, f64> = [("AFCAS_ALT_WINDOW_1", 2.0), ("AFCAS_ALT_WINDOW_2", 3.0), ("AFCAS_ALT_WINDOW_3", 5.0), ("AFCAS_HDG_WINDOW_1", -1.0), ("AFCAS_HDG_WINDOW_2", 9.0)].into();
        let mut s = FlightState::default();
        assert!(a.apply(|k| Some(v.get(k).copied().unwrap_or(0.0)), &mut s));
        assert_eq!((s.autopilot.alt_ft, s.autopilot.hdg_deg), (23_500.0, 90.0));
    }

    #[test]
    fn heading_turns_the_short_way() {
        assert_eq!(diff(F::Hdg, 10.0, 350.0), 20.0);
        assert_eq!(diff(F::Hdg, 350.0, 10.0), -20.0);
        assert_eq!(diff(F::Alt, 5000.0, 7000.0), -2000.0);
    }
}
