//! Dostęp do aplikacji (donationware): logowanie kodem z maila na redzikowski.com i jeden token wspólny dla
//! aplikacji do MSFS (LiDAR Terrain Manager, OpenTakeoff, FS Addon Toolkit, FS Opendata Scenery).
//!
//! Token leży w `%APPDATA%\Redzikowski\msfs-access.json`: `{email, token, checkedAt}`. Ten sam plik czytają
//! i zapisują wszystkie cztery programy – kod wpisany w jednym odblokowuje pozostałe na tym komputerze.
//! Zmieniasz format albo folder? Zmień go też w pozostałych aplikacjach.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::lang::tr;
use crate::source::unix_ms;

const BASE: &str = "https://redzikowski.com/api/msfs-app";
const APP: &str = "opentakeoff";
/// Bez internetu program działa tyle od ostatniego potwierdzenia dostępu.
pub const OFFLINE_MS: i64 = 30 * 24 * 3600 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub token: String,
    /// Kiedy serwer ostatnio potwierdził dostęp (ms od epoki Unix); 0 – jeszcze nie.
    #[serde(default)]
    pub checked_at: i64,
}

impl Saved {
    /// Potwierdzony niedawno – wolno działać bez pytania serwera. Dzień zapasu na przestawiony zegar.
    pub fn fresh(&self, now: i64) -> bool {
        self.checked_at > 0 && self.checked_at <= now + 24 * 3600 * 1000 && now - self.checked_at < OFFLINE_MS
    }
}

fn config() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir)
}

fn shared_file() -> PathBuf {
    config().join("Redzikowski").join("msfs-access.json")
}

fn read(path: &Path) -> Option<Saved> {
    let s: Saved = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (!s.token.is_empty()).then_some(s)
}

/// Dostęp zapisany przez którąkolwiek z czterech aplikacji.
pub fn load() -> Option<Saved> {
    read(&shared_file())
}

/// Logowanie z LiDAR Terrain Managera do wersji 0.7, który trzymał token tylko u siebie.
pub fn load_terrain_manager() -> Option<Saved> {
    read(&config().join("LidarTerrainManager").join("settings.json")).map(|s| Saved { checked_at: 0, ..s })
}

pub fn save(s: &Saved) {
    let Ok(body) = serde_json::to_vec_pretty(s) else { return };
    if let Err(e) = crate::paths::write_atomic(&shared_file(), &body) {
        crate::log::warn(&format!("Dostęp: nie zapisano pliku: {e}"));
    }
}

