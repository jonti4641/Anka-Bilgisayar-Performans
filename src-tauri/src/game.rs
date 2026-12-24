//! Oyun Modu (oyun açılınca devreye girer, kapanınca her şeyi geri alır) ve gerçek FPS ölçümü.
use crate::{diag, frameless, store, tweaks, util::*};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;

/// Kısılmayanlar: ses, sohbet, kayıt, çevre birimi ve ekran kartı yazılımları, güvenlik.
const KEEP: &[&str] = &[
    "anka.exe", "presentmon.exe", "discord.exe", "discordptb.exe", "discordcanary.exe", "spotify.exe", "obs64.exe", "streamlabs obs.exe", "ts3client_win64.exe",
    "voicemeeter.exe", "voicemeeterpro.exe", "voicemeeter8x64.exe", "steam.exe", "epicgameslauncher.exe", "lghub.exe", "lghub_agent.exe", "icue.exe",
    "steelseriesgg.exe", "razer synapse 3.exe", "rzsynapse.exe", "msiafterburner.exe", "rtss.exe", "nvcontainer.exe", "nvidia app.exe", "nvidia overlay.exe",
    "radeonsoftware.exe", "avp.exe", "avpui.exe", "vgtray.exe", "vgc.exe", "faceitclient.exe", "riotclientservices.exe", "robloxcrashhandler.exe", "msedgewebview2.exe",
];

struct Touched { pid: u32, born: u64, prio: u32 }

struct Session {
    game: store::Game,
    pid: u32,
    since: u64,
    touched: Vec<Touched>,
    guarded: bool,
}
static SESSION: Lazy<Mutex<Option<Session>>> = Lazy::new(Default::default);

/// Çökme ya da elektrik kesintisinden sonra güç planını geri alabilmek için diske yazılır.
#[derive(Serialize, Deserialize, Default)]
struct Pending { power: String }

unsafe fn born(h: HANDLE) -> u64 {
    let (mut c, mut e, mut k, mut u) = Default::default();
    match GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) {
        Ok(_) => ((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64,
        Err(_) => 0,
    }
}

unsafe fn eco(h: HANDLE, on: bool) {
    let s = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
        StateMask: if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
    };
    let _ = SetProcessInformation(h, ProcessPowerThrottling, &s as *const _ as *const _, std::mem::size_of_val(&s) as u32);
}

/// Oyunun kendisi ve başlattığı süreçler.
fn family(root: u32, procs: &[diag::Proc]) -> HashSet<u32> {
    let mut set = HashSet::from([root]);
    loop {
        let n = set.len();
        set.extend(procs.iter().filter(|p| set.contains(&p.parent)).map(|p| p.pid).collect::<Vec<_>>());
        if set.len() == n {
            return set;
        }
    }
}

fn throttle_background(game: u32) -> Vec<Touched> {
    let procs = diag::processes();
    let fam = family(game, &procs);
    let win = env("SystemRoot").to_lowercase();
    let mut out = vec![];
    unsafe {
        let mut me = 0;
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut me);
        for p in procs.iter().filter(|p| p.pid > 4 && !fam.contains(&p.pid)) {
            let mut sid = 0;
            // Yalnızca kullanıcı oturumundaki, Windows klasörü dışındaki uygulamalar.
            if ProcessIdToSessionId(p.pid, &mut sid).is_err() || sid != me || KEEP.contains(&p.exe.to_lowercase().as_str()) {
                continue;
            }
            let path = frameless::exe_path(p.pid).to_lowercase();
            if path.is_empty() || path.starts_with(&win) || path.contains("kaspersky") || path.contains("windowsapps\\microsoftwindows.") {
                continue;
            }
            let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, false, p.pid) else { continue };
            let prio = GetPriorityClass(h);
            if prio == NORMAL_PRIORITY_CLASS.0 && SetPriorityClass(h, BELOW_NORMAL_PRIORITY_CLASS).is_ok() {
                eco(h, true);
                out.push(Touched { pid: p.pid, born: born(h), prio });
            }
            let _ = CloseHandle(h);
        }
    }
    out
}

fn restore_background(t: &[Touched]) {
    for x in t {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION, false, x.pid) else { continue };
            // Aynı numara bu arada başka bir sürece verilmiş olabilir.
            if born(h) == x.born {
                let _ = SetPriorityClass(h, PROCESS_CREATION_FLAGS(x.prio));
                eco(h, false);
            }
            let _ = CloseHandle(h);
        }
    }
}

