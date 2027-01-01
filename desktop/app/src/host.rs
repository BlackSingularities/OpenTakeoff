//! Składa wszystko razem: serwer dla telefonów, rozgłaszanie, źródło danych (MSFS, X-Plane, drugi komputer
//! z OpenTakeoff albo symulacja),
//! zapis lotów na komputerze i dziennik z synchronizacją. Działa w tle niezależnie od okna.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use opentakeoff_core::aero::airports;
use opentakeoff_core::aero::weather::WeatherClient;
use opentakeoff_core::axes::AxisController;
use opentakeoff_core::discovery::{local_addresses, Discovery};
use opentakeoff_core::lang::tr;
use opentakeoff_core::logbook::recorder::Recorder;
use opentakeoff_core::logbook::{FlightLog, LogbookStore};
use opentakeoff_core::navdata::NavDataService;
use opentakeoff_core::pairing::Pairing;
use opentakeoff_core::proto::{self, FlightState, WEBSOCKET_PORT};
use opentakeoff_core::remote::RemoteSource;
use opentakeoff_core::server::LinkServer;
use opentakeoff_core::simulation::SimulationSource;
use opentakeoff_core::source::{unix_ms, FlightSource};
use opentakeoff_core::xplane::{AutoSource, XPlaneSource};
use opentakeoff_core::{log, paths, trf};
use opentakeoff_msfs::MsfsSource;
use parking_lot::{Mutex, RwLock};

/// Zdarzenia dla okna (komunikaty).
#[derive(Clone, Debug)]
pub enum HostEvent {
    FlightSaved(String, String),
    FlightDiscarded,
    /// Drugi komputer wydał token (pusty – unieważniony): zapis w ustawieniach.
    RemoteToken(String),
    /// Dziennik zsynchronizowany z komputerem z symulatorem: (odebrane, wysłane, usunięte).
    RemoteSynced(usize, usize, usize),
}

/// Punkt śladu na mapie „Na żywo” (także bez nagrywania).
#[derive(Clone, Copy, Debug)]
pub struct LivePoint {
    pub lat: f64,
    pub lon: f64,
    pub alt: i32,
}

pub struct Host {
    pub pairing: Arc<Pairing>,
    pub axes: Arc<AxisController>,
    pub server: LinkServer,
    pub nav: Arc<NavDataService>,
    pub logbook: Arc<LogbookStore>,
    pub weather: Arc<WeatherClient>,
    source: RwLock<Arc<dyn FlightSource>>,
    msfs: Mutex<Option<Arc<MsfsSource>>>,
    pub simulation: AtomicBool,
    /// Symulator: 0 automatycznie (MSFS albo X-Plane), 1 tylko MSFS, 2 tylko X-Plane, 3 drugi komputer.
    pub sim_kind: AtomicI64,
    xplane_host: Mutex<String>,
    /// Drugi komputer z symulatorem i OpenTakeoff: adres, kod parowania (tylko do pierwszego połączenia)
    /// i token; nowy token od tamtego komputera czeka w `remote_new_token` na zapis w ustawieniach.
    remote: Mutex<(String, String, String)>,
    remote_new_token: Arc<Mutex<Option<String>>>,
    /// Bieżące źródło „drugi komputer” (dziennik synchronizuje się z tamtym komputerem, nie nagrywamy tutaj).
    remote_src: Mutex<Option<Arc<RemoteSource>>>,
    remote_syncing: Arc<AtomicBool>,
    _discovery: Mutex<Option<Discovery>>,
    recorder: Mutex<Recorder>,
    pub record_enabled: AtomicBool,
    pub link_ok: AtomicBool,
    /// Serwer telefonów i źródło danych działają (program ma dostęp).
    active: AtomicBool,
    look: AtomicI64,
    events: Mutex<Vec<HostEvent>>,
    live: Mutex<Vec<LivePoint>>,
    last: Mutex<Option<FlightState>>,
    status_key: Mutex<String>,
}

