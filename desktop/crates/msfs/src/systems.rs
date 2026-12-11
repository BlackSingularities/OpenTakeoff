//! Dane stron systemów (ELEC, HYD, DOOR). Każda grupa zmiennych ma osobną definicję SimConnect,
//! więc zmienna nieznana w danej wersji symulatora wyłącza jedną stronę, a nie całą resztę danych.

use opentakeoff_core::proto::{r, SysItem, SystemsData};

const FIRST: u32 = 40_001;
const ELEC: usize = 0;
const HYD: usize = 1;
const DOOR: usize = 2;
/// FlyByWire A32NX i samoloty na jego bazie: własne zmienne lokalne (w innych samolotach same zera).
const FBW: usize = 3;

static GROUPS: [&[(&str, &str)]; 4] = [
    &[
        ("ELECTRICAL MAIN BUS VOLTAGE", "volts"),
        ("ELECTRICAL BATTERY VOLTAGE", "volts"),
        ("GENERAL ENG GENERATOR ACTIVE:1", "bool"),
        ("GENERAL ENG GENERATOR ACTIVE:2", "bool"),
        ("GENERAL ENG GENERATOR ACTIVE:3", "bool"),
        ("GENERAL ENG GENERATOR ACTIVE:4", "bool"),
        ("APU GENERATOR ACTIVE", "bool"),
        ("APU PCT RPM", "percent"),
        ("EXTERNAL POWER ON", "bool"),
    ],
    &[("ENG HYDRAULIC PRESSURE:1", "psi"), ("ENG HYDRAULIC PRESSURE:2", "psi"), ("ENG HYDRAULIC PRESSURE:3", "psi"), ("ENG HYDRAULIC PRESSURE:4", "psi")],
    &[
        ("EXIT OPEN:0", "percent"),
        ("EXIT OPEN:1", "percent"),
        ("EXIT OPEN:2", "percent"),
        ("EXIT OPEN:3", "percent"),
        ("EXIT OPEN:4", "percent"),
        ("EXIT OPEN:5", "percent"),
        ("EXIT OPEN:6", "percent"),
        ("EXIT OPEN:7", "percent"),
        ("EXIT TYPE:0", "enum"),
        ("EXIT TYPE:1", "enum"),
        ("EXIT TYPE:2", "enum"),
        ("EXIT TYPE:3", "enum"),
        ("EXIT TYPE:4", "enum"),
        ("EXIT TYPE:5", "enum"),
        ("EXIT TYPE:6", "enum"),
        ("EXIT TYPE:7", "enum"),
    ],
    &[
        ("L:A32NX_HYD_GREEN_SYSTEM_1_SECTION_PRESSURE", "number"),
        ("L:A32NX_HYD_BLUE_SYSTEM_1_SECTION_PRESSURE", "number"),
        ("L:A32NX_HYD_YELLOW_SYSTEM_1_SECTION_PRESSURE", "number"),
        ("L:A32NX_ELEC_AC_1_BUS_IS_POWERED", "number"),
        ("L:A32NX_ELEC_AC_2_BUS_IS_POWERED", "number"),
        ("L:A32NX_ELEC_AC_ESS_BUS_IS_POWERED", "number"),
        ("L:A32NX_ELEC_DC_1_BUS_IS_POWERED", "number"),
        ("L:A32NX_ELEC_DC_2_BUS_IS_POWERED", "number"),
        ("L:A32NX_ELEC_DC_ESS_BUS_IS_POWERED", "number"),
        ("L:A32NX_ELEC_BAT_1_POTENTIAL", "number"),
        ("L:A32NX_ELEC_BAT_2_POTENTIAL", "number"),
        ("L:A32NX_ELEC_ENG_GEN_1_POTENTIAL", "number"),
        ("L:A32NX_ELEC_ENG_GEN_2_POTENTIAL", "number"),
        ("L:A32NX_ELEC_APU_GEN_1_POTENTIAL", "number"),
        ("L:A32NX_ELEC_EXT_PWR_POTENTIAL", "number"),
    ],
];

/// Grupy do zamówienia po połączeniu: (definicja i żądanie, zmienne).
pub fn groups() -> impl Iterator<Item = (u32, &'static [(&'static str, &'static str)])> {
    GROUPS.iter().enumerate().map(|(i, g)| (FIRST + i as u32, *g))
}

#[derive(Default)]
pub struct Systems {
    values: [Vec<f64>; 4],
    /// Samolot choć raz pokazał napięcie / ciśnienie – dopiero wtedy strona jest prawdziwa.
    elec: bool,
    hyd: bool,
}

fn item(name: String, value: f64, unit: &str, on: bool) -> SysItem {
    SysItem { name, value: r(value, 0), unit: unit.into(), on }
}