/// Usuwa wspólny plik, o ile nadal jest w nim ten token (inna aplikacja mogła się już zalogować na nowo).
pub fn forget(token: &str) {
    if load().is_some_and(|s| s.token == token) {
        let _ = std::fs::remove_file(shared_file());
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fail {
    /// Serwer odmówił – kod przyczyny i jego tekst.
    Denied(String, String),
    /// Brak sieci albo awaria serwera: nic nie wiadomo o dostępie.
    Offline,
}

impl Fail {
    /// Komunikat w języku programu.
    pub fn text(&self) -> String {
        let (code, message) = match self {
            Fail::Offline => return tr("Brak połączenia z redzikowski.com. Sprawdź internet i spróbuj ponownie.").to_string(),
            Fail::Denied(c, m) => (c.as_str(), m),
        };
        match code {
            "not-supporter" => tr("Ten adres nie ma jeszcze dostępu. Wesprzyj projekt i podaj adres w wiadomości albo napisz na kontakt@redzikowski.com.").to_string(),
            "access-ended" => tr("Twój dostęp się skończył. Wesprzyj projekt, żeby go odnowić, albo napisz na kontakt@redzikowski.com.").to_string(),
            "expired" => tr("Kod wygasł. Poproś o nowy.").to_string(),
            "wrong" => tr("Zły kod. Sprawdź najnowszy e-mail i wpisz 6 cyfr jeszcze raz.").to_string(),
            "auth" => tr("Dostęp na tym komputerze wygasł albo został wylogowany. Wpisz kod ponownie.").to_string(),
            "limit" => tr("Za dużo prób. Spróbuj ponownie za 15 minut.").to_string(),
            _ if !message.is_empty() => message.clone(),
            _ => tr("Serwer odrzucił zapytanie. Spróbuj ponownie później.").to_string(),
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(25))
        .user_agent(&format!("OpenTakeoff-Windows/{}", crate::version()))
        .build()
}

fn fail(e: ureq::Error) -> Fail {
    match e {
        ureq::Error::Status(429, _) => Fail::Denied("limit".into(), String::new()),
        ureq::Error::Status(status @ 400..=499, r) => {
            let v: serde_json::Value = r.into_json().unwrap_or_default();
            // Odpowiedź bez naszego pola „error” nie pochodzi od serwera dostępu (np. strona logowania hotelowego Wi-Fi)
            let Some(message) = v["error"].as_str() else { return Fail::Offline };
            let code = v["code"].as_str().unwrap_or(if status == 401 { "auth" } else { "" });
            Fail::Denied(code.to_string(), message.to_string())
        }
        _ => Fail::Offline,
    }
}

/// Czy program wymaga dostępu (wyłącznik w panelu na redzikowski.com).
pub fn required() -> Result<bool, Fail> {
    let v: serde_json::Value = agent().get(&format!("{BASE}/policy?app={APP}")).call().map_err(|_| Fail::Offline)?.into_json().map_err(|_| Fail::Offline)?;
    v["donationware"].as_bool().ok_or(Fail::Offline)
}

/// Sprawdza token. Odmowa 401 oznacza koniec dostępu; `limit` i błędy sieci nie.
pub fn check(s: &Saved) -> Result<Saved, Fail> {
    let r = agent()
        .get(&format!("{BASE}/me"))
        .set("Authorization", &format!("Bearer {}", s.token))
        .set("X-App", APP)
        .set("X-App-Version", crate::version())
        .call();
    match r {
        Ok(r) => {
            let v: serde_json::Value = r.into_json().map_err(|_| Fail::Offline)?;
            let email = v["user"]["email"].as_str().ok_or(Fail::Offline)?;
            Ok(Saved { email: email.to_string(), token: s.token.clone(), checked_at: unix_ms() })
        }
        Err(e @ ureq::Error::Status(401, _)) => Err(fail(e)),
        Err(_) => Err(Fail::Offline),
    }
}

/// Wysyła kod na adres wspierającego.
pub fn send_code(email: &str) -> Result<(), Fail> {
    agent().post(&format!("{BASE}/login")).send_json(serde_json::json!({ "email": email, "app": APP })).map(|_| ()).map_err(fail)
}

/// Zamienia kod z maila na dostęp i zapisuje go dla wszystkich czterech aplikacji.
pub fn verify(email: &str, code: &str) -> Result<Saved, Fail> {
    let device = std::env::var("COMPUTERNAME").unwrap_or_default();
    let v: serde_json::Value = agent()
        .post(&format!("{BASE}/verify"))
        .send_json(serde_json::json!({ "email": email, "code": code, "device": device, "app": APP, "appVersion": crate::version() }))
        .map_err(fail)?
        .into_json()
        .map_err(|_| Fail::Offline)?;
    let token = v["token"].as_str().filter(|t| !t.is_empty()).ok_or(Fail::Offline)?;
    let s = Saved { email: v["user"]["email"].as_str().unwrap_or(email).to_string(), token: token.to_string(), checked_at: unix_ms() };
    save(&s);
    Ok(s)
}

pub fn logout(token: &str) {
    let _ = agent().post(&format!("{BASE}/logout")).set("Authorization", &format!("Bearer {token}")).send_json(serde_json::json!({}));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_format_is_the_same_as_in_other_apps() {
        let s: Saved = serde_json::from_str(r#"{"email":"a@b.pl","token":"x","checkedAt":5}"#).unwrap();
        assert_eq!(s, Saved { email: "a@b.pl".into(), token: "x".into(), checked_at: 5 });
        assert!(serde_json::to_string(&s).unwrap().contains("\"checkedAt\":5"));
    }

    #[test]
    fn offline_grace() {
        let day = 24 * 3600 * 1000;
        let now = 1000 * day;
        let at = |checked_at| Saved { email: String::new(), token: "x".into(), checked_at }.fresh(now);
        assert!(at(now) && at(now - 29 * day));
        assert!(!at(now - 30 * day) && !at(0) && !at(now + 2 * day));
    }

    #[test]
    fn reads_other_settings_files() {
        let dir = std::env::temp_dir().join(format!("opentakeoff-access-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("settings.json");
        std::fs::write(&f, r#"{"community":"C:\\x","email":"a@b.pl","token":"t","variants":{}}"#).unwrap();
        assert_eq!(read(&f).unwrap().token, "t");
        std::fs::write(&f, r#"{"email":"a@b.pl","token":""}"#).unwrap();
        assert!(read(&f).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