pub fn find_running(games: &[store::Game]) -> Option<(store::Game, u32)> {
    let procs = diag::processes();
    for g in games {
        for p in procs.iter().filter(|p| p.exe.eq_ignore_ascii_case(&g.exe)) {
            if g.exe.eq_ignore_ascii_case("javaw.exe") && !frameless::has_window(p.pid, "Minecraft") {
                continue;
            }
            return Some((g.clone(), p.pid));
        }
    }
    None
}

fn restore_power() {
    let p: Pending = store::load("oyun-oturumu.json");
    if p.power.len() == 36 {
        let _ = tweaks::power_set(&p.power);
    }
    let _ = std::fs::remove_file(data_dir().join("oyun-oturumu.json"));
}

fn begin(game: store::Game, pid: u32) -> Session {
    let prev = tweaks::power_active();
    let power = store::save("oyun-oturumu.json", &Pending { power: prev }).is_ok() && tweaks::power_max().is_ok();
    // Hile korumalı oyunun sürecine erişilmez; kazanç arka planı kısmaktan gelir.
    if !game.protected {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                let _ = SetPriorityClass(h, ABOVE_NORMAL_PRIORITY_CLASS);
                let _ = CloseHandle(h);
            }
        }
    }
    let touched = throttle_background(pid);
    store::log("oyun", format!("{} için Oyun Modu açıldı", game.name), format!("{} arka plan süreci kısıldı, {}", touched.len(), if power { "güç planı tam performansa alındı." } else { "güç planı değiştirilemedi." }), None);
    Session { game, pid, since: now(), touched, guarded: false }
}

fn end(s: Session) {
    restore_background(&s.touched);
    restore_power();
    store::log("oyun", format!("{} kapandı, her şey eski hâline döndü", s.game.name), format!("{} dakika oynandı.", (now() - s.since) / 60), None);
}

pub fn watch(pm: std::path::PathBuf, emit: impl Fn(Value) + Send + Clone + 'static) {
    if data_dir().join("oyun-oturumu.json").exists() {
        restore_power();
    }
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(4));
        if PROVING.load(Ordering::SeqCst) {
            continue;
        }
        let cfg = store::settings();
        let mut s = SESSION.lock();
        let run = if cfg.game_mode { find_running(&cfg.games) } else { None };
        let same = matches!((&*s, &run), (Some(a), Some((_, pid))) if a.pid == *pid);
        if same {
            // Nöbetçi: oyun oturduktan sonra, oturum başına bir kez.
            if let Some(x) = s.as_mut().filter(|x| cfg.guard && !x.guarded && now() - x.since >= 240) {
                x.guarded = true;
                let (pm, exe, emit) = (pm.clone(), x.game.exe.clone(), emit.clone());
                std::thread::spawn(move || {
                    if let Ok(Some(a)) = sample(&pm, &exe, 20).and_then(|m| crate::guard::add(&m).map(|a| a.map(|a| json!({"game": m.game, "alert": a})))) {
                        emit(a);
                    }
                });
            }
            continue;
        }
        if let Some(old) = s.take() {
            end(old);
        }
        if let Some((g, pid)) = run {
            // Yolu hatırla: ekran kartı tercihi exe yoluna göre kaydedilir.
            let path = frameless::exe_path(pid);
            if g.path != path && !path.is_empty() {
                let _ = store::update_settings(|c| {
                    if let Some(x) = c.games.iter_mut().find(|x| x.exe == g.exe) {
                        x.path = path;
                    }
                });
            }
            *s = Some(begin(g, pid));
        }
    });
}

pub fn shutdown() {
    live_stop();
    if let Some(s) = SESSION.lock().take() {
        end(s);
    }
}

pub fn status() -> Value {
    let s = SESSION.lock();
    json!(s.as_ref().map(|s| json!({"game": s.game.name, "exe": s.game.exe, "since": s.since, "count": s.touched.len()})))
}

const GPU_KEY: &str = "Software\\Microsoft\\DirectX\\UserGpuPreferences";
pub fn gpu_pref(path: &str) -> bool {
    tweaks::reg_value("HKCU", GPU_KEY, path).as_str().and_then(|t| tweaks::kv_get(t, "GpuPreference")).as_deref() == Some("2")
}
pub fn set_gpu_pref(exe: &str, on: bool) -> Res<()> {
    let g = store::settings().games.into_iter().find(|g| g.exe == exe).ok_or("Oyun listede yok.")?;
    if g.path.is_empty() {
        return Err("Oyunu bir kez Oyun Modu açıkken başlat; Anka yolunu öğrensin.".into());
    }
    let cur = tweaks::reg_value("HKCU", GPU_KEY, &g.path);
    let next = tweaks::kv_set(cur.as_str().unwrap_or(""), "GpuPreference", on.then_some("2"));
    if next.is_empty() { tweaks::reg_delete("HKCU", GPU_KEY, &g.path) } else { tweaks::reg_write("HKCU", GPU_KEY, &g.path, &json!(next)) }?;
    store::log("oyun", format!("{}: güçlü ekran kartı {}", g.name, if on { "seçildi" } else { "tercihi kaldırıldı" }), g.path, None);
    Ok(())
}