fn version() -> &'static str {
    opentakeoff_core::version()
}

fn log_line(s: String) {
    log::info(&s);
}

impl Host {
    #[allow(clippy::too_many_arguments)]
    pub fn start(simulation: bool, sim_kind: i64, xplane_host: &str, remote: (&str, &str), look_sensitivity: i32, record: bool, interval_ms: i64, active: bool) -> Arc<Host> {
        let pairing = Arc::new(Pairing::new(Some(paths::config().join("devices.json"))));
        let axes = Arc::new(AxisController::default());
        let nav = Arc::new(NavDataService::new());
        let logbook = LogbookStore::open(paths::logbook());
        let server = LinkServer::new(pairing.clone(), axes.clone(), nav.clone(), version(), Arc::new(log_line));
        server.set_sync(logbook.clone());
        server.set_web(crate::web::pages());
        server.set_checklists(crate::checklists::link());
        let mut rec = Recorder::new(
            Box::new(|lat, lon| airports::db().map(|d| d.runways_near(lat, lon)).unwrap_or_default()),
            Box::new(|lat, lon| airports::db().and_then(|d| d.nearest(lat, lon).map(|a| a.ident.clone()))),
        );
        rec.interval_ms = interval_ms;
        let placeholder: Arc<dyn FlightSource> = Arc::new(SimulationSource::new(axes.clone()));
        let host = Arc::new(Host {
            pairing,
            axes,
            server,
            nav,
            logbook,
            weather: Arc::new(WeatherClient::new()),
            source: RwLock::new(placeholder),
            msfs: Mutex::new(None),
            simulation: AtomicBool::new(simulation),
            sim_kind: AtomicI64::new(sim_kind.clamp(0, 3)),
            xplane_host: Mutex::new(xplane_host.to_string()),
            remote: Mutex::new((remote.0.to_string(), String::new(), remote.1.to_string())),
            remote_new_token: Arc::new(Mutex::new(None)),
            remote_src: Mutex::new(None),
            remote_syncing: Arc::new(AtomicBool::new(false)),
            _discovery: Mutex::new(None),
            recorder: Mutex::new(rec),
            record_enabled: AtomicBool::new(record),
            link_ok: AtomicBool::new(true),
            active: AtomicBool::new(false),
            look: AtomicI64::new(look_sensitivity as i64),
            events: Mutex::new(Vec::new()),
            live: Mutex::new(Vec::new()),
            last: Mutex::new(None),
            status_key: Mutex::new(String::new()),
        });
        // Lot przerwany zamknięciem programu – szkic trafia do dziennika
        if let Some(draft) = host.logbook.take_draft() {
            if draft.track.len() > 1 {
                log::info("Odzyskano lot przerwany zamknięciem programu");
                host.logbook.put(draft, "pc");
            }
        }
        if active {
            host.activate();
        }
        let h = host.clone();
        let _ = std::thread::Builder::new().name("host".into()).spawn(move || h.run());
        host
    }

