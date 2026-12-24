//! Kalıcı durum: ayarlar, yedekler (geri alma için) ve işlem geçmişi.
use crate::util::*;
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub frameless: Frameless,
    pub game_mode: bool,
    pub games: Vec<Game>,
    /// DPAPI ile şifrelenmiş, onaltılık.
    pub vt_key: String,
    pub kav_action: String,
    pub autostart: bool,
    pub animations: bool,
    pub guard: bool,
    /// Açılışta güncelleme sorulsun mu?
    pub update_auto: bool,
    /// Kullanıcının "reddet" dediği sürüm; yalnızca elle denetlenince yeniden gösterilir.
    pub update_rejected: String,
    /// Telefon bağlantısı açık mı ve eşleştirme anahtarı.
    pub remote: bool,
    pub remote_key: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Frameless {
    pub enabled: bool,
    /// "all" | "selected"
    pub scope: String,
    /// "full" (çubuğu kaldır) | "soft" (çubuğu uygulamanın rengine boya)
    pub style: String,
    /// exe -> "always" | "never"
    pub rules: BTreeMap<String, String>,
    /// exe -> üstten kesmeye eklenen ince ayar (piksel)
    pub trim: BTreeMap<String, i32>,
    /// Düğmeler yalnızca imleç sağ üst köşeye gidince görünsün.
    pub reveal: bool,
}

impl Default for Frameless {
    fn default() -> Self {
        Self { enabled: false, scope: "all".into(), style: "full".into(), rules: BTreeMap::new(), trim: BTreeMap::new(), reveal: false }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Game {
    pub name: String,
    pub exe: String,
    pub path: String,
    /// Hile koruması olan oyunun sürecine hiç dokunulmaz.
    pub protected: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let g = |name: &str, exe: &str, protected| Game { name: name.into(), exe: exe.into(), path: String::new(), protected };
        Self {
            theme: "system".into(),
            frameless: Frameless::default(),
            game_mode: false,
            games: vec![
                g("Valorant", "VALORANT-Win64-Shipping.exe", true),
                g("Minecraft", "javaw.exe", false),
                g("Roblox", "RobloxPlayerBeta.exe", true),
                g("Counter-Strike 2", "cs2.exe", true),
                g("Fortnite", "FortniteClient-Win64-Shipping.exe", true),
                g("League of Legends", "League of Legends.exe", true),
            ],
            vt_key: String::new(),
            kav_action: "report".into(),
            autostart: false,
            animations: true,
            guard: true,
            update_auto: true,
            update_rejected: String::new(),
            remote: false,
            remote_key: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Event {
    pub time: u64,
    pub kind: String,
    pub title: String,
    pub detail: String,
    /// Geri alınabilir ince ayarın kimliği.
    #[serde(default)]
    pub undo: Option<String>,
}

pub static SETTINGS: Lazy<Mutex<Settings>> = Lazy::new(|| Mutex::new(load("settings.json")));
static BACKUPS: Lazy<Mutex<BTreeMap<String, Vec<Value>>>> = Lazy::new(|| Mutex::new(load("backups.json")));
static HISTORY: Lazy<Mutex<Vec<Event>>> = Lazy::new(|| Mutex::new(load("history.json")));

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    let p = data_dir().join(name);
    match std::fs::read(&p) {
        Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|_| {
            // Bozuk dosyayı ezme: yedek değerler içinde olabilir.
            let _ = std::fs::rename(&p, data_dir().join(format!("{name}.bozuk-{}", now())));
            T::default()
        }),
        Err(_) => T::default(),
    }
}

/// Önce geçici dosyaya yaz, sonra yer değiştir: yarım kalan yazma yedeği bozmasın.
pub fn save<T: Serialize>(name: &str, v: &T) -> Res<()> {
    let p = data_dir().join(name);
    let tmp = data_dir().join(format!("{name}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(v).map_err(es)?).map_err(es)?;
    std::fs::rename(&tmp, &p).map_err(es)
}

pub fn settings() -> Settings {
    SETTINGS.lock().clone()
}

pub fn update_settings(f: impl FnOnce(&mut Settings)) -> Res<()> {
    let mut s = SETTINGS.lock();
    f(&mut s);
    save("settings.json", &*s)
}

pub fn backup_get(id: &str) -> Option<Vec<Value>> {
    BACKUPS.lock().get(id).cloned()
}

/// İlk yedek korunur: ikinci uygulama, kendi yazdığımız değeri "eski değer" sanmasın.
pub fn backup_put(id: &str, v: Vec<Value>) -> Res<()> {
    let mut b = BACKUPS.lock();
    if !b.contains_key(id) {
        b.insert(id.into(), v);
        save("backups.json", &*b)?;
    }
    Ok(())
}

pub fn backup_drop(id: &str) -> Res<()> {
    let mut b = BACKUPS.lock();
    b.remove(id);
    save("backups.json", &*b)
}

pub fn backup_ids() -> Vec<String> {
    BACKUPS.lock().keys().cloned().collect()
}

pub fn log(kind: &str, title: impl Into<String>, detail: impl Into<String>, undo: Option<String>) {
    let mut h = HISTORY.lock();
    h.push(Event { time: now(), kind: kind.into(), title: title.into(), detail: detail.into(), undo });
    let extra = h.len().saturating_sub(500);
    h.drain(..extra);
    let _ = save("history.json", &*h);
}

pub fn history() -> Vec<Event> {
    HISTORY.lock().iter().rev().cloned().collect()
}