// ---------- FPS ölçümü: Intel'in açık kaynaklı PresentMon aracı ----------

/// github.com/GameTechDev/PresentMon v2.4.1 x64. Dosya değiştirilmişse çalıştırılmaz.
const PM_SHA: &str = "d74183e7ae630f72cd3690be0373ecbfdc6cbb86578148aab8fa2a7166068f34";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Measure {
    pub time: u64,
    pub game: String,
    pub label: String,
    pub fps: f64,
    pub low1: f64,
    pub frames: u64,
    /// "gpu" | "cpu" | "cap" | "" : kareyi bekleten taraf. "cap": FPS bir sınıra takılı.
    pub limit: String,
    /// Takılınan sınır (FPS).
    pub cap: f64,
    /// Oyunun bulunduğu ekran ve hızı.
    pub screen: String,
    pub hz: f64,
    /// Sınır, oyunun bulunmadığı ekranın hızına eşit.
    pub other: bool,
}

/// Oyunların, sürücülerin ve ekranların kullandığı yaygın sınırlar.
const CAPS: &[f64] = &[30.0, 60.0, 75.0, 90.0, 100.0, 120.0, 144.0, 160.0, 165.0, 170.0, 180.0, 200.0, 240.0, 280.0, 300.0, 360.0, 480.0, 500.0];

/// FPS bir sınırda mı duruyor? Ekran kartı boştayken karelerin çoğu aynı aralıkla geliyorsa ve hız bilinen bir sınırın
/// hemen altındaysa evet. `steady`: ortancaya ±%8 yakın karelerin oranı.
pub fn find_cap(fps: f64, steady: f64, gpu_bound: bool, hz: &[f64]) -> Option<f64> {
    if gpu_bound || steady < 0.5 {
        return None;
    }
    // Ekranın kendi hızı önce: 164 FPS'in sebebi 160 ya da 170 değil, 165 Hz ekrandır.
    let near = |c: &&f64| fps <= **c * 1.012 && fps >= **c * 0.965;
    let best = |l: &[f64]| l.iter().filter(near).min_by(|a, b| (*a - fps).abs().total_cmp(&(*b - fps).abs())).copied();
    best(hz).or_else(|| best(CAPS))
}

fn display_hz() -> Vec<f64> {
    diag::displays().iter().filter_map(|d| d["hz"].as_f64()).collect()
}

/// Oyunun durduğu ekran: (ad, Hz) ve diğer ekranların hızları. Bulunamazsa ana ekran varsayılır.
fn game_screen(list: &[Value], id: Option<&str>) -> (String, f64, Vec<f64>) {
    let Some(me) = list.iter().find(|d| id.is_some() && d["id"].as_str() == id).or(list.first()) else { return (String::new(), 0.0, vec![]) };
    let hz = |d: &Value| d["hz"].as_f64().unwrap_or(0.0);
    let others = list.iter().filter(|d| d["id"] != me["id"]).map(hz).collect();
    (diag::screen_name(me).into(), hz(me), others)
}