    /// Włącza serwer telefonów, rozgłaszanie i źródło danych (program odblokowany). Drugie wywołanie nic nie robi.
    pub fn activate(self: &Arc<Self>) {
        if self.active.swap(true, Ordering::SeqCst) {
            return;
        }
        // 47810 bywa zajęty (drugi program) albo zarezerwowany przez Windows (Hyper-V/WSL: „excludedportrange”,
        // błąd 10013) – wtedy kolejne porty, na końcu dowolny wolny. Telefon bierze port z ogłoszenia UDP.
        let candidates = (WEBSOCKET_PORT..WEBSOCKET_PORT + 10).chain(std::iter::once(0));
        let mut last_err = None;
        for p in candidates {
            match self.server.start(p) {
                Ok(bound) => {
                    if bound != WEBSOCKET_PORT {
                        log::warn(&trf!("Port {port} niedostępny – serwer telefonów działa na porcie {bound}", port = WEBSOCKET_PORT));
                    }
                    last_err = None;
                    break;
                }
                Err(e) => last_err = Some(e),
            }
        }
        if let Some(e) = last_err {
            self.link_ok.store(false, Ordering::SeqCst);
            log::error(&trf!("Port {port} zajęty – telefony nie połączą się: {e}", port = WEBSOCKET_PORT));
        }
        let weak = Arc::downgrade(self);
        *self._discovery.lock() = Some(Discovery::start(move || {
            let (src, port) = match weak.upgrade() {
                Some(h) => (h.server.source_name(), h.server.port()),
                None => ("none", WEBSOCKET_PORT),
            };
            // Port 0 = serwer nie wystartował (port zajęty): nie zapraszaj telefonów pod martwy adres
            if port == 0 {
                return None;
            }
            let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
            Some(proto::announce(version(), &host, port, &local_addresses(), src))
        }));
        self.switch_source(self.simulation.load(Ordering::SeqCst));
        log::info(&trf!("Rozgłaszanie na UDP {port}", port = proto::DISCOVERY_PORT));
    }

    /// Utrata dostępu: zapisuje trwający lot w dzienniku, potem gasi źródło danych i serwer telefonów.
    pub fn suspend(&self) {
        if !self.active.swap(false, Ordering::SeqCst) {
            return;
        }
        let unfinished = {
            let mut r = self.recorder.lock();
            if r.recording { r.finish(unix_ms()) } else { None }
        };
        if unfinished.is_some() {
            self.finished(unfinished);
        }
        self.source().stop();
        let idle: Arc<dyn FlightSource> = Arc::new(SimulationSource::new(self.axes.clone()));
        *self.source.write() = idle;
        *self.msfs.lock() = None;
        *self.remote_src.lock() = None;
        self.server.set_source(None);
        *self._discovery.lock() = None;
        self.server.stop();
        self.live.lock().clear();
        *self.last.lock() = None;
        self.logbook.save_now();
    }

    pub fn source(&self) -> Arc<dyn FlightSource> {
        self.source.read().clone()
    }

    /// MSFS albo tryb symulacji.
    pub fn switch_source(&self, simulation: bool) {
        let old = self.source.read().clone();
        old.stop();
        self.simulation.store(simulation, Ordering::SeqCst);
        let kind = self.sim_kind.load(Ordering::SeqCst);
        let msfs = || {
            let m = Arc::new(MsfsSource::new(self.axes.clone(), Arc::new(log_line)));
            m.set_look_counts_per_degree(8.0 * self.look.load(Ordering::SeqCst) as f64 / 100.0);
            *self.msfs.lock() = Some(m.clone());
            m
        };
        *self.remote_src.lock() = None;
        let src: Arc<dyn FlightSource> = if simulation {
            *self.msfs.lock() = None;
            Arc::new(SimulationSource::new(self.axes.clone()))
        } else if kind == 3 {
            *self.msfs.lock() = None;
            let (addr, code, token) = self.remote.lock().clone();
            let cell = self.remote_new_token.clone();
            let r = Arc::new(RemoteSource::new(self.axes.clone(), &addr, &code, &token, Arc::new(move |t: &str| *cell.lock() = Some(t.to_string()))));
            *self.remote_src.lock() = Some(r.clone());
            r
        } else if kind == 2 {
            *self.msfs.lock() = None;
            Arc::new(XPlaneSource::new(self.axes.clone(), &self.xplane_host.lock()))
        } else if kind == 1 {
            msfs()
        } else {
            let m: Arc<dyn FlightSource> = msfs();
            let x = Arc::new(XPlaneSource::new(self.axes.clone(), &self.xplane_host.lock()));
            Arc::new(AutoSource::new(m, x))
        };
        src.start();
        *self.source.write() = src.clone();
        self.server.set_source(Some(src));
        self.nav.clear();
        self.live.lock().clear();
        log::info(if simulation {
            tr("Tryb symulacji włączony")
        } else {
            match kind {
                1 => tr("Źródło danych: MSFS"),
                2 => tr("Źródło danych: X-Plane"),
                3 => tr("Źródło danych: drugi komputer z OpenTakeoff"),
                _ => tr("Źródło danych: MSFS albo X-Plane (automatycznie)"),
            }
        });
    }