impl Systems {
    /// Dane z symulatora; false – żądanie nie dotyczy systemów.
    pub fn receive(&mut self, request: u32, body: &[u8]) -> bool {
        let Some(g) = request.checked_sub(FIRST).map(|i| i as usize).filter(|i| *i < GROUPS.len()) else { return false };
        if body.len() == GROUPS[g].len() * 8 {
            self.values[g] = body.chunks_exact(8).map(|b| f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])).collect();
            self.elec |= self.get(ELEC, 0) > 5.0 || self.get(ELEC, 1) > 5.0;
            self.hyd |= self.values[HYD].iter().any(|v| *v > 100.0) || self.fbw();
        }
        true
    }

    fn get(&self, g: usize, i: usize) -> f64 {
        self.values[g].get(i).copied().unwrap_or(0.0)
    }

    fn fbw(&self) -> bool {
        self.values[FBW].iter().any(|v| *v > 0.5)
    }

    pub fn data(&self, engines: usize) -> SystemsData {
        let mut d = SystemsData::default();
        let n = engines.clamp(1, 4);
        if self.fbw() {
            for (i, name) in ["GREEN", "BLUE", "YELLOW"].iter().enumerate() {
                d.hyd.push(item(name.to_string(), self.get(FBW, i), "PSI", true));
            }
            let on = |i: usize| self.get(FBW, i) > 0.5;
            for (i, name) in [(3, "AC 1"), (5, "AC ESS"), (4, "AC 2"), (6, "DC 1"), (8, "DC ESS"), (7, "DC 2")] {
                d.elec.push(item(name.into(), 0.0, "", on(i)));
            }
            for (i, name, min) in [(9, "BAT 1", 20.0), (10, "BAT 2", 20.0), (11, "GEN 1", 100.0), (12, "GEN 2", 100.0), (13, "APU GEN", 100.0), (14, "EXT PWR", 100.0)] {
                let v = self.get(FBW, i);
                d.elec.push(item(name.into(), v, "V", v > min));
            }
        } else {
            if self.hyd {
                for i in 0..n {
                    d.hyd.push(item(format!("ENG {}", i + 1), self.get(HYD, i), "PSI", true));
                }
            }
            if self.elec {
                let (bus, bat) = (self.get(ELEC, 0), self.get(ELEC, 1));
                d.elec.push(item("BAT".into(), bat, "V", bat > 10.0));
                d.elec.push(item("DC BUS".into(), bus, "V", bus > 10.0));
                d.elec.push(item("EXT PWR".into(), 0.0, "", self.get(ELEC, 8) > 0.5));
                for i in 0..n {
                    d.elec.push(item(format!("GEN {}", i + 1), 0.0, "", self.get(ELEC, 2 + i) > 0.5));
                }
                if self.get(ELEC, 7) > 1.0 {
                    d.elec.push(item("APU GEN".into(), 0.0, "", self.get(ELEC, 6) > 0.5));
                }
            }
        }
        if !self.values[DOOR].is_empty() {
            // Na liście tylko otwarte – symulator nie mówi, ile drzwi samolot naprawdę ma
            let open = (0..8)
                .filter(|i| self.get(DOOR, *i) > 2.0)
                .map(|i| {
                    let kind = match self.get(DOOR, 8 + i) as i32 {
                        1 => "CARGO",
                        2 => "EMER EXIT",
                        _ => "DOOR",
                    };
                    item(format!("{kind} {}", i + 1), self.get(DOOR, i), "%", true)
                })
                .collect();
            d.doors = Some(open);
        }
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(v: &[f64]) -> Vec<u8> {
        v.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    #[test]
    fn pages_only_with_data() {
        let mut s = Systems::default();
        assert!(!s.receive(1, &[]));
        assert!(s.receive(FIRST + HYD as u32, &bytes(&[0.0; 4])));
        let d = s.data(2);
        assert!(d.hyd.is_empty() && d.elec.is_empty() && d.doors.is_none());
        s.receive(FIRST + HYD as u32, &bytes(&[3000.0, 2950.0, 0.0, 0.0]));
        s.receive(FIRST, &bytes(&[28.0, 25.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        let mut doors = [0.0; 16];
        doors[2] = 100.0;
        doors[10] = 1.0;
        s.receive(FIRST + DOOR as u32, &bytes(&doors));
        let d = s.data(2);
        assert_eq!(d.hyd.len(), 2);
        assert_eq!(d.elec.len(), 5);
        assert!(d.elec[3].on && !d.elec[4].on);
        assert_eq!(d.doors.unwrap()[0].name, "CARGO 3");
    }
}
