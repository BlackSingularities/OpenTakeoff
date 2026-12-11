//! Faza lotu dla checklist: z kolejnych stanów wychodzi, kiedy pokazać następną listę.

use std::time::{Duration, Instant};

use opentakeoff_core::proto::FlightState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    #[default]
    Cold,
    BeforeStart,
    Started,
    Taxi,
    LineUp,
    Climb,
    Cruise,
    Descent,
    Approach,
    Landing,
    AfterLanding,
    Shutdown,
}

impl Phase {
    /// Lista pasująca do fazy. `names` – nazwy list małymi literami (wersje językowe w osobnych wierszach);
    /// `^` na początku wzorca = od początku nazwy.
    pub fn find(self, names: &[String]) -> Option<usize> {
        let patterns: &[&str] = match self {
            Phase::Cold => return None,
            Phase::BeforeStart => &["^before start", "^przed uruchomieniem"],
            Phase::Started => &["^after start", "^before taxi", "^po uruchomieniu", "^przed kołowaniem"],
            Phase::Taxi => &["^taxi", "^kołowanie", "/ taxi"],
            Phase::LineUp => &["^line up", "^before takeoff", "^przed startem"],
            Phase::Climb => &["^after takeoff", "^po starcie", "^climb", "^wznoszenie"],
            Phase::Cruise => &["cruise", "przelot"],
            Phase::Descent => &["descent", "zniżanie"],
            Phase::Approach => &["^approach", "^podejście", "before landing", "przed lądowaniem"],
            Phase::Landing => &["^landing", "^lądowanie"],
            Phase::AfterLanding => &["^after landing", "^po lądowaniu", "^po wylądowaniu"],
            Phase::Shutdown => &["shutdown", "parking", "wyłączenie", "postój"],
        };
        patterns.iter().find_map(|p| {
            names.iter().position(|n| {
                n.lines().any(|l| match p.strip_prefix('^') {
                    Some(start) => l.trim().starts_with(start),
                    None => l.contains(p),
                })
            })
        })
    }
}

#[derive(Debug, PartialEq)]
pub enum Change {
    None,
    Forward(Phase),
    /// Cofnięcie: odejście, krąg albo kolejny lot.
    Back(Phase),
}

#[derive(Default)]
pub struct Tracker {
    phase: Phase,
    flown: bool,
    strobe: Option<bool>,
    max_alt: f64,
    /// Od kiedy trwa bieżąca tendencja: (tendencja, początek).
    trend: Option<(i8, Instant)>,
}

impl Tracker {
    pub fn update(&mut self, s: &FlightState, engines: usize, now: Instant) -> Change {
        if s.aircraft.paused || (s.position.lat == 0.0 && s.position.lon == 0.0) {
            return Change::None;
        }
        let old = self.phase;
        let new = self.next(s, engines, now);
        if new == old {
            return Change::None;
        }
        self.phase = new;
        if new < old {
            Change::Back(new)
        } else {
            Change::Forward(new)
        }
    }

    fn next(&mut self, s: &FlightState, engines: usize, now: Instant) -> Phase {
        use Phase::*;
        let strobe_on = s.lights.strobe && self.strobe == Some(false);
        self.strobe = Some(s.lights.strobe);
        let (gs, vs, alt, agl) = (s.speed.gs_kt, s.speed.vs_fpm, s.position.alt_msl_ft, s.position.alt_agl_ft);
        if s.aircraft.on_ground {
            self.max_alt = alt;
            if self.flown {
                // Szybowiec i samolot bez danych o silnikach też kończą lot na postoju
                return if gs >= 40.0 {
                    self.phase
                } else if engines == 0 && gs < 1.0 {
                    Shutdown
                } else if self.phase == Shutdown {
                    self.flown = false;
                    Started
                } else {
                    AfterLanding
                };
            }
            let now_phase = if engines == 0 {
                if s.lights.beacon {
                    BeforeStart
                } else {
                    Cold
                }
            } else if gs > 3.0 {
                Taxi
            } else {
                Started
            };
            if strobe_on && self.phase == Taxi {
                return LineUp;
            }
            return self.phase.max(now_phase);
        }
        self.flown = true;
        self.max_alt = self.max_alt.max(alt);
        let trend = if vs > 250.0 {
            1
        } else if vs < -250.0 {
            -1
        } else {
            0
        };
        let held = match self.trend {
            Some((t, since)) if t == trend => now - since,
            _ => {
                self.trend = Some((trend, now));
                Duration::ZERO
            }
        };
        let secs = held.as_secs();
        match self.phase {
            // Od razu po oderwaniu; po lądowaniu – krąg
            p if p < Climb || p >= AfterLanding => {
                self.max_alt = alt;
                if agl > 200.0 || p < Climb {
                    Climb
                } else {
                    p
                }
            }
            Climb if trend == 0 && secs >= 90 && agl > 1500.0 => Cruise,
            Climb | Cruise | Descent if trend == -1 && secs >= 8 && agl < 4000.0 && self.max_alt - alt > 200.0 => Approach,
            Climb | Cruise if trend == -1 && secs >= 20 && self.max_alt - alt > 1000.0 => Descent,
            Descent if trend == 1 && secs >= 60 => Climb,
            Approach if trend == -1 && agl < 2000.0 && s.controls.gear_down => Landing,
            Approach | Landing if trend == 1 && secs >= 12 => {
                self.max_alt = alt;
                Climb
            }
            p => p,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(ground: bool, gs: f64, vs: f64, alt: f64) -> FlightState {
        let mut s = FlightState::default();
        s.position.lat = 52.0;
        s.position.lon = 21.0;
        s.position.alt_msl_ft = alt;
        s.position.alt_agl_ft = alt;
        s.speed.gs_kt = gs;
        s.speed.vs_fpm = vs;
        s.aircraft.on_ground = ground;
        s.controls.gear_down = alt < 2500.0;
        s
    }

    #[test]
    fn whole_flight() {
        let mut t = Tracker::default();
        let start = Instant::now();
        let mut sec = 0u64;
        let mut seen = Vec::new();
        let mut run = |t: &mut Tracker, s: &FlightState, engines: usize, n: u64| {
            for _ in 0..n {
                sec += 1;
                match t.update(s, engines, start + Duration::from_secs(sec)) {
                    Change::Forward(p) | Change::Back(p) => seen.push(p),
                    Change::None => {}
                }
            }
        };
        run(&mut t, &st(true, 0.0, 0.0, 0.0), 0, 5);
        run(&mut t, &st(true, 0.0, 0.0, 0.0), 2, 5);
        run(&mut t, &st(true, 12.0, 0.0, 0.0), 2, 5);
        let mut lit = st(true, 12.0, 0.0, 0.0);
        lit.lights.strobe = true;
        run(&mut t, &lit, 2, 2);
        for i in 1..50 {
            run(&mut t, &st(false, 250.0, 2000.0, i as f64 * 200.0), 2, 1);
        }
        run(&mut t, &st(false, 300.0, 0.0, 10_000.0), 2, 120);
        for i in 0..50 {
            run(&mut t, &st(false, 250.0, -1500.0, 10_000.0 - i as f64 * 200.0), 2, 1);
        }
        run(&mut t, &st(true, 100.0, -100.0, 0.0), 2, 2);
        run(&mut t, &st(true, 20.0, 0.0, 0.0), 2, 2);
        run(&mut t, &st(true, 0.0, 0.0, 0.0), 0, 2);
        use Phase::*;
        assert_eq!(seen, vec![Started, Taxi, LineUp, Climb, Cruise, Descent, Approach, Landing, AfterLanding, Shutdown]);
    }
}
