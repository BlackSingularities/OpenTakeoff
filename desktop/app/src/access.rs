//! Aktywacja programu (donationware): ekran z adresem i kodem z maila, sprawdzanie dostępu w tle
//! i blokada poleceń. Bez dostępu działa tylko aktywacja, eksport dziennika, aktualizacje i zgłoszenia.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use opentakeoff_core::access::{self, Fail, Saved};
use opentakeoff_core::lang::tr;
use opentakeoff_core::source::unix_ms;
use slint::ComponentHandle;

use crate::app::{self, state, toast};
use crate::{fmt, log, overlays, popout, App, AppWindow};

/// Stan ekranu (App.access-state).
const OPEN: i32 = 0;
const CHECKING: i32 = 1;
const EMAIL: i32 = 2;
const CODE: i32 = 3;

/// Co ile sprawdzać dostęp w działającym programie.
const RECHECK: Duration = Duration::from_secs(6 * 3600);
/// Co ile ponawiać próbę na ekranie aktywacji, gdy nie było połączenia.
const RETRY: Duration = Duration::from_secs(30);

#[derive(Default)]
struct Access {
    unlocked: bool,
    saved: Option<Saved>,
    /// Tokeny odrzucone przez serwer – nie pytaj o nie drugi raz.
    rejected: Vec<String>,
    offline: bool,
    running: bool,
    asked: Option<Instant>,
}

thread_local! {
    static ST: RefCell<Access> = RefCell::new(Access::default());
}

fn with<T>(f: impl FnOnce(&mut Access) -> T) -> T {
    ST.with(|s| f(&mut s.borrow_mut()))
}

pub fn unlocked() -> bool {
    with(|a| a.unlocked)
}

/// Zrzuty kart (OPENTAKEOFF_SNAPSHOT i test nakładek) kończą program same, więc nie pytają o dostęp.
fn diagnostic() -> bool {
    std::env::var_os("OPENTAKEOFF_SNAPSHOT").is_some() || std::env::var_os("OPENTAKEOFF_OVERLAY_TEST").is_some()
}

/// Przed budową okna: czy można wystartować od razu (dostęp potwierdzony w ostatnich 30 dniach).
pub fn init() -> bool {
    let saved = access::load().or_else(access::load_terrain_manager);
    let open = diagnostic() || saved.as_ref().is_some_and(|s| s.fresh(unix_ms()));
    with(|a| {
        a.saved = saved;
        a.unlocked = open;
    });
    open
}

/// Po zbudowaniu okna: stan na ekran i pierwsze pytanie do serwera.
pub fn begin(ui: &AppWindow) {
    let app = ui.global::<App>();
    let email = with(|a| a.saved.as_ref().map(|s| s.email.clone()).unwrap_or_default());
    app.set_access_email(email.clone().into());
    if unlocked() {
        app.set_access_user(email.into());
        app.set_access_state(OPEN);
    } else {
        app.set_access_state(CHECKING);
        show_data(ui);
    }
    if !diagnostic() {
        ask();
    }
}

/// Liczba lotów na ekranie aktywacji (eksport działa bez kodu).
fn show_data(ui: &AppWindow) {
    let n = state().borrow().host.logbook.len();
    let app = ui.global::<App>();
    app.set_access_has_flights(n > 0);
    app.set_access_flights(fmt::flights(n).into());
}

/// Pyta serwer o dostęp w tle.
fn ask() {
    if with(|a| std::mem::replace(&mut a.running, true)) {
        return;
    }
    let saved = with(|a| {
        a.asked = Some(Instant::now());
        // Inna aplikacja mogła w międzyczasie zalogować się na nowo
        if let Some(s) = access::load().filter(|s| !a.rejected.contains(&s.token)) {
            a.saved = Some(s);
        }
        a.saved.clone()
    });
    std::thread::spawn(move || {
        let res = match &saved {
            Some(s) => access::check(s).map(Some),
            None => access::required().and_then(|r| if r { Err(Fail::Denied(String::new(), String::new())) } else { Ok(None) }),
        };
        app::later(move || {
            with(|a| a.running = false);
            match res {
                // Wylogowano, zanim przyszła odpowiedź
                Ok(Some(s)) if with(|a| a.rejected.contains(&s.token)) => {}
                Ok(Some(s)) => {
                    access::save(&s);
                    unlock(Some(s));
                }
                Ok(None) => unlock(None),
                Err(Fail::Offline) => offline(),
                Err(f) => denied(saved, f),
            }
        });
    });
}

fn denied(tried: Option<Saved>, f: Fail) {
    if let Some(s) = tried {
        // Kod wpisany w innej aplikacji, gdy czekaliśmy na odpowiedź: liczy się nowy token
        let newer = with(|a| {
            a.rejected.push(s.token.clone());
            a.saved.as_ref().is_some_and(|x| x.token != s.token)
        });
        access::forget(&s.token);
        if newer {
            ask();
            return;
        }
        log::info("Dostęp wygasł albo został cofnięty");
        with(|a| a.saved = None);
        // Program mógł stać się bezpłatny po zmianie w panelu – zapytaj jeszcze raz bez tokenu
        lock(EMAIL, f.text());
        ask();
        return;
    }
    with(|a| a.offline = false);
    // Ekran mógł już stać otwarty z komunikatem albo wpisanym adresem – nie zmieniaj go
    if unlocked() {
        lock(EMAIL, String::new());
    } else if let Some(ui) = app::ui() {
        let a = ui.global::<App>();
        if a.get_access_state() == CHECKING {
            a.set_access_state(EMAIL);
        }
    }
}

