//! Zapowiedzi głosowe: wysokości na podejściu, „Retard”, ostrzeżenia (przeciągnięcie, prędkość) i czytanie
//! checklist. Mówi głos Windows (SAPI) w osobnym wątku, więc okno nie czeka na koniec zdania.
//! Zapowiedzi lotnicze są po angielsku jak w telefonie, checklisty – w języku swojej treści.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use crossbeam_channel::{unbounded, Sender};
use opentakeoff_core::log;
use opentakeoff_core::proto::FlightState;
use slint::ComponentHandle;

use crate::app::{state, ui};
use crate::avionics::data::DisplayStyle;
use crate::*;

/// Wysokości nad ziemią (ft), od najwyższej.
const HEIGHTS: [i32; 10] = [2500, 1000, 500, 200, 100, 50, 40, 30, 20, 10];
/// Uzbrojenie „Retard” – dopiero na podejściu, odbicie od pasa nie powtarza zapowiedzi.
const RETARD_ARM_FT: f64 = 50.0;
/// Ostrzeżenie powtarza się, dopóki trwa.
const WARN_EVERY: Duration = Duration::from_secs(3);

// ---------- logika ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Call {
    Height(i32),
    Retard,
    Eighty,
    PositiveRate,
    Stall,
    Overspeed,
}

impl Call {
    fn text(self) -> String {
        match self {
            // „Twenty five hundred” – SAPI czyta 2500 jako „two thousand five hundred”
            Call::Height(2500) => "twenty five hundred".into(),
            Call::Height(h) => h.to_string(),
            Call::Retard => "retard".into(),
            Call::Eighty => "eighty knots".into(),
            Call::PositiveRate => "positive rate".into(),
            Call::Stall => "stall, stall".into(),
            Call::Overspeed => "overspeed".into(),
        }
    }
    fn warning(self) -> bool {
        matches!(self, Call::Stall | Call::Overspeed)
    }
}

#[derive(Default)]
struct Logic {
    agl: Option<f64>,
    ias: f64,
    ground: bool,
    retard: bool,
    /// Czeka na „positive rate” po oderwaniu.
    lifted: bool,
    last_warn: Option<Instant>,
}

fn height(s: &FlightState) -> f64 {
    s.avionics.as_ref().map(|a| a.radio_alt_ft).filter(|v| *v > 0.0).unwrap_or(s.position.alt_agl_ft)
}

impl Logic {
    fn update(&mut self, s: &FlightState, now: Instant) -> Vec<Call> {
        let mut out = Vec::new();
        if s.aircraft.paused || (s.position.lat == 0.0 && s.position.lon == 0.0) {
            return out;
        }
        let (agl, ias, vs, ground) = (height(s), s.speed.ias_kt, s.speed.vs_fpm, s.aircraft.on_ground);
        let Some(last) = self.agl else {
            self.agl = Some(agl);
            self.ias = ias;
            self.ground = ground;
            return out;
        };
        // Przeskok (nowy lot, teleport) – nic nie mówimy
        if (agl - last).abs() > 400.0 {
            *self = Logic { agl: Some(agl), ias, ground, ..Default::default() };
            return out;
        }
        if ground {
            if self.retard {
                self.retard = false;
                out.push(Call::Retard);
            }
            self.lifted = false;
            if self.ias < 80.0 && ias >= 80.0 {
                out.push(Call::Eighty);
            }
        } else {
            if self.ground {
                self.lifted = true;
            }
            if self.lifted && vs > 300.0 && agl > 30.0 {
                self.lifted = false;
                out.push(Call::PositiveRate);
            }
            if agl > RETARD_ARM_FT {
                self.retard = true;
            }
            // Airbus mówi „Retard” przy 20 ft, pozostali tuż nad pasem
            let at = if DisplayStyle::detect(s) == DisplayStyle::Airbus { 18.0 } else { 8.0 };
            if self.retard && agl <= at && agl < last {
                self.retard = false;
                out.push(Call::Retard);
            } else if vs < -100.0 {
                if let Some(h) = HEIGHTS.iter().rev().find(|h| last > **h as f64 && agl <= **h as f64) {
                    out.push(Call::Height(*h));
                }
            }
            if let Some(a) = &s.avionics {
                if self.last_warn.is_none_or(|t| now - t >= WARN_EVERY) {
                    // Czujnik przeciągnięcia bywa włączony tuż po oderwaniu i przy wytrzymaniu nad pasem
                    let warn = if a.stall_warning && agl > 50.0 {
                        Some(Call::Stall)
                    } else if a.overspeed_warning {
                        Some(Call::Overspeed)
                    } else {
                        None
                    };
                    if let Some(w) = warn {
                        self.last_warn = Some(now);
                        out.push(w);
                    }
                }
            }
        }
        self.agl = Some(agl);
        self.ias = ias;
        self.ground = ground;
        out
    }
}

