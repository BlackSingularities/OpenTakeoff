//! Utrata karty graficznej (reset lub aktualizacja sterownika, brak pamięci GPU przy symulatorze).
//! Slint kończy wtedy pętlę zdarzeń błędem rysowania. Program działa dalej: zwalnia wszystkie okna
//! razem z utraconym urządzeniem, tworzy je na nowo i wraca do pętli – most do telefonu i nagrywanie
//! lotu idą w swoich wątkach i nie przerywają pracy.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use opentakeoff_core::log;
use slint::winit_030::{winit, WinitWindowAccessor};
use slint::ComponentHandle;

use crate::{feedback, overlays, popout, win, AppWindow};

/// Tyle odtworzeń w ciągu minuty; przy następnym błędzie program się poddaje (raport o awarii).
const MAX_PER_MINUTE: usize = 5;

static QUIT: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
struct Look {
    maximized: bool,
    minimized: bool,
}

thread_local! {
    /// Główne okno czeka na przywrócenie wyglądu po utworzeniu na nowo.
    static RESTORE: Cell<Option<Look>> = const { Cell::new(None) };
}

/// Użytkownik zamyka program – błąd rysowania nie ma już znaczenia.
pub fn quitting() {
    QUIT.store(true, Ordering::SeqCst);
}

/// Pętla zdarzeń do zamknięcia programu, odporna na utratę karty graficznej.
pub fn run(ui: &AppWindow) {
    let mut lost: Vec<Instant> = Vec::new();
    while let Err(e) = slint::run_event_loop_until_quit() {
        if QUIT.load(Ordering::SeqCst) {
            return;
        }
        lost.retain(|t| t.elapsed() < Duration::from_secs(60));
        if lost.len() >= MAX_PER_MINUTE {
            panic!("pętla zdarzeń: {e}");
        }
        lost.push(Instant::now());
        log::warn(&format!("Błąd rysowania okna ({e}) – tworzę okna na nowo"));
        recover(ui);
        if QUIT.load(Ordering::SeqCst) {
            return;
        }
    }
}

fn recover(ui: &AppWindow) {
    let w = ui.window();
    let visible = w.is_visible();
    // Wygląd zapamiętany przy poprzedniej próbie ma pierwszeństwo, jeśli okno jeszcze go nie odzyskało
    let look = RESTORE.get().unwrap_or_else(|| Look { maximized: w.is_maximized(), minimized: w.is_minimized() });
    // Do odtworzenia potrzebne zwykłe położenie i rozmiar, nie okna zminimalizowanego ani na cały ekran
    if visible {
        w.set_minimized(false);
        w.set_maximized(false);
        let _ = ui.hide();
    }
    overlays::release();
    popout::release();
    let feedback = feedback::hide_open();

    // Krótki przebieg pętli: kończąc ją, Slint zwalnia grafikę wszystkich ukrytych okien. Urządzenie jest
    // wspólne, więc nowe powstanie dopiero, gdy żadne okno nie trzyma starego.
    for _ in 0..3 {
        let _ = slint::invoke_from_event_loop(|| {
            let _ = slint::quit_event_loop();
        });
        if slint::run_event_loop_until_quit().is_ok() {
            break;
        }
    }
    if QUIT.load(Ordering::SeqCst) {
        return;
    }
    // Sterownik po resecie potrzebuje chwili
    std::thread::sleep(Duration::from_millis(1000));

    RESTORE.set(Some(look));
    if visible {
        // Jawny rozmiar – inaczej nowe okno dostałoby rozmiar domyślny
        w.set_size(w.size());
        let _ = ui.show();
    }
    if feedback {
        feedback::show_open();
    }
    slint::Timer::single_shot(Duration::from_millis(700), || {
        overlays::refresh_monitors();
        overlays::apply();
        popout::restore();
    });
}

/// Z głównego zegara: nowe okno główne odzyskuje to, czego Slint nie ustawia drugi raz.
pub fn tick(ui: &AppWindow) {
    let Some(look) = RESTORE.get() else { return };
    if win::hwnd(ui) == 0 {
        return; // okno schowane w zasobniku powstanie dopiero przy pokazaniu
    }
    RESTORE.set(None);
    let t = crate::app::state().borrow().s.theme;
    win::dark_title(ui, t != 2 && t != 5);
    let icon = image::load_from_memory(include_bytes!("../icon.png")).ok().and_then(|i| {
        let i = i.thumbnail(64, 64).to_rgba8();
        let (w, h) = i.dimensions();
        winit::window::Icon::from_rgba(i.into_raw(), w, h).ok()
    });
    ui.window().with_winit_window(|w| {
        w.set_window_icon(icon);
        // min-width i min-height z main.slint
        w.set_min_inner_size(Some(winit::dpi::LogicalSize::new(1000.0, 640.0)));
    });
    if look.maximized {
        ui.window().set_maximized(true);
    }
    win::fit_scale(ui);
    if look.minimized {
        ui.window().set_minimized(true);
    }
    log::info("Okna odtworzone po błędzie karty graficznej");
}
