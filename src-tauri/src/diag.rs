//! "Bilgisayar nerede zorlanıyor?" — canlı ölçümler ve sorun taraması.
use crate::{tweaks, util::*};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;

fn ft(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

#[derive(Default)]
struct Prev {
    idle: u64,
    total: u64,
    procs: HashMap<u32, u64>,
    procs_total: u64,
}
static PREV: Lazy<Mutex<Prev>> = Lazy::new(Default::default);

/// GPU sayacı: Görev Yöneticisi'nin okuduğu "3D" motorunun toplamı.
struct Gpu(PDH_HQUERY, PDH_HCOUNTER);
unsafe impl Send for Gpu {}
static GPU: Lazy<Mutex<Option<Gpu>>> = Lazy::new(|| {
    Mutex::new(unsafe {
        let (mut q, mut c) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        let ok = PdhOpenQueryW(PCWSTR::null(), 0, &mut q) == 0
            && PdhAddEnglishCounterW(q, w!("\\GPU Engine(*engtype_3D)\\Utilization Percentage"), 0, &mut c) == 0;
        if ok {
            PdhCollectQueryData(q);
        }
        ok.then_some(Gpu(q, c))
    })
});

fn gpu_percent() -> Option<f64> {
    let g = GPU.lock();
    let g = g.as_ref()?;
    unsafe {
        if PdhCollectQueryData(g.0) != 0 {
            return None;
        }
        let (mut size, mut n) = (0u32, 0u32);
        PdhGetFormattedCounterArrayW(g.1, PDH_FMT_DOUBLE, &mut size, &mut n, None);
        if size == 0 {
            return None;
        }
        // Yapı 8 bayt hizalı olmalı.
        let mut buf = vec![0u64; size as usize / 8 + 1];
        let p = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(g.1, PDH_FMT_DOUBLE, &mut size, &mut n, Some(p)) != 0 {
            return None;
        }
        let sum: f64 = std::slice::from_raw_parts(p, n as usize).iter().map(|i| i.FmtValue.Anonymous.doubleValue).sum();
        Some(sum.clamp(0.0, 100.0))
    }
}

pub fn live() -> Value {
    unsafe {
        let (mut i, mut k, mut u) = Default::default();
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
        let (idle, total) = (ft(i), ft(k) + ft(u));
        let mut p = PREV.lock();
        let (di, dt) = (idle.saturating_sub(p.idle), total.saturating_sub(p.total));
        let cpu = if p.total == 0 || dt == 0 { 0.0 } else { 100.0 * (1.0 - di as f64 / dt as f64) };
        p.idle = idle;
        p.total = total;
        drop(p);
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let _ = GlobalMemoryStatusEx(&mut m);
        json!({
            "cpu": cpu.clamp(0.0, 100.0),
            "gpu": gpu_percent(),
            "ram_used": m.ullTotalPhys - m.ullAvailPhys, "ram_total": m.ullTotalPhys,
            "uptime": GetTickCount64() / 1000,
        })
    }
}

pub struct Proc {
    pub pid: u32,
    pub parent: u32,
    pub exe: String,
}

pub fn processes() -> Vec<Proc> {
    let mut out = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(s, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(260);
            out.push(Proc { pid: e.th32ProcessID, parent: e.th32ParentProcessID, exe: String::from_utf16_lossy(&e.szExeFile[..n]) });
            ok = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}

/// En çok yoran uygulamalar; aynı exe'nin süreçleri toplanır.
pub fn top() -> Vec<Value> {
    let mut agg: HashMap<String, (f64, u64, u32)> = HashMap::new();
    let mut p = PREV.lock();
    unsafe {
        let (mut i, mut k, mut u) = Default::default();
        let _ = GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u));
        let total = ft(k) + ft(u);
        let dt = total.saturating_sub(p.procs_total).max(1) as f64;
        let first = p.procs_total == 0;
        let mut next = HashMap::new();
        for pr in processes().into_iter().filter(|x| x.pid > 4) {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pr.pid) else { continue };
            let (mut a, mut b, mut kt, mut ut) = Default::default();
            let mut mem = PROCESS_MEMORY_COUNTERS::default();
            if GetProcessTimes(h, &mut a, &mut b, &mut kt, &mut ut).is_ok() {
                let t = ft(kt) + ft(ut);
                let _ = GetProcessMemoryInfo(h, &mut mem, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
                let d = if first { 0 } else { p.procs.get(&pr.pid).map_or(0, |o| t.saturating_sub(*o)) };
                next.insert(pr.pid, t);
                let e = agg.entry(pr.exe).or_default();
                e.0 += 100.0 * d as f64 / dt;
                e.1 += mem.WorkingSetSize as u64;
                e.2 += 1;
            }
            let _ = CloseHandle(h);
        }
        p.procs = next;
        p.procs_total = total;
    }
    let mut v: Vec<_> = agg.into_iter().collect();
    // Bellek GB cinsinden, işlemci yüzde: ikisi birlikte sıralansın.
    let score = |x: &(f64, u64, u32)| x.0 * 2.0 + x.1 as f64 / 1e8;
    v.sort_by(|a, b| score(&b.1).total_cmp(&score(&a.1)));
    v.into_iter().take(8).map(|(n, (c, m, k))| json!({"exe": n, "cpu": c, "mem": m, "count": k})).collect()
}