// ---------- mowa ----------

struct Say {
    text: String,
    /// LANGID głosu: 409 angielski, 415 polski, C0A hiszpański.
    lang: &'static str,
    urgent: bool,
    volume: u16,
}

thread_local! {
    static LOGIC: RefCell<Logic> = RefCell::new(Logic::default());
    static VOICE: RefCell<Option<Sender<Say>>> = const { RefCell::new(None) };
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn voice_thread(rx: crossbeam_channel::Receiver<Say>) {
    use windows::core::HSTRING;
    use windows::Win32::Media::Speech::{ISpVoice, SpVoice, SPF_ASYNC, SPF_IS_XML, SPF_PURGEBEFORESPEAK};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let voice: ISpVoice = match CoCreateInstance(&SpVoice, None, CLSCTX_ALL) {
            Ok(v) => v,
            Err(e) => {
                log::warn(&format!("Zapowiedzi głosowe: {e}"));
                return;
            }
        };
        while let Ok(s) = rx.recv() {
            let _ = voice.SetVolume(s.volume.min(100));
            let mut flags = SPF_ASYNC.0 | SPF_IS_XML.0;
            if s.urgent {
                flags |= SPF_PURGEBEFORESPEAK.0;
            }
            let xml = HSTRING::from(format!("<lang langid=\"{}\">{}</lang>", s.lang, escape(&s.text)));
            // Bez głosu w danym języku SAPI odrzuca znacznik – wtedy zwykły tekst domyślnym głosem
            if voice.Speak(&xml, flags as u32, None).is_err() {
                let _ = voice.Speak(&HSTRING::from(escape(&s.text)), flags as u32, None);
            }
        }
    }
}

fn say(text: String, lang: &'static str, urgent: bool) {
    let volume = state().borrow().s.voice_volume.clamp(10, 100) as u16;
    VOICE.with(|v| {
        let mut v = v.borrow_mut();
        let tx = v.get_or_insert_with(|| {
            let (tx, rx) = unbounded();
            let _ = std::thread::Builder::new().name("voice".into()).spawn(move || voice_thread(rx));
            tx
        });
        let _ = tx.send(Say { text, lang, urgent, volume });
    });
}

/// Czyta pozycję checklisty, gdy czytanie jest włączone. `english` – treść tylko po angielsku.
pub fn say_checklist(text: &str, english: bool) {
    if !state().borrow().s.voice_checklists {
        return;
    }
    let lang = match opentakeoff_core::lang::current() {
        _ if english => "409",
        "pl" => "415",
        "es" => "C0A",
        _ => "409",
    };
    // Wersaliki SAPI literuje – zostają tylko skróty (do 3 liter)
    let words: Vec<String> = text.split_whitespace().map(|w| if w.chars().count() > 3 && !w.chars().any(char::is_lowercase) { w.to_lowercase() } else { w.to_string() }).collect();
    say(words.join(" "), lang, false);
}