    /// Drugi komputer: adres i kod parowania (pusty – zostaje zapamiętany token); przełącza źródło,
    /// gdy wybrany jest drugi komputer. Nowy adres unieważnia token poprzedniego komputera.
    pub fn set_remote(&self, address: &str, code: &str) -> bool {
        {
            let mut r = self.remote.lock();
            let address = address.trim().to_string();
            let changed = r.0 != address;
            if changed {
                r.2.clear();
                *self.remote_new_token.lock() = Some(String::new());
            }
            r.0 = address;
            r.1 = code.trim().to_string();
        }
        let active = !self.simulation.load(Ordering::SeqCst) && self.sim_kind.load(Ordering::SeqCst) == 3;
        if active {
            self.switch_source(false);
        }
        active
    }

    /// Wybór symulatora (0 auto, 1 MSFS, 2 X-Plane, 3 drugi komputer) i adres komputera z X-Plane; przełącza źródło.
    pub fn set_sim(&self, kind: i64, xplane_host: &str) {
        self.sim_kind.store(kind.clamp(0, 3), Ordering::SeqCst);
        *self.xplane_host.lock() = xplane_host.to_string();
        if !self.simulation.load(Ordering::SeqCst) {
            self.switch_source(false);
        }
    }

    pub fn set_look_sensitivity(&self, percent: i32) {
        self.look.store(percent as i64, Ordering::SeqCst);
        if let Some(m) = self.msfs.lock().as_ref() {
            m.set_look_counts_per_degree(8.0 * percent as f64 / 100.0);
        }
    }

    /// Dane lotu z drugiego komputera: loty nagrywa tamten komputer, ten tylko synchronizuje dziennik.
    pub fn is_remote(&self) -> bool {
        self.remote_src.lock().is_some()
    }