pub fn displays() -> Vec<Value> {
    let mut out = vec![];
    unsafe {
        for i in 0..16 {
            let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            if !EnumDisplayDevicesW(PCWSTR::null(), i, &mut d, 0).as_bool() {
                break;
            }
            if d.StateFlags.0 & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP.0 == 0 {
                continue;
            }
            let name = PCWSTR(d.DeviceName.as_ptr());
            let mut cur = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
            if !EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut cur).as_bool() {
                continue;
            }
            let (mut max, mut n) = (cur.dmDisplayFrequency, 0);
            let mut m = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
            while EnumDisplaySettingsW(name, ENUM_DISPLAY_SETTINGS_MODE(n), &mut m).as_bool() {
                if m.dmPelsWidth == cur.dmPelsWidth && m.dmPelsHeight == cur.dmPelsHeight {
                    max = max.max(m.dmDisplayFrequency);
                }
                n += 1;
            }
            let n = d.DeviceName.iter().position(|c| *c == 0).unwrap_or(32);
            let pos = cur.Anonymous1.Anonymous2.dmPosition;
            out.push(json!({"w": cur.dmPelsWidth, "h": cur.dmPelsHeight, "hz": cur.dmDisplayFrequency, "max": max, "x": pos.x, "y": pos.y,
                "id": String::from_utf16_lossy(&d.DeviceName[..n]), "primary": d.StateFlags.0 & DISPLAY_DEVICE_PRIMARY_DEVICE.0 != 0}));
        }
    }
    // Ana ekran her zaman ilk sırada.
    out.sort_by_key(|d| d["primary"] != json!(true));
    out
}

/// "ana ekran" / "yan ekran"
pub fn screen_name(d: &Value) -> &'static str {
    if d["primary"] == json!(true) { "ana ekran" } else { "yan ekran" }
}