/// Co 100 ms z okna głównego.
pub fn tick() {
    let (alts, warns, src) = {
        let st = state();
        let b = st.borrow();
        (b.s.voice_callouts, b.s.voice_warnings, b.host.source())
    };
    if !alts && !warns {
        return;
    }
    let snap = if src.is_connected() { src.snapshot() } else { None };
    let Some(s) = snap else {
        LOGIC.with(|l| *l.borrow_mut() = Logic::default());
        return;
    };
    let calls = LOGIC.with(|l| l.borrow_mut().update(&s, Instant::now()));
    for c in calls {
        if if c.warning() { warns } else { alts } {
            say(c.text(), "409", c.warning() || c == Call::Retard);
        }
    }
}

pub fn publish() {
    let Some(u) = ui() else { return };
    let app = u.global::<App>();
    let st = state();
    let b = st.borrow();
    app.set_voice_callouts(b.s.voice_callouts);
    app.set_voice_warnings(b.s.voice_warnings);
    app.set_voice_checklists(b.s.voice_checklists);
    app.set_voice_volume(b.s.voice_volume);
}

pub fn cmd(id: &str, arg: &str) -> bool {
    if id == "voice-test" {
        say("one hundred, fifty, thirty, twenty, retard".into(), "409", true);
        return true;
    }
    {
        let st = state();
        let mut b = st.borrow_mut();
        let on = arg == "1";
        match id {
            "voice-callouts" => b.s.voice_callouts = on,
            "voice-warnings" => b.s.voice_warnings = on,
            "voice-checklists" => b.s.voice_checklists = on,
            "voice-volume" => b.s.voice_volume = arg.parse::<i32>().unwrap_or(100).clamp(10, 100),
            _ => return false,
        }
        b.s.save();
    }
    publish();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(agl: f64, vs: f64, ias: f64, ground: bool) -> FlightState {
        let mut s = FlightState::default();
        s.position.lat = 52.0;
        s.position.lon = 21.0;
        s.position.alt_agl_ft = agl;
        s.speed.vs_fpm = vs;
        s.speed.ias_kt = ias;
        s.aircraft.on_ground = ground;
        s
    }

    #[test]
    fn approach() {
        let mut l = Logic::default();
        let t = Instant::now();
        let mut calls = Vec::new();
        let mut agl = 1200.0;
        while agl > 0.0 {
            calls.extend(l.update(&st(agl, -700.0, 130.0, false), t));
            agl -= 2.0;
        }
        calls.extend(l.update(&st(0.0, -100.0, 120.0, true), t));
        use Call::*;
        assert_eq!(calls, vec![Height(1000), Height(500), Height(200), Height(100), Height(50), Height(40), Height(30), Height(20), Height(10), Retard]);
    }

    #[test]
    fn takeoff() {
        let mut l = Logic::default();
        let t = Instant::now();
        let mut calls = Vec::new();
        for i in 0..70 {
            calls.extend(l.update(&st(0.0, 0.0, i as f64 * 2.0, true), t));
        }
        for i in 0..40 {
            calls.extend(l.update(&st(i as f64 * 5.0, 1500.0, 150.0, false), t));
        }
        assert_eq!(calls, vec![Call::Eighty, Call::PositiveRate]);
    }

    #[test]
    fn warnings_repeat() {
        let mut l = Logic::default();
        let t = Instant::now();
        let mut s = st(3000.0, -500.0, 100.0, false);
        s.avionics = Some(opentakeoff_core::proto::AvionicsData { stall_warning: true, ..Default::default() });
        l.update(&s, t);
        assert_eq!(l.update(&s, t), vec![Call::Stall]);
        assert!(l.update(&s, t + Duration::from_secs(1)).is_empty());
        assert_eq!(l.update(&s, t + Duration::from_secs(4)), vec![Call::Stall]);
    }
}