pub fn parse_csv(text: &str, hz: &[f64]) -> Res<Measure> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    let head: Vec<&str> = lines.next().ok_or("Ölçüm boş.")?.split(',').map(str::trim).collect();
    let col = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h.eq_ignore_ascii_case(n)));
    let ft = col(&["MsBetweenPresents", "FrameTime", "MsBetweenAppStart"]).ok_or("Ölçüm biçimi tanınmadı.")?;
    let (gpu, chain) = (col(&["MsGPUBusy", "GPUBusy"]), col(&["SwapChainAddress"]));
    let mut chains: HashMap<&str, (Vec<f64>, f64)> = HashMap::new();
    for l in lines {
        let c: Vec<&str> = l.split(',').collect();
        let Some(t) = c.get(ft).and_then(|v| v.trim().parse::<f64>().ok()).filter(|t| *t > 0.0 && t.is_finite()) else { continue };
        let e = chains.entry(chain.and_then(|i| c.get(i)).copied().unwrap_or("")).or_default();
        e.0.push(t);
        e.1 += gpu.and_then(|i| c.get(i)).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
    }
    // Oyun üstü paneller ayrı zincirdir; en çok kare üreten oyunun kendisidir.
    let (mut v, busy) = chains.into_values().max_by_key(|x| x.0.len()).unwrap_or_default();
    if v.len() < 60 {
        return Err("Yeterli kare yakalanamadı. Oyun önde ve hareketliyken yeniden dene.".into());
    }
    let (n, sum) = (v.len(), v.iter().sum::<f64>());
    v.sort_by(|a, b| b.total_cmp(a));
    let k = (n / 100).max(1);
    let low = 1000.0 * k as f64 / v[..k].iter().sum::<f64>();
    let fps = 1000.0 * n as f64 / sum;
    let mid = v[n / 2];
    let steady = v.iter().filter(|t| (*t / mid - 1.0).abs() < 0.08).count() as f64 / n as f64;
    let known = gpu.is_some() && busy > 0.0;
    let cap = find_cap(fps, steady, known && busy / sum > 0.9, hz);
    let limit = if cap.is_some() { "cap" } else if !known { "" } else if busy / sum > 0.9 { "gpu" } else { "cpu" };
    Ok(Measure { fps, low1: low, frames: n as u64, limit: limit.into(), cap: cap.unwrap_or(0.0), ..Default::default() })
}

static SAMPLING: Mutex<()> = Mutex::new(());

/// Ölçer ama kaydetmez.
fn sample(pm: &Path, exe: &str, secs: u32) -> Res<Measure> {
    let _one = SAMPLING.lock();
    let g = store::settings().games.into_iter().find(|g| g.exe == exe).ok_or("Oyun listede yok.")?;
    let Some((_, pid)) = find_running(std::slice::from_ref(&g)) else {
        return Err(format!("{} açık değil. Oyunu aç, maça ya da dünyaya gir, sonra ölç.", g.name));
    };
    let (sha, _) = crate::vt::sha256(&pm.to_string_lossy()).map_err(|_| "Ölçüm aracı bulunamadı; Anka'yı yeniden kur.".to_string())?;
    if sha != PM_SHA {
        return Err("Ölçüm aracının imzası tutmuyor, güvenlik için çalıştırılmadı. Anka'yı yeniden kur.".into());
    }
    let csv = data_dir().join("olcum.csv");
    let _ = std::fs::remove_file(&csv);
    let secs = secs.clamp(8, 120).to_string();
    run(pm, &["--process_name", &g.exe, "--output_file", &csv.to_string_lossy(), "--timed", &secs, "--terminate_after_timed",
        "--session_name", "AnkaOlcum", "--stop_existing_session", "--no_console_stats", "--no_track_input"])?;
    let text = std::fs::read_to_string(&csv).map_err(|_| "Kare yakalanamadı. Oyun önde miydi?".to_string())?;
    let _ = std::fs::remove_file(&csv);
    let (screen, hz, others) = game_screen(&diag::displays(), frameless::screen_of(pid).as_deref());
    // Önce oyunun kendi ekranı; o tutmazsa diğer ekranın hızına takılmış olabilir.
    let mut m = parse_csv(&text, &[hz])?;
    if m.limit != "cap" || (m.cap - hz).abs() > 1.0 {
        let o = parse_csv(&text, &others)?;
        if o.limit == "cap" && others.contains(&o.cap) {
            m = Measure { other: true, ..o };
        }
    }
    (m.screen, m.hz) = (screen, hz);
    m.time = now();
    m.game = g.name;
    Ok(m)
}

pub fn measure(pm: &Path, exe: &str, label: &str, secs: u32) -> Res<Measure> {
    let mut m = sample(pm, exe, secs)?;
    m.label = label.chars().take(40).collect();
    let mut all = measures();
    all.push(m.clone());
    let extra = all.len().saturating_sub(200);
    all.drain(..extra);
    store::save("olcumler.json", &all)?;
    store::log("oyun", format!("{}: {:.0} FPS ölçüldü", m.game, m.fps), format!("En düşük %1: {:.0} FPS, {}", m.low1, m.label), None);
    Ok(m)
}

pub fn measures() -> Vec<Measure> {
    let mut all: Vec<Measure> = store::load("olcumler.json");
    // 1.0 sürümü sınıra takılmış ölçümleri "işlemci sınırlıyor" diye kaydediyordu; ekran hızına bakarak düzelt.
    let hz = display_hz();
    for m in all.iter_mut().filter(|m| m.limit == "cpu") {
        if let Some(c) = hz.iter().find(|c| m.fps <= *c * 1.012 && m.fps >= *c * 0.98) {
            m.limit = "cap".into();
            m.cap = *c;
        }
    }
    all
}