    /// Synchronizacja dziennika z komputerem z symulatorem w tle (po połączeniu, co minutę i po zmianie
    /// w dzienniku). Czas ostatniej udanej synchronizacji leży w folderze dziennika – od niego liczą się
    /// usunięcia wysyłane na tamten komputer.
    fn sync_remote(self: &Arc<Self>, last: &mut Option<(Instant, u64)>) {
        let remote = self.remote_src.lock().clone();
        let Some((host, port, token)) = remote.and_then(|r| r.link()) else {
            *last = None;
            return;
        };
        let rev = self.logbook.revision();
        let due = match *last {
            None => true,
            Some((t, r)) => t.elapsed() > Duration::from_secs(60) || (r != rev && t.elapsed() > Duration::from_secs(5)),
        };
        if !due || self.remote_syncing.swap(true, Ordering::SeqCst) {
            return;
        }
        *last = Some((Instant::now(), rev));
        let h = self.clone();
        let _ = std::thread::Builder::new().name("remote-sync".into()).spawn(move || {
            let mark = h.logbook.dir().join("remote-sync.txt");
            let since: i64 = std::fs::read_to_string(&mark).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
            let started = unix_ms();
            let pc = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into());
            let source = format!("OpenTakeoff {host}");
            match opentakeoff_core::remote::sync_logbook(&host, port, &token, &h.logbook, &format!("OpenTakeoff {pc}"), &source, since) {
                Ok(r) => {
                    let _ = std::fs::write(&mark, started.to_string());
                    if r.received + r.sent + r.removed > 0 {
                        log::info(&trf!("Dziennik zsynchronizowany z komputerem {host}: odebrano {a}, wysłano {b}, usunięto {c}", a = r.received, b = r.sent, c = r.removed));
                        h.events.lock().push(HostEvent::RemoteSynced(r.received, r.sent, r.removed));
                    }
                }
                Err(e) => log::warn(&trf!("Synchronizacja dziennika z komputerem {host} nie powiodła się: {e}")),
            }
            h.remote_syncing.store(false, Ordering::SeqCst);
        });
    }

    pub fn set_interval(&self, ms: i64) {
        self.recorder.lock().interval_ms = ms;
    }

    pub fn take_events(&self) -> Vec<HostEvent> {
        std::mem::take(&mut *self.events.lock())
    }

    pub fn snapshot(&self) -> Option<FlightState> {
        self.last.lock().clone()
    }

    pub fn live_track(&self) -> Vec<LivePoint> {
        self.live.lock().clone()
    }

    pub fn clear_live(&self) {
        self.live.lock().clear();
    }

    /// (nagrywa, od kiedy ms, wstrzymany po ręcznym zakończeniu, paliwo na starcie, ostatnie lądowanie)
    pub fn recording(&self) -> (bool, Option<i64>, bool, Option<f64>, Option<opentakeoff_core::logbook::LandingReport>) {
        let r = self.recorder.lock();
        (r.recording, r.started_at(), r.hold_until_ground, r.start_fuel_kg, r.last_landing.clone())
    }

    /// Id lotu, który właśnie się nagrywa.
    pub fn recording_id(&self) -> Option<String> {
        self.recorder.lock().recording_id().map(str::to_string)
    }

    pub fn current_track(&self) -> Vec<opentakeoff_core::logbook::TrackPoint> {
        self.recorder.lock().current_track().to_vec()
    }

    pub fn mark(&self) -> bool {
        let mut r = self.recorder.lock();
        let label = match r.started_at() {
            Some(s) => {
                let sec = (unix_ms() - s) / 1000;
                format!("{} {}:{:02}", tr("Znacznik"), sec / 60, sec % 60)
            }
            None => tr("Znacznik").to_string(),
        };
        r.mark(&label, unix_ms())
    }

    pub fn stop_recording(&self) {
        let log = self.recorder.lock().stop_by_user(unix_ms());
        self.finished(log);
    }

    pub fn resume_recording(&self) {
        self.recorder.lock().resume();
    }

    fn finished(&self, log: Option<FlightLog>) {
        match log {
            Some(f) => {
                let route = format!("{} → {}", f.from.as_deref().unwrap_or("?"), f.to.as_deref().unwrap_or("?"));
                let id = f.id.clone();
                self.logbook.put(f, "pc");
                self.logbook.clear_draft();
                log::info(&trf!("Zapisano lot {route}"));
                self.events.lock().push(HostEvent::FlightSaved(id, route));
            }
            None => {
                self.logbook.clear_draft();
                self.events.lock().push(HostEvent::FlightDiscarded);
            }
        }
    }

    fn run(self: Arc<Self>) {
        let mut last_draft = Instant::now();
        let mut offline_since: Option<Instant> = None;
        let mut last_remote_sync: Option<(Instant, u64)> = None;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let new_token = self.remote_new_token.lock().take();
            if let Some(t) = new_token {
                {
                    let mut r = self.remote.lock();
                    r.2 = t.clone();
                    if !t.is_empty() {
                        r.1.clear();
                    }
                }
                self.events.lock().push(HostEvent::RemoteToken(t));
            }
            self.sync_remote(&mut last_remote_sync);
            let src = self.source();
            // Zmiana stanu źródła → `status` do telefonów
            let key = format!("{}|{}|{}", src.kind(), src.is_connected(), src.status_text());
            {
                let mut k = self.status_key.lock();
                if *k != key {
                    *k = key;
                    self.server.broadcast_status();
                }
            }
            let snap = if src.is_connected() { src.snapshot() } else { None };
            *self.last.lock() = snap.clone();
            let now = unix_ms();
            match &snap {
                Some(s) => {
                    offline_since = None;
                    if s.position.lat != 0.0 || s.position.lon != 0.0 {
                        let mut l = self.live.lock();
                        let moved = l.last().is_none_or(|p| (p.lat - s.position.lat).abs() > 0.0005 || (p.lon - s.position.lon).abs() > 0.0005 || (p.alt - s.position.alt_msl_ft as i32).abs() > 100);
                        // Teleport (nowy lot w symulatorze) – nowy ślad
                        if l.last().is_some_and(|p| opentakeoff_core::navdata::math::distance_nm(p.lat, p.lon, s.position.lat, s.position.lon) > 50.0) {
                            l.clear();
                        }
                        if moved && !s.aircraft.on_ground || l.is_empty() {
                            l.push(LivePoint { lat: s.position.lat, lon: s.position.lon, alt: s.position.alt_msl_ft as i32 });
                            if l.len() > 30_000 {
                                l.drain(..5_000);
                            }
                        }
                    }
                    // Drugi komputer nie nagrywa – lot zapisuje komputer z symulatorem, a dziennik jest wspólny
                    if self.record_enabled.load(Ordering::SeqCst) && !self.is_remote() {
                        let done = self.recorder.lock().on_state(s, now);
                        if done.is_some() {
                            self.finished(done);
                        }
                        if last_draft.elapsed() > Duration::from_secs(30) {
                            last_draft = Instant::now();
                            if let Some(d) = self.recorder.lock().snapshot(now) {
                                self.logbook.save_draft(&d);
                            }
                        }
                    }
                }
                None => {
                    // Symulator zamknięty w trakcie lotu: po minucie bez danych lot trafia do dziennika
                    let since = *offline_since.get_or_insert_with(Instant::now);
                    if since.elapsed() > Duration::from_secs(60) && self.recorder.lock().recording {
                        let log = self.recorder.lock().finish(now);
                        self.finished(log);
                    }
                }
            }
        }
    }

    pub fn shutdown(&self) {
        let now = unix_ms();
        if let Some(d) = self.recorder.lock().snapshot(now) {
            self.logbook.save_draft(&d);
        }
        self.source().stop();
        self.server.stop();
        self.logbook.save_now();
    }

    pub fn addresses(&self) -> Vec<String> {
        local_addresses()
    }

    /// Synchronizacja dziennika z telefonami włączona albo wyłączona (ustawienie).
    pub fn set_sync_enabled(&self, on: bool) {
        self.server.set_sync(Arc::new(SyncGate { store: self.logbook.clone(), on }));
    }
}

/// Synchronizacja z możliwością wyłączenia: wyłączona odpowiada pustym planem (telefon nic nie wysyła).
struct SyncGate {
    store: Arc<LogbookStore>,
    on: bool,
}

impl opentakeoff_core::logbook::sync::SyncHandler for SyncGate {
    // Wywołania magazynu przez cechę SyncHandler (plan/upload/download/list)
    fn plan(&self, req: &opentakeoff_core::logbook::sync::SyncRequest, device: &str) -> opentakeoff_core::logbook::sync::SyncResponse {
        if self.on {
            self.store.plan(req, device)
        } else {
            opentakeoff_core::logbook::sync::SyncResponse { v: 1, flights: self.store.len(), ..Default::default() }
        }
    }
    fn upload(&self, bytes: &[u8], device: &str) -> Result<opentakeoff_core::logbook::ImportResult, String> {
        if !self.on {
            return Err(tr("Synchronizacja wyłączona w programie na komputerze").into());
        }
        self.store.upload(bytes, device)
    }
    fn download(&self, ids: &[String]) -> Vec<u8> {
        self.store.download(if self.on { ids } else { &[] })
    }
    fn list(&self) -> Vec<opentakeoff_core::logbook::sync::SyncFlight> {
        self.store.list()
    }
}