const PROBE: &str = r#"
$ErrorActionPreference='SilentlyContinue'
$since=(Get-Date).AddDays(-14)
function Cnt($log,$prov,$ids){ $f=@{LogName=$log;StartTime=$since}; if($prov){$f.ProviderName=$prov}; if($ids){$f.Id=$ids}; @(Get-WinEvent -FilterHashtable $f -MaxEvents 200).Count }
$os=Get-CimInstance Win32_OperatingSystem
$cpu=@(Get-CimInstance Win32_Processor)[0]
$crash=@(Get-WinEvent -FilterHashtable @{LogName='Application';ProviderName='Application Error';Id=1000;StartTime=$since} -MaxEvents 200 | ForEach-Object { "$($_.Properties[0].Value)" } | Group-Object | Sort-Object Count -Descending | Select-Object -First 3 | ForEach-Object { @{name=$_.Name;count=$_.Count} })
[ordered]@{
 os="$($os.Caption)"; build="$($os.BuildNumber)"
 cpu="$($cpu.Name)".Trim(); cores=[int]$cpu.NumberOfCores; threads=[int]$cpu.NumberOfLogicalProcessors
 laptop=[bool](Get-CimInstance Win32_Battery)
 gpus=@(Get-CimInstance Win32_VideoController | ForEach-Object { @{name="$($_.Name)";driver="$($_.DriverVersion)";age=[int]$(if($_.DriverDate){((Get-Date)-$_.DriverDate).TotalDays}else{0});error=[int]$_.ConfigManagerErrorCode} })
 ram=@(Get-CimInstance Win32_PhysicalMemory | ForEach-Object { @{size=[int64]$_.Capacity;speed=[int]$_.Speed;now=[int]$_.ConfiguredClockSpeed;slot="$($_.DeviceLocator)"} })
 disks=@(Get-PhysicalDisk | ForEach-Object { @{name="$($_.FriendlyName)";media="$($_.MediaType)";health="$($_.HealthStatus)";bus="$($_.BusType)";size=[int64]$_.Size} })
 sysdisk="$((Get-Partition -DriveLetter $env:SystemDrive[0] | Get-Disk | Get-PhysicalDisk).MediaType)"
 volumes=@(Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3' | ForEach-Object { @{letter="$($_.DeviceID)";size=[int64]$_.Size;free=[int64]$_.FreeSpace} })
 devices=@(Get-CimInstance Win32_PnPEntity -Filter 'ConfigManagerErrorCode<>0 AND ConfigManagerErrorCode<>22 AND ConfigManagerErrorCode<>45' | Select-Object -First 5 | ForEach-Object { "$($_.Name)" })
 whea=(Cnt 'System' 'Microsoft-Windows-WHEA-Logger' $null)
 diskerr=(Cnt 'System' 'disk' @(7,11,51,153))
 power41=(Cnt 'System' 'Microsoft-Windows-Kernel-Power' @(41))
 gpureset=(Cnt 'System' 'Display' @(4101))
 crashes=$crash
 reboot=[bool]((Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired'))
 hvci=[bool]((Get-CimInstance -Namespace root\Microsoft\Windows\DeviceGuard Win32_DeviceGuard).SecurityServicesRunning -contains 2)
 av=@(Get-CimInstance -Namespace root\SecurityCenter2 AntiVirusProduct | ForEach-Object { @{name="$($_.displayName)";state=[int64]$_.productState} })
} | ConvertTo-Json -Depth 4 -Compress
"#;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Finding {
    pub level: &'static str, // kritik | uyarı | öneri
    pub title: String,
    pub detail: String,
    /// Arayüzün açacağı sayfa ya da "tweak:<id>" / "ms-settings:..."
    pub action: String,
    pub action_label: String,
}

fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn arr(v: &Value) -> Vec<Value> {
    // PowerShell tek elemanlı diziyi bazen nesneye çevirir.
    match v {
        Value::Array(a) => a.clone(),
        Value::Null => vec![],
        x => vec![x.clone()],
    }
}
fn gb(b: f64) -> String {
    format!("{:.0} GB", b / 1073741824.0)
}

/// Ham ölçümden bulgular. Saf fonksiyon: Windows'suz test edilir.
pub fn findings(d: &Value) -> Vec<Finding> {
    let mut f = vec![];
    let mut add = |level, title: String, detail: String, action: &str, label: &str| {
        f.push(Finding { level, title, detail, action: action.into(), action_label: label.into() })
    };
    for k in arr(&d["disks"]) {
        let h = k["health"].as_str().unwrap_or("");
        if h == "Unhealthy" || h == "Warning" {
            add("kritik", format!("{} arızalanıyor olabilir", k["name"].as_str().unwrap_or("Disk")),
                "Disk kendi sağlık testinde sorun bildiriyor. Başka bir şey yapmadan önce önemli dosyalarını yedekle.".into(), "", "");
        }
    }
    if n(&d["diskerr"]) > 0.0 {
        add("kritik", "Diskte okuma/yazma hatası var".into(),
            format!("Son 14 günde {} disk hatası kaydedildi. Kablo gevşek ya da disk bozuluyor olabilir; dosyalarını yedekle.", n(&d["diskerr"])), "", "");
    }
    if n(&d["whea"]) > 0.0 {
        add("kritik", "Donanım hatası kaydedilmiş".into(),
            format!("Son 14 günde {} WHEA kaydı var. Genelde kararsız hız aşırtma, RAM ya da işlemci voltajı kaynaklıdır. Hız aşırtma yaptıysan fabrika ayarına dönüp dene.", n(&d["whea"])), "", "");
    }
    if n(&d["power41"]) > 0.0 {
        add("uyarı", format!("Bilgisayar {} kez aniden kapanmış", n(&d["power41"])),
            "Son 14 günde düzgün kapanmadan yeniden başlamış. Güç tuşuna basılı tutmadıysan güç kaynağı, ısınma ya da elektrik kesintisi olabilir.".into(), "", "");
    }
    if n(&d["gpureset"]) > 0.0 {
        add("uyarı", "Ekran kartı sürücüsü çöküp toparlanmış".into(),
            format!("Son 14 günde {} kez. Sürücüyü temiz kurmayı dene, hız aşırtma varsa kaldır.", n(&d["gpureset"])), "", "");
    }
    for v in arr(&d["volumes"]) {
        let (free, size) = (n(&v["free"]), n(&v["size"]));
        if size > 0.0 && free / size < 0.10 {
            add(if free / size < 0.04 { "kritik" } else { "uyarı" },
                format!("{} sürücüsü dolmak üzere", v["letter"].as_str().unwrap_or("?")),
                format!("{} boş kaldı ({} içinde). SSD doldukça yavaşlar, güncellemeler kurulamaz.", gb(free), gb(size)), "clean", "Temizliğe bak");
        }
    }
    for m in arr(&d["displays"]) {
        let (hz, max) = (n(&m["hz"]), n(&m["max"]));
        if max >= hz + 10.0 {
            let who = if m["primary"].is_null() { "Ekranın" } else if m["primary"] == json!(true) { "Ana ekranın" } else { "Yan ekranın" };
            add("uyarı", format!("{who} {max:.0} Hz destekliyor ama {hz:.0} Hz'te çalışıyor"),
                "FPS'in kaç olursa olsun ekran bu hızdan fazlasını göstermez. Ayarlar > Gelişmiş ekran bölümünden yükselt; hissedeceğin en büyük fark bu olabilir.".into(),
                "ms-settings:display-advanced", "Ekran ayarını aç");
        }
    }
    let ram = arr(&d["ram"]);
    let slow = ram.iter().find(|r| n(&r["now"]) > 0.0 && n(&r["speed"]) > n(&r["now"]) * 1.05);
    if let Some(r) = slow {
        add("uyarı", format!("RAM {} MT/s yerine {} MT/s çalışıyor", n(&r["speed"]), n(&r["now"])),
            "BIOS'ta XMP / EXPO profili kapalı olabilir. Valorant ve Minecraft gibi işlemciye bağlı oyunlarda gerçek FPS kazandırır.".into(), "", "");
    }
    if ram.len() == 1 && d["laptop"] != json!(true) {
        add("öneri", "Tek RAM modülü takılı".into(),
            "Çift kanal çalışan iki modül, işlemciye bağlı oyunlarda ve tümleşik ekran kartında belirgin fark yaratır.".into(), "", "");
    }
    let total: f64 = ram.iter().map(|r| n(&r["size"])).sum();
    if total > 0.0 && total < 12.0 * 1073741824.0 {
        add("öneri", format!("{} RAM oyun için sınırda", gb(total)),
            "Oyun açıkken tarayıcıyı kapatmak takılmayı azaltır. 16 GB'a çıkmak kalıcı çözümdür.".into(), "apps", "Başlangıcı hafiflet");
    }
    if d["sysdisk"].as_str() == Some("HDD") {
        add("uyarı", "Windows mekanik diskte kurulu".into(),
            "Bilgisayarın genel yavaşlığının en büyük sebebi budur. Windows'u bir SSD'ye taşımak hiçbir yazılım ayarının veremeyeceği farkı verir.".into(), "", "");
    }
    for g in arr(&d["gpus"]) {
        let name = g["name"].as_str().unwrap_or("");
        if name.contains("Microsoft Basic") {
            add("kritik", "Ekran kartı sürücüsü kurulu değil".into(),
                "Windows temel sürücüyle çalışıyor, oyunlar çok yavaş olur. Kartının üreticisinin sitesinden sürücüyü kur.".into(), "", "");
        } else if n(&g["age"]) > 270.0 && ["NVIDIA", "AMD", "Radeon", "Intel(R) Arc"].iter().any(|x| name.contains(x)) {
            add("öneri", format!("{name} sürücüsü {:.0} aylık", n(&g["age"]) / 30.0),
                "Yeni oyunlar için iyileştirmeler sürücüyle gelir. NVIDIA App ya da AMD Adrenalin'den güncelle.".into(), "", "");
        }
    }
    for x in arr(&d["crashes"]) {
        if n(&x["count"]) >= 3.0 {
            add("uyarı", format!("{} sürekli çöküyor", x["name"].as_str().unwrap_or("Bir uygulama")),
                format!("Son 14 günde {} kez çöktü. Yeniden kurmayı dene.", n(&x["count"])), "", "");
        }
    }
    let dev = arr(&d["devices"]);
    if !dev.is_empty() {
        let names: Vec<&str> = dev.iter().filter_map(|x| x.as_str()).collect();
        add("uyarı", "Sürücüsü eksik ya da hatalı aygıt var".into(), names.join(", "), "devmgmt", "Aygıt Yöneticisi'ni aç");
    }
    if d["reboot"] == json!(true) {
        add("öneri", "Windows yeniden başlatma bekliyor".into(), "Yarım kalan güncelleme arka planda iş yapmaya devam eder.".into(), "", "");
    } else if n(&d["uptime"]) > 7.0 * 86400.0 {
        add("öneri", format!("Bilgisayar {:.0} gündür açık", n(&d["uptime"]) / 86400.0),
            "Kapat düğmesi hızlı başlatma yüzünden tam kapatmaz. Haftada bir Yeniden başlat seç.".into(), "", "");
    }
    let st = n(&d["startup"]);
    if st >= 8.0 {
        add("uyarı", format!("Windows ile {st} program açılıyor"),
            "Hepsi oyun oynarken de arkada duruyor. Gerekmeyenleri kapat; programlar silinmez.".into(), "apps", "Başlangıcı aç");
    }
    if d["power_ok"] == json!(false) {
        add("öneri", "Güç planı tam performansta değil".into(), "İşlemci oyun sırasında hızını düşürebilir.".into(), "tweak:power", "Tam performansa al");
    }
    for t in arr(&d["gpu_caps"]) {
        add("uyarı", format!("Ekran kartı sürücüsü FPS'ini sınırlıyor: {}", t.as_str().unwrap_or("")),
            "Bu ayar açıkken oyunlar belli bir sayının üstüne çıkamaz, diğer ayarların etkisi de görünmez.".into(), "gpu", "Sürücü ayarına git");
    }
    if d["dvr_off"] == json!(false) {
        add("öneri", "Arka planda oyun kaydı açık".into(), "Xbox Game Bar oyunu sen istemeden kaydedebilir.".into(), "tweak:game-dvr", "Kapat");
    }
    if arr(&d["av"]).is_empty() && !d["av"].is_null() && d["probe_ok"] == json!(true) {
        add("kritik", "Etkin antivirüs bulunamadı".into(), "Kaspersky'nin açık ve lisansının geçerli olduğundan emin ol.".into(), "security", "Güvenliğe git");
    }
    let rank = |l: &str| match l { "kritik" => 0, "uyarı" => 1, _ => 2 };
    f.sort_by_key(|x| rank(x.level));
    f
}

pub fn scan() -> Value {
    let mut d = match powershell(PROBE).and_then(|s| serde_json::from_str::<Value>(s.trim()).map_err(es)) {
        Ok(mut v) => {
            v["probe_ok"] = json!(true);
            v
        }
        Err(e) => json!({"probe_ok": false, "probe_error": e}),
    };
    d["displays"] = json!(displays());
    d["uptime"] = live()["uptime"].clone();
    d["startup"] = json!(crate::startup::list().iter().filter(|s| s.enabled).count());
    let on = |id: &str| tweaks::find(id).map(|t| t.ops.iter().all(|o| o.active())).unwrap_or(true);
    d["power_ok"] = json!(on("power"));
    d["dvr_off"] = json!(on("game-dvr"));
    d["gpu_caps"] = json!(crate::gpu::capping());
    let f = findings(&d);
    json!({"info": d, "findings": f})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn healthy_pc_has_no_findings() {
        let d = json!({"probe_ok":true,"disks":[{"name":"S","health":"Healthy"}],"volumes":{"letter":"C:","size":1e12,"free":5e11},
            "displays":[{"hz":144,"max":144}],"ram":[{"size":17179869184u64,"speed":3200,"now":3200},{"size":17179869184u64,"speed":3200,"now":3200}],
            "gpus":[{"name":"NVIDIA","age":30}],"av":[{"name":"Kaspersky"}],"startup":3,"power_ok":true,"dvr_off":true});
        assert_eq!(findings(&d), vec![]);
    }

    #[test]
    fn finds_and_sorts_problems() {
        let d = json!({"probe_ok":true,"disks":[{"name":"WD","health":"Warning"}],"volumes":[{"letter":"C:","size":1e12,"free":5e10}],
            "displays":[{"hz":60,"max":165}],"ram":[{"size":8589934592u64,"speed":3600,"now":2133}],"av":[],"startup":12,"power_ok":false,"dvr_off":false});
        let f = findings(&d);
        assert_eq!(f[0].level, "kritik");
        let has = |s: &str| f.iter().any(|x| x.title.contains(s));
        assert!(has("165 Hz") && has("3600") && has("C:") && has("12 program") && has("antivirüs"));
        assert!(f.windows(2).all(|w| w[0].level != "öneri" || w[1].level == "öneri"));
    }

    #[test]
    fn failed_probe_does_not_claim_missing_antivirus() {
        assert!(!findings(&json!({"probe_ok":false})).iter().any(|x| x.title.contains("antivirüs")));
    }

    #[test]
    fn live_metrics_are_sane() {
        live();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let v = live();
        assert!(v["ram_total"].as_u64().unwrap() > 0);
        assert!((0.0..=100.0).contains(&v["cpu"].as_f64().unwrap()));
        assert!(!top().is_empty());
    }
}