// ---------- Canlı FPS (telefon ekranı ve ana sayfa) ----------

struct Live { pid: u32, asked: Instant, data: Value }
static LIVE: Lazy<Mutex<Option<Live>>> = Lazy::new(Default::default);

/// Son bir saniyenin karelerinden FPS; %1 düşük değer son on saniyeden.
pub fn live_stats(ms: &[f64]) -> Option<(f64, f64)> {
    let (mut sum, mut n) = (0.0, 0);
    for t in ms.iter().rev() {
        sum += t;
        n += 1;
        if sum >= 1000.0 { break; }
    }
    if n < 5 { return None; }
    let mut v = ms.to_vec();
    v.sort_by(|a, b| b.total_cmp(a));
    let k = (v.len() / 100).max(1);
    Some((1000.0 * n as f64 / sum, 1000.0 * k as f64 / v[..k].iter().sum::<f64>()))
}

/// Açık oyunun anlık FPS'i. İlk çağrı ölçümü başlatır, 12 saniye sorulmazsa ölçüm kendiliğinden durur.
pub fn live_fps(pm: &Path) -> Value {
    let mut l = LIVE.lock();
    if let Some(x) = l.as_mut() {
        x.asked = Instant::now();
        return x.data.clone();
    }
    if PROVING.load(Ordering::SeqCst) { return Value::Null; }
    let Some((g, pid)) = find_running(&store::settings().games) else { return Value::Null };
    if crate::vt::sha256(&pm.to_string_lossy()).map_or(true, |x| x.0 != PM_SHA) { return Value::Null; }
    let Ok(mut child) = hidden(pm).args(["--process_id", &pid.to_string(), "--output_stdout", "--session_name", "AnkaCanli", "--stop_existing_session", "--no_console_stats", "--no_track_input", "--terminate_on_proc_exit"])
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn() else { return Value::Null };
    let out = child.stdout.take().unwrap();
    let first = json!({"game": g.name, "fps": null});
    *l = Some(Live { pid: child.id(), asked: Instant::now(), data: first.clone() });
    drop(l);
    // Bekçi: kimse bakmıyorsa ölçümü kapat (oyun donsa, kare gelmese de).
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let stop = LIVE.lock().as_ref().map_or(true, |x| x.asked.elapsed().as_secs() > 12);
            if stop || child.try_wait().map_or(true, |s| s.is_some()) { break; }
        }
        let _ = child.kill();
        let _ = child.wait();
        *LIVE.lock() = None;
    });
    std::thread::spawn(move || {
        use std::io::BufRead;
        let mut n = 0u64;
        let (mut col, mut ms, mut total) = (None, std::collections::VecDeque::<f64>::new(), 0.0);
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            let c: Vec<&str> = line.split(',').map(str::trim).collect();
            let Some(i) = col else {
                col = c.iter().position(|h| h.eq_ignore_ascii_case("MsBetweenPresents"));
                continue;
            };
            let Some(t) = c.get(i).and_then(|v| v.parse::<f64>().ok()).filter(|t| *t > 0.0 && *t < 5000.0) else { continue };
            ms.push_back(t);
            total += t;
            n += 1;
            while total > 10_000.0 { total -= ms.pop_front().unwrap_or(total); }
            if n % 20 == 0 {
                if let (Some((f, low)), Some(x)) = (live_stats(ms.make_contiguous()), LIVE.lock().as_mut()) {
                    x.data = json!({"game": g.name, "fps": f, "low1": low});
                }
            }
        }
    });
    first
}

pub fn live_stop() {
    if let Some(x) = LIVE.lock().take() {
        let _ = run(sys32("taskkill.exe"), &["/PID", &x.pid.to_string(), "/F"]);
    }
}

// ---------- Kanıtlı ayar: dene, ölç, yalnızca kazandıranı bırak ----------

static PROVING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

