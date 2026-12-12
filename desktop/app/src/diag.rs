//! Dopisek do raportu o awarii: pamięć programu i systemu, czas działania oraz adresy wywołań.
//!
//! Użytkownik nie ma symboli, więc stos w raporcie to same `<unknown>`. Adresy względem początku programu
//! zamienia na nazwy funkcji OpenTakeoff.pdb z artefaktu „symbole” tego samego wydania:
//! `llvm-symbolizer --relative-address --obj=OpenTakeoff.exe 0x…` (pdb obok exe).

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Instant;

use opentakeoff_core::log;

static STARTED: OnceLock<Instant> = OnceLock::new();

/// Wołać po `feedback::install` – dopisuje się do zapisanego przez nie pliku `file`.
pub fn install(file: PathBuf) {
    let _ = STARTED.set(Instant::now());
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // Najpierw zwykły raport: przy braku pamięci dopisek może się już nie udać
        previous(info);
        let text = format!("{}\n{}", memory(), frames());
        log::warn(&text);
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&file) {
            let _ = std::io::Write::write_all(&mut f, format!("\n\n{text}\n").as_bytes());
        }
    }));
}

/// Pamięć i czas działania w jednym wierszu (MB).
fn memory() -> String {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut app = PROCESS_MEMORY_COUNTERS::default();
    let mut sys = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut app, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
        let _ = GlobalMemoryStatusEx(&mut sys);
    }
    let mb = |b: u64| b / (1024 * 1024);
    format!(
        "memory: app {} MB (peak {}), RAM free {}/{} MB, commit free {}/{} MB, uptime {} min",
        mb(app.PagefileUsage as u64),
        mb(app.PeakPagefileUsage as u64),
        mb(sys.ullAvailPhys),
        mb(sys.ullTotalPhys),
        mb(sys.ullAvailPageFile),
        mb(sys.ullTotalPageFile),
        STARTED.get().map(|t| t.elapsed().as_secs() / 60).unwrap_or(0)
    )
}

/// Adresy wywołań względem początku programu (bez bibliotek systemowych).
fn frames() -> String {
    use windows::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    const MAX_IMAGE: usize = 512 * 1024 * 1024;
    let mut list = [std::ptr::null_mut(); 62];
    let (n, base) = unsafe { (RtlCaptureStackBackTrace(0, &mut list, None) as usize, GetModuleHandleW(windows::core::PCWSTR::null()).map(|h| h.0 as usize).unwrap_or(0)) };
    let list: Vec<String> = list[..n].iter().filter_map(|p| (*p as usize).checked_sub(base)).filter(|o| *o < MAX_IMAGE).map(|o| format!("{o:#x}")).collect();
    format!("frames: {}", list.join(" "))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reports_memory_and_frames() {
        let m = super::memory();
        assert!(m.starts_with("memory: app ") && !m.contains("/0 MB"), "{m}");
        assert!(super::frames().contains("0x"));
    }
}