fn offline() {
    let fresh = with(|a| {
        a.offline = true;
        a.unlocked && a.saved.as_ref().is_none_or(|s| s.fresh(unix_ms()))
    });
    if !fresh {
        let typing = app::ui().is_some_and(|u| u.global::<App>().get_access_state() >= EMAIL);
        if unlocked() || !typing {
            lock(EMAIL, Fail::Offline.text());
        }
    }
}

fn unlock(saved: Option<Saved>) {
    let Some(ui) = app::ui() else { return };
    let app = ui.global::<App>();
    app.set_access_user(saved.as_ref().map(|s| s.email.clone()).unwrap_or_default().into());
    app.set_access_busy(false);
    app.set_access_error("".into());
    app.set_access_code("".into());
    let was = with(|a| {
        a.saved = saved;
        a.offline = false;
        std::mem::replace(&mut a.unlocked, true)
    });
    app.set_access_state(OPEN);
    if !was {
        log::info("Program aktywny");
        let host = state().borrow().host.clone();
        host.activate();
        crate::start_ui();
        app::refresh_status();
        app::refresh_logbook();
    }
}

fn lock(screen: i32, error: String) {
    let Some(ui) = app::ui() else { return };
    let app = ui.global::<App>();
    let was = with(|a| std::mem::replace(&mut a.unlocked, false));
    if was {
        let st = state();
        {
            let mut s = st.borrow_mut();
            s.selected.clear();
            s.playing = false;
            s.confirm = None;
        }
        app.set_confirm_text("".into());
        app.set_help_open(false);
        overlays::close_all();
        popout::release();
        // Lot w trakcie nagrywania trafia do dziennika, potem gasną symulator i serwer telefonów
        let host = st.borrow().host.clone();
        host.suspend();
    }
    show_data(&ui);
    app.set_access_user("".into());
    app.set_access_busy(false);
    app.set_access_error(error.into());
    app.set_access_state(screen);
}

/// Co 2 s na ekranie aktywacji: kod wpisany w innej aplikacji odblokowuje też tę.
pub fn poll() {
    if unlocked() {
        if with(|a| a.asked.is_some_and(|t| t.elapsed() > RECHECK)) && !diagnostic() {
            ask();
        }
        return;
    }
    let found = access::load().filter(|s| with(|a| !a.rejected.contains(&s.token) && a.saved.as_ref().is_none_or(|x| x.token != s.token)));
    let retry = with(|a| a.offline && a.asked.is_none_or(|t| t.elapsed() > RETRY));
    if found.is_some() || retry {
        ask();
    }
}

/// Polecenia działające bez dostępu.
pub fn allowed(id: &str, arg: &str) -> bool {
    match id {
        "export" => matches!(arg, "oab" | "list" | "kml-all"),
        "export-all" | "open-data" | "open-url" | "feedback" | "access-send" | "access-verify" | "access-have-code" | "access-back" => true,
        "update-check" | "update-install" | "update-later" | "update-skip" => true,
        _ => false,
    }
}

fn fail_on_screen(f: &Fail) {
    if let Some(ui) = app::ui() {
        let a = ui.global::<App>();
        a.set_access_busy(false);
        a.set_access_error(f.text().into());
    }
}

/// Adres z pola; komunikat, gdy nie wygląda na e-mail.
fn email_of(app: &App) -> Option<String> {
    let e = app.get_access_email().trim().to_lowercase();
    let ok = e.split_once('@').is_some_and(|(a, d)| !a.is_empty() && d.contains('.') && !d.ends_with('.')) && !e.contains(' ');
    if !ok {
        app.set_access_error(tr("Wpisz swój adres e-mail.").into());
    }
    ok.then_some(e)
}

pub fn cmd(ui: &AppWindow, id: &str) {
    let app = ui.global::<App>();
    match id {
        "access-send" => {
            let Some(email) = email_of(&app) else { return };
            app.set_access_busy(true);
            app.set_access_error("".into());
            std::thread::spawn(move || {
                let res = access::send_code(&email);
                app::later(move || match res {
                    Ok(()) => {
                        if let Some(ui) = app::ui() {
                            let a = ui.global::<App>();
                            a.set_access_busy(false);
                            a.set_access_code("".into());
                            if !unlocked() {
                                a.set_access_state(CODE);
                            }
                        }
                    }
                    Err(f) => fail_on_screen(&f),
                });
            });
        }
        // Kod z maila o przyznaniu dostępu – bez wysyłania nowego
        "access-have-code" => {
            if email_of(&app).is_some() {
                app.set_access_error("".into());
                app.set_access_state(CODE);
            }
        }
        "access-back" => {
            app.set_access_error("".into());
            app.set_access_state(EMAIL);
        }
        "access-verify" => {
            let Some(email) = email_of(&app) else { return };
            let code: String = app.get_access_code().chars().filter(|c| c.is_ascii_digit()).collect();
            if code.len() != 6 {
                app.set_access_error(tr("Kod ma 6 cyfr.").into());
                return;
            }
            app.set_access_busy(true);
            app.set_access_error("".into());
            std::thread::spawn(move || {
                let res = access::verify(&email, &code);
                app::later(move || match res {
                    Ok(s) => {
                        with(|a| a.asked = Some(Instant::now()));
                        unlock(Some(s));
                        toast(tr("Aktywowano. Ten dostęp działa też w pozostałych aplikacjach do MSFS na tym komputerze."));
                    }
                    Err(f) => fail_on_screen(&f),
                });
            });
        }
        "access-sign-out" => {
            if let Some(s) = with(|a| a.saved.take()) {
                with(|a| a.rejected.push(s.token.clone()));
                access::forget(&s.token);
                std::thread::spawn(move || access::logout(&s.token));
            }
            lock(EMAIL, String::new());
        }
        _ => {}
    }
}