pub fn prove_cancel() {
    STOP.store(true, Ordering::SeqCst);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Verdict { pub keep: bool, pub fps: f64, pub low1: f64, pub noise: f64 }

/// Kapalı-açık-açık-kapalı ölçümlerinden karar. Oyunun kendi oynaması iki kapalı ve iki açık ölçümün farkından bulunur;
/// kazanç bu oynamayı geçmiyorsa sayılmaz.
pub fn judge(a1: &Measure, b1: &Measure, b2: &Measure, a2: &Measure) -> Verdict {
    let gain = |f: fn(&Measure) -> f64| 100.0 * ((f(b1) + f(b2)) / (f(a1) + f(a2)) - 1.0);
    let noise = |f: fn(&Measure) -> f64| {
        let m = (f(a1) + f(a2) + f(b1) + f(b2)) / 4.0;
        100.0 * (f(a1) - f(a2)).abs().max((f(b1) - f(b2)).abs()) / m
    };
    let (avg, low): (fn(&Measure) -> f64, fn(&Measure) -> f64) = (|m| m.fps, |m| m.low1);
    let (ga, gl, na, nl) = (gain(avg), gain(low), noise(avg), noise(low));
    let win = (ga >= 2.0 && ga > na) || (gl >= 5.0 && gl > nl);
    let loss = (ga <= -2.0 && -ga > na) || (gl <= -5.0 && -gl > nl);
    Verdict { keep: win && !loss, fps: ga, low1: gl, noise: na.max(nl) }
}

struct Trial {
    key: &'static str,
    title: &'static str,
}

pub fn prove(pm: &Path, exe: &str, secs: u32, emit: &dyn Fn(Value)) -> Res<Value> {
    if PROVING.swap(true, Ordering::SeqCst) {
        return Err("Deneme zaten sürüyor.".into());
    }
    STOP.store(false, Ordering::SeqCst);
    // Oyun Modu denemenin içine karışmasın.
    if let Some(s) = SESSION.lock().take() {
        end(s);
    }
    let r = (|| {
        let g = store::settings().games.into_iter().find(|g| g.exe == exe).ok_or("Oyun listede yok.")?;
        let (_, pid) = find_running(std::slice::from_ref(&g)).ok_or(format!("{} açık değil. Oyunu aç, bir maça ya da dünyaya gir.", g.name))?;
        prove_inner(&g, pid, &|| sample(pm, exe, secs), emit)
    })();
    PROVING.store(false, Ordering::SeqCst);
    r
}

fn prove_inner(g: &store::Game, pid: u32, take: &dyn Fn() -> Res<Measure>, emit: &dyn Fn(Value)) -> Res<Value> {
    let mut trials = vec![];
    let gl = crate::gpu::list();
    let has_undo = gl["undo"] == json!(true);
    let gpu_todo = gl["items"].as_array().is_some_and(|a| a.iter().any(|x| x["best"] == json!(false)));
    // Kullanıcının kendi sürücü değişiklikleri için yedek varsa geri alma onları da götürürdü; o zaman sürücüyü denemeye katma.
    if gpu_todo && !has_undo {
        trials.push(Trial { key: "gpu", title: "Ekran kartı sürücü ayarları" });
    }
    if !tweaks::find("power")?.ops.iter().all(|o| o.active()) {
        trials.push(Trial { key: "power", title: "Tam performans güç planı" });
    }
    trials.push(Trial { key: "bg", title: "Arka planı kısma (Oyun Modu)" });
    let total = trials.len() * 4;
    let mut step = 0;
    let mut out = vec![];
    let (mut first, mut last): (Option<Measure>, Option<Measure>) = (None, None);
    for t in &trials {
        let prev_power = tweaks::power_active();
        let mut touched: Vec<Touched> = vec![];
        // Açık/kapalı geçişi. Hangi noktada durulursa durulsun kapalı hâle dönülebilmeli.
        let mut switch = |on: bool| -> Res<()> {
            match (t.key, on) {
                ("gpu", true) => match crate::gpu::recommended()? {
                    (done, errs) if done.is_empty() => Err(errs.join(" ")),
                    _ => Ok(()),
                },
                ("gpu", false) => if store::backup_get(crate::gpu::BACKUP).is_some() { crate::gpu::undo() } else { Ok(()) },
                ("power", true) => tweaks::power_max(),
                ("power", false) => tweaks::power_set(&prev_power),
                (_, true) => {
                    touched = throttle_background(pid);
                    Ok(())
                }
                _ => {
                    restore_background(&touched);
                    touched.clear();
                    Ok(())
                }
            }
        };
        let shot = |on: bool, step: &mut usize| -> Res<Measure> {
            if STOP.load(Ordering::SeqCst) {
                return Err("Deneme durduruldu.".into());
            }
            *step += 1;
            emit(json!({"step": *step, "total": total, "title": t.title, "on": on}));
            std::thread::sleep(Duration::from_secs(if cfg!(test) { 0 } else { 2 })); // sürücü ve işlemci yeni hâle otursun
            take()
        };
        let mut skipped = None;
        let res = (|| {
            let a1 = shot(false, &mut step)?;
            if let Err(e) = switch(true) {
                skipped = Some(e.clone());
                return Err(e);
            }
            let b1 = shot(true, &mut step)?;
            let b2 = shot(true, &mut step)?;
            switch(false)?;
            let a2 = shot(false, &mut step)?;
            Ok::<_, String>((a1, b1, b2, a2))
        })();
        match res {
            Ok((a1, b1, b2, a2)) => {
                let v = judge(&a1, &b1, &b2, &a2);
                if v.keep {
                    match t.key {
                        "power" => tweaks::apply(tweaks::find("power")?)?,
                        "bg" => store::update_settings(|s| s.game_mode = true)?,
                        _ => switch(true)?,
                    }
                } else if t.key == "bg" {
                    store::update_settings(|s| s.game_mode = false)?;
                }
                first.get_or_insert(a1.clone());
                last = Some(if v.keep { b2.clone() } else { a2.clone() });
                out.push(json!({"title": t.title, "keep": v.keep, "fps": v.fps, "low1": v.low1, "noise": v.noise,
                    "before": (a1.fps + a2.fps) / 2.0, "after": (b1.fps + b2.fps) / 2.0, "cap": a2.cap.max(b2.cap)}));
            }
            // Bu ayar bu bilgisayarda değiştirilemiyor: yarım kalanı geri al, diğerlerini denemeye devam et.
            Err(_) if skipped.is_some() => {
                if t.key != "power" || tweaks::power_active() != prev_power {
                    switch(false)?;
                }
                step += 3;
                out.push(json!({"title": t.title, "keep": false, "skipped": skipped}));
            }
            Err(e) => {
                switch(false)?;
                return Err(format!("{e} {} eski hâline döndürüldü.", t.title));
            }
        }
    }
    let kept: Vec<&str> = out.iter().filter(|x| x["keep"] == json!(true)).filter_map(|x| x["title"].as_str()).collect();
    store::log("oyun", format!("{} için kanıtlı ayar yapıldı", g.name), if kept.is_empty() { "Hiçbiri ölçülebilir kazanç vermedi, hepsi geri alındı.".into() } else { format!("Kazandırdığı için bırakılan: {}", kept.join(", ")) }, None);
    let mut all = measures();
    for (m, l) in [(first, "deneme öncesi"), (last, "deneme sonrası")] {
        if let Some(mut m) = m {
            m.label = l.into();
            all.push(m);
        }
    }
    store::save("olcumler.json", &all)?;
    Ok(json!({"results": out}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn csv(ms: f64, spikes: usize, busy: f64) -> String {
        let mut s = String::from("Application,ProcessID,SwapChainAddress,MsBetweenPresents,MsGPUBusy\n");
        for i in 0..1000 {
            s += &format!("g.exe,1,0xA,{},{busy}\n", if i < spikes { 10.0 } else { ms });
        }
        for _ in 0..100 {
            s += "g.exe,1,0xB,100.0,0\n"; // oyun üstü panel
        }
        s
    }

    #[test]
    fn fps_math() {
        let m = parse_csv(&csv(2.5, 0, 2.4), &[165.0]).unwrap();
        assert!((m.fps - 400.0).abs() < 0.01);
        assert_eq!((m.frames, m.limit.as_str()), (1000, "gpu"));
        let m = parse_csv(&csv(2.2, 10, 0.8), &[165.0]).unwrap();
        assert!((m.low1 - 100.0).abs() < 0.01, "{}", m.low1);
        assert_eq!(m.limit, "cpu");
    }

    #[test]
    fn capped_game_is_not_blamed_on_cpu() {
        // Kullanıcının durumu: 165 Hz ekran, 164 FPS, ekran kartı boşta.
        let m = parse_csv(&csv(6.1, 5, 2.0), &[165.0]).unwrap();
        assert_eq!((m.limit.as_str(), m.cap), ("cap", 165.0));
        assert_eq!(find_cap(163.0, 0.9, false, &[60.0]), Some(165.0));
        assert_eq!(find_cap(164.0, 0.9, true, &[165.0]), None, "ekran kartı doluysa sınır değildir");
        assert_eq!(find_cap(164.0, 0.3, false, &[165.0]), None, "dalgalanan FPS sınıra takılı değildir");
        assert_eq!(find_cap(402.0, 0.9, false, &[165.0]), None);
        assert_eq!(find_cap(239.0, 0.9, false, &[165.0]), Some(240.0));
    }

    /// Sahte sürücüyle: FPS sınırı sürücüdeyken Anka bunu bulup bırakmalı, işe yaramayanı geri almalı, kesilince iz bırakmamalı.
    #[test]
    fn prove_keeps_only_what_helps() {
        if std::env::var("ANKA_amdadlx64").is_err() {
            return;
        }
        let _l = crate::gpu::TEST.lock();
        let _ = store::backup_drop(crate::gpu::BACKUP);
        let before = crate::gpu::list()["items"].clone();
        let g = store::Game { name: "Deneme".into(), exe: "yok.exe".into(), ..Default::default() };
        // Üçüncü ölçümde oyun kapanıyor.
        let n = std::cell::Cell::new(0);
        let r = prove_inner(&g, 0, &|| { n.set(n.get() + 1); if n.get() == 3 { Err("Oyun kapandı.".into()) } else { Ok(Measure { fps: 164.0, low1: 80.0, ..Default::default() }) } }, &|_| {});
        assert!(r.unwrap_err().contains("eski hâline"));
        assert_eq!(crate::gpu::list()["items"], before, "yarıda kesilince her ayar geri dönmeli");
        // Sınır varken 164, kalkınca 230.
        let steps = std::cell::RefCell::new(vec![]);
        let take = || { let c = !crate::gpu::capping().is_empty(); Ok(Measure { fps: if c { 164.0 } else { 230.0 }, low1: 90.0, ..Default::default() }) };
        let r = prove_inner(&g, 0, &take, &|v| steps.borrow_mut().push(v["on"].clone())).unwrap();
        let r = r["results"].as_array().unwrap();
        assert_eq!((&r[0]["title"], &r[0]["keep"]), (&json!("Ekran kartı sürücü ayarları"), &json!(true)));
        assert!(r[1..].iter().all(|x| x["keep"] == json!(false)), "{r:?}");
        assert_eq!(steps.borrow()[..4], [json!(false), json!(true), json!(true), json!(false)]);
        assert!(crate::gpu::capping().is_empty(), "kazandıran ayar uygulanmış kalmalı");
        assert!(!store::settings().game_mode);
        crate::gpu::undo().unwrap();
        assert_eq!(crate::gpu::list()["items"], before);
    }

    #[test]
    fn live_window() {
        let v = vec![4.0; 1000];
        assert_eq!(live_stats(&v).map(|x| x.0.round()), Some(250.0));
        let mut v = vec![10.0; 500];
        v.extend(vec![5.0; 200]);
        assert_eq!(live_stats(&v).unwrap().0.round(), 200.0, "yalnızca son saniye");
        assert!(live_stats(&[4.0]).is_none());
    }

    #[test]
    fn uses_the_screen_the_game_is_on() {
        let l = [json!({"id": "D1", "hz": 240, "primary": true}), json!({"id": "D2", "hz": 165, "primary": false})];
        assert_eq!(game_screen(&l, Some("D1")), ("ana ekran".into(), 240.0, vec![165.0]));
        assert_eq!(game_screen(&l, Some("D2")), ("yan ekran".into(), 165.0, vec![240.0]));
        assert_eq!(game_screen(&l, None).1, 240.0, "bilinmiyorsa ana ekran");
        assert_eq!(game_screen(&[], None).1, 0.0);
    }

    #[test]
    fn judge_ignores_noise() {
        let m = |fps, low1| Measure { fps, low1, ..Default::default() };
        // Gerçek kazanç
        let v = judge(&m(400.0, 200.0), &m(440.0, 240.0), &m(444.0, 238.0), &m(402.0, 202.0));
        assert!(v.keep && v.fps > 9.0);
        // Oynama kazançtan büyük
        assert!(!judge(&m(400.0, 200.0), &m(430.0, 210.0), &m(400.0, 190.0), &m(405.0, 230.0)).keep);
        // Ortalama sınırda ama takılma azaldı: kullanıcının Roblox ölçümü gibi
        assert!(judge(&m(163.0, 58.0), &m(164.0, 83.0), &m(164.0, 80.0), &m(163.0, 60.0)).keep);
        // Ortalama arttı ama takılma belirgin kötüleşti
        assert!(!judge(&m(400.0, 200.0), &m(420.0, 150.0), &m(421.0, 152.0), &m(400.0, 201.0)).keep);
    }

    #[test]
    fn too_few_frames_is_an_error() {
        assert!(parse_csv("Application,MsBetweenPresents\na,2\n", &[]).is_err());
        assert!(parse_csv("", &[]).is_err());
        assert!(parse_csv("x,y\n1,2", &[]).is_err());
    }

    #[test]
    fn family_includes_grandchildren() {
        let p = |pid, parent| diag::Proc { pid, parent, exe: String::new() };
        let f = family(10, &[p(12, 11), p(11, 10), p(20, 1)]);
        assert_eq!(f, HashSet::from([10, 11, 12]));
    }
}
