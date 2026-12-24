//! Ekran kartı sürücüsünün kendi ayarları. AMD: ADLX (amdadlx64.dll), NVIDIA: NVAPI (nvapi64.dll).
//! İki kitaplık da sürücüyle birlikte gelir; yalnızca System32'den yüklenir. Değişiklikten önceki değerler yedeklenir.
use crate::{store, util::*};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr};
use windows::core::{PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

static LOCK: Mutex<()> = Mutex::new(());
/// Sahte sürücünün tek bir durumu var; onu kullanan testler sırayla çalışsın.
#[cfg(test)]
pub static TEST: Mutex<()> = Mutex::new(());
pub const BACKUP: &str = "gpu";

/// Bir sürücü ayarının anlatımı. `rec`: önerilen değer; `None` ise kullanıcının tercihidir.
pub struct Spec {
    pub key: &'static str,
    pub title: &'static str,
    pub what: &'static str,
    pub on: i64,
    pub off: i64,
    pub rec: Option<i64>,
    /// Bu ayar açıkken FPS'i bir sayıda tutar.
    pub caps: bool,
}

const AMD: &[Spec] = &[
    Spec { key: "vsync", title: "Dikey yenilemeyi bekle (VSync)", what: "Açıkken FPS ekranının Hz değerini geçemez ve gecikme artar. Önerilen: her zaman kapalı.", on: 3, off: 0, rec: Some(0), caps: true },
    Spec { key: "frtc", title: "Kare hızı hedefi (FRTC)", what: "Sürücü FPS'i senin yazdığın sayıda durdurur.", on: 1, off: 0, rec: Some(0), caps: true },
    Spec { key: "chill", title: "Radeon Chill", what: "Sen hareketsizken FPS'i düşürür, hareket edince de üst sınırda tutar. Güç tasarrufu içindir.", on: 1, off: 0, rec: Some(0), caps: true },
    Spec { key: "esync", title: "Gelişmiş Eşitleme", what: "Ekran yırtılmasını azaltır ama bazı oyunlarda takılma yapar.", on: 1, off: 0, rec: Some(0), caps: false },
    Spec { key: "mlaa", title: "Morfolojik kenar yumuşatma", what: "Oyunun görüntüsünü sonradan bulanıklaştırır, ekran kartına ek yük bindirir.", on: 1, off: 0, rec: Some(0), caps: false },
    Spec { key: "aniso", title: "Eşyönsüz filtrelemeyi zorla", what: "Doku kalitesini oyunun ayarını yok sayarak yükseltir.", on: 1, off: 0, rec: Some(0), caps: false },
    Spec { key: "tess", title: "Mozaik döşemeyi AMD'ye bırak", what: "Aşırı geometriyi AMD'nin oyun oyun belirlediği düzeyde tutar.", on: 0, off: 1, rec: Some(0), caps: false },
    Spec { key: "antilag", title: "Radeon Anti-Lag", what: "Fare tıklaması ile ekran arasındaki gecikmeyi azaltır. FPS'i artırmaz.", on: 1, off: 0, rec: Some(1), caps: false },
    Spec { key: "boost", title: "Radeon Boost", what: "Hızlı dönerken çözünürlüğü düşürerek FPS kazandırır; o anda görüntü biraz bulanıklaşır. Yalnızca destekleyen oyunlarda çalışır.", on: 1, off: 0, rec: None, caps: false },
    Spec { key: "afmf", title: "Kare üretme (AFMF)", what: "Sürücü iki kare arasına yapay kare ekler, ekranda görünen FPS belirgin artar. Gecikmeyi yükselttiği için Valorant gibi rekabetçi oyunlarda açma.", on: 1, off: 0, rec: None, caps: false },
];

const NV: &[Spec] = &[
    Spec { key: "vsync", title: "Dikey eşitleme (VSync)", what: "Açıkken FPS ekranının Hz değerini geçemez ve gecikme artar. Önerilen: kapalı.", on: 0x47814940, off: 0x08416747, rec: Some(0x08416747), caps: true },
    Spec { key: "frl", title: "En yüksek kare hızı sınırı", what: "Sürücü FPS'i senin yazdığın sayıda durdurur.", on: 0, off: 0, rec: Some(0), caps: true },
    Spec { key: "pstate", title: "En yüksek performansı tercih et", what: "Kartın oyun sırasında saat hızını düşürmesini engeller.", on: 1, off: 5, rec: Some(1), caps: false },
    Spec { key: "prerender", title: "Düşük gecikme modu", what: "Sırada bekleyen kareyi bire indirir, fare gecikmesi azalır. FPS'i artırmaz.", on: 1, off: 0, rec: Some(1), caps: false },
    Spec { key: "quality", title: "Doku filtreleme: yüksek performans", what: "Doku kalitesini az düşürüp ekran kartını hafifletir.", on: 0x14, off: 0, rec: Some(0x14), caps: false },
];

fn nv_id(key: &str) -> u32 {
    match key { "vsync" => 0x00A879CF, "frl" => 0x10835002, "pstate" => 0x1057EB71, "prerender" => 0x007BA09E, _ => 0x00CE2691 }
}

struct Lib(HMODULE);
impl Lib {
    unsafe fn open(name: &str) -> Option<Lib> {
        #[cfg(test)]
        if let Ok(p) = std::env::var(format!("ANKA_{}", name.split('.').next().unwrap_or(""))) {
            return windows::Win32::System::LibraryLoader::LoadLibraryW(PCWSTR(wide(&p).as_ptr())).ok().map(Lib);
        }
        LoadLibraryExW(PCWSTR(wide(name).as_ptr()), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok().map(Lib)
    }
    unsafe fn sym<T: Copy>(&self, name: &CStr) -> Option<T> {
        GetProcAddress(self.0, PCSTR(name.as_ptr() as *const u8)).map(|f| std::mem::transmute_copy(&f))
    }
}
impl Drop for Lib {
    fn drop(&mut self) {
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}

// ---------- AMD ----------

/// ADLX nesnesi: ilk alanı işlev tablosunu gösterir. Sıra numaraları AMD'nin yayımladığı C başlıklarındandır.
struct Obj(*mut c_void);
type Raw = *mut c_void;
impl Obj {
    unsafe fn f<T: Copy>(&self, i: usize) -> T {
        let table = *(self.0 as *const *const Raw);
        std::mem::transmute_copy(&*table.add(i))
    }
    unsafe fn child(&self, i: usize, gpu: Option<Raw>) -> Option<Obj> {
        let mut out: Raw = std::ptr::null_mut();
        let r = match gpu {
            Some(g) => self.f::<unsafe extern "system" fn(Raw, Raw, *mut Raw) -> i32>(i)(self.0, g, &mut out),
            None => self.f::<unsafe extern "system" fn(Raw, *mut Raw) -> i32>(i)(self.0, &mut out),
        };
        (ok(r) && !out.is_null()).then_some(Obj(out))
    }
    unsafe fn query(&self, name: &str) -> Option<Obj> {
        let mut out: Raw = std::ptr::null_mut();
        let id = wide(name);
        let r = self.f::<unsafe extern "system" fn(Raw, *const u16, *mut Raw) -> i32>(2)(self.0, id.as_ptr(), &mut out);
        (ok(r) && !out.is_null()).then_some(Obj(out))
    }
    unsafe fn get_bool(&self, i: usize) -> Option<bool> {
        let mut v = 0u8;
        ok(self.f::<unsafe extern "system" fn(Raw, *mut u8) -> i32>(i)(self.0, &mut v)).then_some(v != 0)
    }
    unsafe fn set_bool(&self, i: usize, v: bool) -> i32 {
        self.f::<unsafe extern "system" fn(Raw, u8) -> i32>(i)(self.0, v as u8)
    }
    unsafe fn get_int(&self, i: usize) -> Option<i32> {
        let mut v = 0i32;
        ok(self.f::<unsafe extern "system" fn(Raw, *mut i32) -> i32>(i)(self.0, &mut v)).then_some(v)
    }
    unsafe fn set_int(&self, i: usize, v: i32) -> i32 {
        self.f::<unsafe extern "system" fn(Raw, i32) -> i32>(i)(self.0, v)
    }
}
impl Drop for Obj {
    fn drop(&mut self) {
        unsafe {
            self.f::<unsafe extern "system" fn(Raw) -> i32>(1)(self.0);
        }
    }
}
fn ok(r: i32) -> bool {
    (0..=2).contains(&r) // ADLX_OK, ALREADY_ENABLED, ALREADY_INITIALIZED
}

struct Card {
    name: String,
    gpu: Obj,
}
/// Alanlar bildirim sırasıyla bırakılır: önce kartlar ve hizmetler, sonra ADLX kapanır, en son kitaplık boşaltılır.
struct Adlx {
    cards: Vec<Card>,
    s3d1: Option<Obj>,
    s3d: Obj,
    _end: Terminate,
    _lib: Lib,
}
struct Terminate(unsafe extern "C" fn() -> i32);
impl Drop for Terminate {
    fn drop(&mut self) {
        unsafe {
            (self.0)();
        }
    }
}

/// (tablo sırası, türü) : ayar nesnesini hizmetten alma sırası ve değeri okuma/yazma işlevleri.
fn amd_slots(key: &str) -> (usize, usize, usize) {
    match key {
        "antilag" => (3, 4, 5),
        "chill" => (4, 4, 8),
        "boost" => (5, 4, 7),
        "esync" => (7, 4, 5),
        "vsync" => (8, 5, 6),
        "frtc" => (9, 4, 7),
        "mlaa" => (11, 4, 5),
        "aniso" => (12, 4, 6),
        "tess" => (13, 4, 6),
        _ => (17, 4, 5), // afmf (IADLX3DSettingsServices1)
    }
}
fn amd_is_int(key: &str) -> bool {
    matches!(key, "vsync" | "tess")
}

impl Adlx {
    unsafe fn open() -> Option<Adlx> {
        let lib = Lib::open("amdadlx64.dll")?;
        let ver: unsafe extern "C" fn(*mut u64) -> i32 = lib.sym(c"ADLXQueryFullVersion")?;
        let init: unsafe extern "C" fn(u64, *mut Raw) -> i32 = lib.sym(c"ADLXInitialize")?;
        let term: unsafe extern "C" fn() -> i32 = lib.sym(c"ADLXTerminate")?;
        let mut v = 0u64;
        // Tanımadığımız bir ana sürümde işlev sırası değişmiş olabilir; tahmin yürütme.
        if !ok(ver(&mut v)) || !(1..=2).contains(&(v >> 48)) {
            return None;
        }
        let mut sys: Raw = std::ptr::null_mut();
        if !ok(init(v, &mut sys)) || sys.is_null() {
            return None;
        }
        let end = Terminate(term);
        // Sistem nesnesinin sayacı yoktur, ADLXTerminate ile kapanır.
        let sys = std::mem::ManuallyDrop::new(Obj(sys));
        let list = sys.child(1, None)?;
        let n = list.f::<unsafe extern "system" fn(Raw) -> u32>(3)(list.0);
        let mut cards = vec![];
        for i in 0..n.min(8) {
            let mut g: Raw = std::ptr::null_mut();
            if ok(list.f::<unsafe extern "system" fn(Raw, u32, *mut Raw) -> i32>(11)(list.0, i, &mut g)) && !g.is_null() {
                let gpu = Obj(g);
                let mut p: *const c_char = std::ptr::null();
                gpu.f::<unsafe extern "system" fn(Raw, *mut *const c_char) -> i32>(7)(gpu.0, &mut p);
                let name = if p.is_null() { "AMD Radeon".into() } else { CStr::from_ptr(p).to_string_lossy().to_string() };
                cards.push(Card { name, gpu });
            }
        }
        let s3d = sys.child(7, None)?;
        let s3d1 = s3d.query("IADLX3DSettingsServices1");
        (!cards.is_empty()).then_some(Adlx { cards, s3d1, s3d, _end: end, _lib: lib })
    }
    unsafe fn setting(&self, card: &Card, key: &str) -> Option<Obj> {
        let slot = amd_slots(key).0;
        let o = if key == "afmf" { self.s3d1.as_ref()?.child(slot, None)? } else { self.s3d.child(slot, Some(card.gpu.0))? };
        o.get_bool(3)?.then_some(o)
    }
    unsafe fn read(&self, card: &Card, key: &str) -> Option<i64> {
        let o = self.setting(card, key)?;
        let g = amd_slots(key).1;
        if amd_is_int(key) { o.get_int(g).map(i64::from) } else { o.get_bool(g).map(i64::from) }
    }
    unsafe fn detail(&self, card: &Card, key: &str) -> Option<String> {
        let o = self.setting(card, key)?;
        match key {
            "frtc" => o.get_int(6).map(|v| format!("{v} FPS")),
            "chill" => Some(format!("{}–{} FPS", o.get_int(6)?, o.get_int(7)?)),
            _ => None,
        }
    }
    unsafe fn write(&self, card: &Card, key: &str, v: i64) -> Res<()> {
        let o = self.setting(card, key).ok_or("Kartın bu ayarı desteklemiyor.")?;
        let s = amd_slots(key).2;
        let r = if amd_is_int(key) { o.set_int(s, v as i32) } else { o.set_bool(s, v != 0) };
        if !ok(r) {
            return Err(format!("AMD sürücüsü kabul etmedi (kod {r})."));
        }
        // Sürücünün "tamam" demesi yetmez: geri okuyarak doğrula.
        for _ in 0..10 {
            if self.read(card, key) == Some(v) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        Err("AMD sürücüsü değeri değiştirmedi.".into())
    }
}

// ---------- NVIDIA ----------

const NV_SIZE: usize = 12320; // NVDRS_SETTING_V1
/// 4 bayt hizalı ham yapı; kullanılan alanların konumları aşağıdaki sabitlerdedir.
#[repr(C, align(8))]
struct NvSetting([u8; NV_SIZE]);
const O_ID: usize = 4100;
const O_TYPE: usize = 4104;
const O_PREDEF: usize = 4112;
const O_CURRENT: usize = 4120 + 4100;
impl NvSetting {
    fn new(id: u32) -> Box<Self> {
        let mut s = Box::new(NvSetting([0; NV_SIZE]));
        s.put(0, NV_SIZE as u32 | 1 << 16);
        s.put(O_ID, id);
        s
    }
    fn put(&mut self, o: usize, v: u32) {
        self.0[o..o + 4].copy_from_slice(&v.to_le_bytes());
    }
    fn get(&self, o: usize) -> u32 {
        u32::from_le_bytes(self.0[o..o + 4].try_into().unwrap())
    }
}

struct Nv {
    q: unsafe extern "C" fn(u32) -> Raw,
    session: Raw,
    profile: Raw,
    _lib: Lib,
}
impl Nv {
    unsafe fn f<T: Copy>(q: unsafe extern "C" fn(u32) -> Raw, id: u32) -> Option<T> {
        let p = q(id);
        (!p.is_null()).then(|| std::mem::transmute_copy(&p))
    }
    unsafe fn open() -> Option<Nv> {
        let lib = Lib::open("nvapi64.dll")?;
        let q: unsafe extern "C" fn(u32) -> Raw = lib.sym(c"nvapi_QueryInterface")?;
        if Self::f::<unsafe extern "C" fn() -> i32>(q, 0x0150e828)?() != 0 {
            return None;
        }
        let mut n = Nv { q, session: std::ptr::null_mut(), profile: std::ptr::null_mut(), _lib: lib };
        let good = Self::f::<unsafe extern "C" fn(*mut Raw) -> i32>(q, 0x0694d52e)?(&mut n.session) == 0
            && Self::f::<unsafe extern "C" fn(Raw) -> i32>(q, 0x375dbd6b)?(n.session) == 0
            && Self::f::<unsafe extern "C" fn(Raw, *mut Raw) -> i32>(q, 0xda8466a0)?(n.session, &mut n.profile) == 0;
        good.then_some(n)
    }
    /// (değer, kullanıcı mı koymuş). Hiç ayarlanmamışsa sürücü varsayılanı geçerlidir.
    unsafe fn read(&self, key: &str) -> Option<(i64, bool)> {
        let mut s = NvSetting::new(nv_id(key));
        let get = Self::f::<unsafe extern "C" fn(Raw, Raw, u32, *mut NvSetting) -> i32>(self.q, 0x73bf8338)?;
        match get(self.session, self.profile, nv_id(key), &mut *s) {
            0 => Some((s.get(O_CURRENT) as i64, s.get(O_PREDEF) == 0)),
            _ => Some((nv_default(key), false)),
        }
    }
    unsafe fn write(&self, key: &str, v: Option<i64>) -> Res<()> {
        let id = nv_id(key);
        let r = match v {
            Some(v) => {
                let mut s = NvSetting::new(id);
                s.put(O_TYPE, 0); // DWORD
                s.put(O_CURRENT, v as u32);
                Self::f::<unsafe extern "C" fn(Raw, Raw, *mut NvSetting) -> i32>(self.q, 0x577dd202).map(|f| f(self.session, self.profile, &mut *s))
            }
            None => Self::f::<unsafe extern "C" fn(Raw, Raw, u32) -> i32>(self.q, 0x53f0381e).map(|f| f(self.session, self.profile, id)),
        };
        if r != Some(0) {
            return Err(format!("NVIDIA sürücüsü kabul etmedi (kod {}).", r.unwrap_or(-1)));
        }
        match Self::f::<unsafe extern "C" fn(Raw) -> i32>(self.q, 0xfcbc7e14).map(|f| f(self.session)) {
            Some(0) => Ok(()),
            r => Err(format!("NVIDIA ayarı kaydedilemedi (kod {}).", r.unwrap_or(-1))),
        }
    }
}
impl Drop for Nv {
    fn drop(&mut self) {
        unsafe {
            if let Some(f) = Self::f::<unsafe extern "C" fn(Raw) -> i32>(self.q, 0xdad9cff8) {
                f(self.session);
            }
            if let Some(f) = Self::f::<unsafe extern "C" fn() -> i32>(self.q, 0xd22bdd7e) {
                f();
            }
        }
    }
}
fn nv_default(key: &str) -> i64 {
    match key { "vsync" => 0x60925292, "pstate" => 5, _ => 0 }
}

// ---------- Ortak ----------

fn row(card: &str, id: String, s: &Spec, v: i64, detail: Option<String>) -> Value {
    // "Uygulama belirler" gibi ara değerler önerilenden farklıysa sorun sayılmaz; yalnızca FPS'i tutan açık ayarlar işaretlenir.
    let capping = s.caps && match s.key { "vsync" => v == s.on, "frl" => v != 0, _ => v == 1 };
    json!({"id": id, "card": card, "key": s.key, "title": s.title, "what": s.what, "on": v == s.on && s.key != "frl" || s.key == "frl" && v != 0,
        "rec": s.rec.map(|r| if s.key == "frl" { false } else { r == s.on }), "best": s.rec.map_or(true, |r| r == v), "capping": capping,
        "detail": detail.filter(|_| capping), "locked": s.key == "frl" && v == 0})
}

/// Bulunan kartlar ve sürücü ayarlarının şu anki hâli.
pub fn list() -> Value {
    let _g = LOCK.lock();
    let (mut items, mut cards) = (vec![], vec![]);
    unsafe {
        if let Some(a) = Adlx::open() {
            for (i, c) in a.cards.iter().enumerate() {
                cards.push(json!({"vendor": "AMD", "name": c.name}));
                for s in AMD {
                    if let Some(v) = a.read(c, s.key) {
                        items.push(row(&c.name, format!("amd:{i}:{}", s.key), s, v, a.detail(c, s.key)));
                    }
                }
            }
        }
        if let Some(n) = Nv::open() {
            cards.push(json!({"vendor": "NVIDIA", "name": "NVIDIA GeForce"}));
            for s in NV {
                if let Some((v, _)) = n.read(s.key) {
                    items.push(row("NVIDIA GeForce", format!("nv:0:{}", s.key), s, v, (s.key == "frl").then(|| format!("{v} FPS"))));
                }
            }
        }
    }
    json!({"cards": cards, "items": items, "undo": store::backup_get(BACKUP).is_some()})
}

/// FPS'i şu an bir sayıda tutan sürücü ayarlarının adları.
pub fn capping() -> Vec<String> {
    list()["items"].as_array().into_iter().flatten().filter(|x| x["capping"] == json!(true)).filter_map(|x| x["title"].as_str().map(String::from)).collect()
}

/// Bütün ayarların ham değerleri: geri alma için.
unsafe fn snapshot() -> Vec<Value> {
    let mut v = vec![];
    if let Some(a) = Adlx::open() {
        for (i, c) in a.cards.iter().enumerate() {
            v.extend(AMD.iter().filter_map(|s| a.read(c, s.key).map(|x| json!([format!("amd:{i}:{}", s.key), x]))));
        }
    }
    if let Some(n) = Nv::open() {
        v.extend(NV.iter().filter_map(|s| n.read(s.key).map(|(x, user)| json!([format!("nv:0:{}", s.key), if user { json!(x) } else { Value::Null }]))));
    }
    v
}

unsafe fn write(id: &str, v: Option<i64>) -> Res<()> {
    let p: Vec<&str> = id.split(':').collect();
    let [vendor, card, key] = p[..] else { return Err("Bilinmeyen ayar.".into()) };
    match vendor {
        "amd" if AMD.iter().any(|s| s.key == key) => {
            let a = Adlx::open().ok_or("AMD sürücüsüne ulaşılamadı. AMD Software: Adrenalin Edition kurulu olmalı.")?;
            let c = card.parse::<usize>().ok().and_then(|i| a.cards.get(i)).ok_or("Kart bulunamadı.")?;
            a.write(c, key, v.ok_or("değer yok")?)
        }
        "nv" if NV.iter().any(|s| s.key == key) => Nv::open().ok_or("NVIDIA sürücüsüne ulaşılamadı.")?.write(key, v),
        _ => Err("Bilinmeyen ayar.".into()),
    }
}

fn spec(id: &str) -> Res<&'static Spec> {
    let (list, key) = if id.starts_with("amd:") { (AMD, id.rsplit(':').next()) } else { (NV, id.rsplit(':').next()) };
    list.iter().find(|s| Some(s.key) == key).ok_or_else(|| "Bilinmeyen ayar.".into())
}

pub fn set(id: &str, on: bool) -> Res<()> {
    let s = spec(id)?;
    if s.key == "frl" && on {
        return Err("FPS sınırını NVIDIA Uygulaması'ndan ayarlayabilirsin.".into());
    }
    let _g = LOCK.lock();
    unsafe {
        store::backup_put(BACKUP, snapshot())?;
        write(id, Some(if on { s.on } else { s.off }))?;
    }
    store::log("sürücü", format!("{}: {}", s.title, if on { "açıldı" } else { "kapatıldı" }), s.what, Some(BACKUP.into()));
    Ok(())
}

/// Önerilen değerleri uygular; (uygulananlar, hatalar).
pub fn recommended() -> Res<(Vec<String>, Vec<String>)> {
    let (mut done, mut errs) = (vec![], vec![]);
    let _g = LOCK.lock();
    unsafe {
        let now = snapshot();
        if now.is_empty() {
            return Err("AMD veya NVIDIA sürücüsüne ulaşılamadı. AMD için AMD Software: Adrenalin Edition kurulu olmalı.".into());
        }
        store::backup_put(BACKUP, now.clone())?;
        for x in &now {
            let id = x[0].as_str().unwrap_or("");
            let s = spec(id)?;
            let Some(r) = s.rec.filter(|r| x[1].as_i64() != Some(*r)) else { continue };
            if x[1].is_null() && r == nv_default(s.key) {
                continue; // zaten sürücü varsayılanı
            }
            match write(id, Some(r)) {
                Ok(_) => done.push(s.title.to_string()),
                Err(e) => errs.push(format!("{}: {e}", s.title)),
            }
        }
    }
    if !done.is_empty() {
        store::log("sürücü", "Önerilen ekran kartı ayarları uygulandı", done.join(", "), Some(BACKUP.into()));
    }
    Ok((done, errs))
}

pub fn undo() -> Res<()> {
    let old = store::backup_get(BACKUP).ok_or("Geri alınacak sürücü ayarı yok.")?;
    let _g = LOCK.lock();
    let mut errs = vec![];
    unsafe {
        let now = snapshot();
        for x in &old {
            if now.contains(x) {
                continue;
            }
            if let Err(e) = write(x[0].as_str().unwrap_or(""), x[1].as_i64()) {
                errs.push(e);
            }
        }
        // AMD bazı ayarları birbirini kapatacak biçimde bağlar (ör. Anti-Lag ile Chill): ikinci tur eksikleri tamamlar.
        if errs.is_empty() {
            let now = snapshot();
            for x in old.iter().filter(|x| !now.contains(x)) {
                if let Err(e) = write(x[0].as_str().unwrap_or(""), x[1].as_i64()) {
                    errs.push(e);
                }
            }
        }
    }
    if !errs.is_empty() {
        return Err(errs.join("\n"));
    }
    store::backup_drop(BACKUP)?;
    store::log("geri", "Ekran kartı ayarları geri alındı", "Önceki değerler geri yüklendi.", None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nv_layout_matches_header() {
        let s = NvSetting::new(7);
        assert_eq!((s.get(0), s.get(O_ID)), (0x13020, 7));
        assert_eq!(O_CURRENT + 4100, NV_SIZE);
    }

    #[test]
    fn every_recommendation_is_a_known_value() {
        for s in AMD.iter().chain(NV) {
            assert!(s.rec.map_or(true, |r| r == s.on || r == s.off), "{}", s.key);
        }
    }

    /// Resmî başlıklarla derlenmiş sahte sürücü kitaplıklarına karşı (dev/mock-gpu.cpp). Ortam değişkeni yoksa atlanır.
    #[test]
    fn against_mock_drivers() {
        if std::env::var("ANKA_amdadlx64").is_err() {
            eprintln!("sahte sürücü yok, atlandı");
            return;
        }
        let _l = TEST.lock();
        let _ = store::backup_drop(BACKUP);
        let get = |l: &Value, id: &str| l["items"].as_array().unwrap().iter().find(|x| x["id"] == json!(id)).cloned().unwrap();
        let l = list();
        eprintln!("{}", serde_json::to_string_pretty(&l["cards"]).unwrap());
        assert_eq!(l["cards"].as_array().unwrap().len(), 2);
        assert_eq!(l["cards"][0]["name"], "Sahte Radeon");
        let frtc = get(&l, "amd:0:frtc");
        assert_eq!((&frtc["capping"], &frtc["detail"]), (&json!(true), &json!("164 FPS")));
        assert!(!l["items"].as_array().unwrap().iter().any(|x| x["id"] == json!("amd:0:boost")), "desteklenmeyen ayar listelenmemeli");
        assert_eq!(get(&l, "nv:0:frl")["detail"], "141 FPS");
        assert!(capping().len() >= 2);
        let before = unsafe { snapshot() };
        let (done, errs) = recommended().unwrap();
        assert!(errs.is_empty(), "{errs:?}");
        assert!(done.len() >= 5, "{done:?}");
        let l = list();
        assert!(capping().is_empty(), "{:?} {:?}", capping(), unsafe { snapshot() });
        assert!(l["items"].as_array().unwrap().iter().all(|x| x["best"] == json!(true)), "{l}");
        assert_eq!(get(&l, "amd:0:antilag")["on"], json!(true));
        set("amd:0:afmf", true).unwrap();
        assert_eq!(get(&list(), "amd:0:afmf")["on"], json!(true));
        assert!(set("amd:9:vsync", true).is_err() && set("amd:0:yok", true).is_err() && set("nv:0:frl", true).is_err());
        undo().unwrap();
        assert_eq!(unsafe { snapshot() }, before, "her değer aynen dönmeli");
        assert!(undo().is_err());
    }
}
