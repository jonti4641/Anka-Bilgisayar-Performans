//! Gereksiz dosyalar. Silme yalnızca aşağıdaki sabit köklerin içinde yapılır; arayüzden yol kabul edilmez.
use crate::{store, util::*};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

struct Cat {
    id: &'static str,
    title: &'static str,
    why: &'static str,
    /// Varsayılan seçili mi?
    pick: bool,
    /// Bu kadar saatten yeni dosyalara dokunma.
    min_age_h: u64,
    /// Bu süreç açıksa temizleme.
    busy: &'static [&'static str],
    roots: fn() -> Vec<PathBuf>,
}

fn under(base: &str, subs: &[&str]) -> Vec<PathBuf> {
    let b = env(base);
    if b.is_empty() {
        return vec![]; // boş ortam değişkeni "\Temp" gibi göreli bir köke dönüşmesin
    }
    subs.iter().map(|s| PathBuf::from(&b).join(s)).collect()
}

/// Chromium tabanlı tarayıcının profil klasörlerindeki önbellekler (çerez ve parolalara dokunmaz).
fn chromium(base: &str, user_data: &str) -> Vec<PathBuf> {
    let mut out = vec![];
    for root in under(base, &[user_data]) {
        let mut profiles = vec![root.clone()];
        profiles.extend(std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| {
            p.file_name().is_some_and(|n| {
                let n = n.to_string_lossy();
                n == "Default" || n.starts_with("Profile ")
            })
        }));
        for p in profiles {
            out.extend(["Cache", "Code Cache", "GPUCache"].iter().map(|c| p.join(c)));
        }
    }
    out
}

const CATS: &[Cat] = &[
    Cat { id: "temp", title: "Geçici dosyalar", why: "Kurulumların ve programların işi bitince bıraktığı artıklar. Son 24 saatte değişenlere dokunulmaz.", pick: true, min_age_h: 24, busy: &[],
        roots: || [under("LOCALAPPDATA", &["Temp"]), under("SystemRoot", &["Temp"])].concat() },
    Cat { id: "wu", title: "Kurulmuş güncelleme paketleri", why: "Windows Update'in indirdiği kurulum dosyaları. Gerekirse yeniden indirir.", pick: true, min_age_h: 72, busy: &["TiWorker.exe"],
        roots: || under("SystemRoot", &["SoftwareDistribution\\Download"]) },
    Cat { id: "dumps", title: "Çökme kayıtları", why: "Çöken programların bellek dökümleri. Hata ayıklamıyorsan işine yaramaz.", pick: true, min_age_h: 0, busy: &[],
        roots: || [under("LOCALAPPDATA", &["CrashDumps", "Microsoft\\Windows\\WER\\ReportArchive", "Microsoft\\Windows\\WER\\ReportQueue"]),
            under("ProgramData", &["Microsoft\\Windows\\WER\\ReportArchive", "Microsoft\\Windows\\WER\\ReportQueue"]),
            under("SystemRoot", &["Minidump", "LiveKernelReports"])].concat() },
    Cat { id: "chrome", title: "Chrome önbelleği", why: "Sitelerin kopyaları. Parola, çerez ve geçmiş silinmez; siteler ilk açılışta biraz yavaş yüklenir.", pick: false, min_age_h: 0, busy: &["chrome.exe"],
        roots: || chromium("LOCALAPPDATA", "Google\\Chrome\\User Data") },
    Cat { id: "edge", title: "Edge önbelleği", why: "Edge'in site kopyaları. Parola ve geçmiş silinmez.", pick: true, min_age_h: 0, busy: &["msedge.exe"],
        roots: || chromium("LOCALAPPDATA", "Microsoft\\Edge\\User Data") },
    Cat { id: "opera", title: "Opera önbelleği", why: "Opera ve Opera GX'in site kopyaları. Parola ve geçmiş silinmez.", pick: false, min_age_h: 0, busy: &["opera.exe"],
        roots: || [chromium("LOCALAPPDATA", "Opera Software\\Opera Stable"), chromium("LOCALAPPDATA", "Opera Software\\Opera GX Stable"),
            chromium("APPDATA", "Opera Software\\Opera Stable"), chromium("APPDATA", "Opera Software\\Opera GX Stable")].concat() },
    Cat { id: "discord", title: "Discord önbelleği", why: "Baktığın resim ve videoların kopyaları. Hesabın ve mesajların etkilenmez.", pick: true, min_age_h: 0, busy: &["Discord.exe"],
        roots: || under("APPDATA", &["discord\\Cache", "discord\\Code Cache", "discord\\GPUCache"]) },
    Cat { id: "spotify", title: "Spotify önbelleği", why: "Dinlediğin şarkıların geçici kopyaları. Çevrimdışı indirdiklerin ayrı klasördedir, onlara dokunulmaz.", pick: false, min_age_h: 0, busy: &["Spotify.exe"],
        roots: || under("LOCALAPPDATA", &["Spotify\\Data"]) },
    Cat { id: "roblox", title: "Roblox kayıtları", why: "Roblox'un günlük dosyaları.", pick: true, min_age_h: 24, busy: &["RobloxPlayerBeta.exe"],
        roots: || under("LOCALAPPDATA", &["Roblox\\logs"]) },
    Cat { id: "shader", title: "Gölgelendirici önbelleği", why: "Oyunların derlenmiş gölgelendiricileri. Silersen oyunlar ilk açılışta takılır; yalnızca grafik bozulması yaşıyorsan sil.", pick: false, min_age_h: 0, busy: &[],
        roots: || under("LOCALAPPDATA", &["D3DSCache", "NVIDIA\\DXCache", "NVIDIA\\GLCache", "AMD\\DxCache", "AMD\\DxcCache"]) },
];

fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

/// Kökün kendisi ya da üst klasörü bağlantıysa hiç girme: bağlantı başka bir klasöre götürebilir.
fn safe_root(p: &Path) -> bool {
    p.is_absolute() && p.components().count() >= 3 && std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_link(&m))
}

/// (toplam bayt, dosya sayısı, silinemeyen)
fn walk(dir: &Path, older: Option<SystemTime>, delete: bool, acc: &mut (u64, u64, u64)) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if is_link(&m) {
            continue;
        }
        if m.is_dir() {
            walk(&p, older, delete, acc);
            if delete {
                let fresh = older.is_some_and(|o| m.created().is_ok_and(|c| c > o));
                if !fresh {
                    let _ = std::fs::remove_dir(&p); // yalnızca boşsa silinir
                }
            }
        } else {
            let newest = m.modified().ok().max(m.created().ok());
            if older.is_some_and(|o| newest.map_or(true, |t| t > o)) {
                continue;
            }
            if delete && std::fs::remove_file(&p).is_err() {
                acc.2 += 1;
                continue;
            }
            acc.0 += m.len();
            acc.1 += 1;
        }
    }
}

fn process_cat(c: &Cat, delete: bool) -> (u64, u64, u64) {
    let older = (c.min_age_h > 0).then(|| SystemTime::now() - Duration::from_secs(c.min_age_h * 3600));
    let mut acc = (0, 0, 0);
    for r in (c.roots)().iter().filter(|r| safe_root(r)) {
        walk(r, older, delete, &mut acc);
    }
    acc
}

fn running(c: &Cat) -> bool {
    !c.busy.is_empty() && crate::diag::processes().iter().any(|p| c.busy.iter().any(|b| p.exe.eq_ignore_ascii_case(b)))
}

fn bin_size() -> (u64, u64) {
    use windows::Win32::UI::Shell::*;
    let mut i = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    match unsafe { SHQueryRecycleBinW(windows::core::PCWSTR::null(), &mut i) } {
        Ok(_) => (i.i64Size.max(0) as u64, i.i64NumItems.max(0) as u64),
        Err(_) => (0, 0),
    }
}

pub fn scan() -> Vec<Value> {
    let mut v: Vec<Value> = std::thread::scope(|s| {
        let h: Vec<_> = CATS.iter().map(|c| s.spawn(move || (c, process_cat(c, false), running(c)))).collect();
        h.into_iter()
            .filter_map(|t| t.join().ok())
            .map(|(c, (b, n, _), busy)| json!({"id": c.id, "title": c.title, "why": c.why, "pick": c.pick, "bytes": b, "files": n, "busy": busy}))
            .collect()
    });
    let (b, n) = bin_size();
    v.push(json!({"id": "bin", "title": "Geri Dönüşüm Kutusu", "why": "Daha önce sildiğin dosyalar. Boşaltınca geri gelmez.", "pick": false, "bytes": b, "files": n, "busy": false}));
    v.retain(|x| x["files"].as_u64() > Some(0));
    v.sort_by_key(|x| std::cmp::Reverse(x["bytes"].as_u64()));
    v
}

pub fn clean(ids: &[String]) -> Value {
    let (mut bytes, mut files, mut failed) = (0u64, 0u64, 0u64);
    let mut notes: Vec<String> = vec![];
    let mut done: Vec<&str> = vec![];
    for id in ids {
        if id == "bin" {
            let (b, n) = bin_size();
            use windows::Win32::UI::Shell::*;
            let r = unsafe { SHEmptyRecycleBinW(None, windows::core::PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) };
            match r {
                Ok(_) => {
                    bytes += b;
                    files += n;
                    done.push("Geri Dönüşüm Kutusu");
                }
                Err(e) => notes.push(format!("Geri Dönüşüm Kutusu: {}", e.message())),
            }
            continue;
        }
        let Some(c) = CATS.iter().find(|c| c.id == id) else { continue };
        if running(c) {
            notes.push(format!("{} atlandı: önce {} kapatılmalı.", c.title, c.busy.join(", ")));
            continue;
        }
        let (b, n, f) = process_cat(c, true);
        bytes += b;
        files += n;
        failed += f;
        done.push(c.title);
    }
    if files > 0 {
        store::log("temizlik", format!("{:.0} MB temizlendi", bytes as f64 / 1048576.0), format!("{files} dosya: {}", done.join(", ")), None);
    }
    json!({"bytes": bytes, "files": files, "failed": failed, "notes": notes})
}

/// Son büyük dosya taramasında bulunanlar: yalnızca bu listedekiler çöpe taşınabilir.
static LAST: Lazy<Mutex<Vec<String>>> = Lazy::new(Default::default);

fn hint(name: &str, idle_days: u64) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "exe" | "msi" | "msix" => "Kurulum dosyası gibi görünüyor. Programı kurduysan gerekmez.",
        "zip" | "rar" | "7z" | "gz" => "Arşiv. İçini çıkardıysan gerekmez.",
        "iso" | "img" => "Disk kalıbı. Kurulumu bitirdiysen gerekmez.",
        "crdownload" | "part" | "opdownload" | "tmp" => "Yarım kalmış indirme.",
        "mp4" | "mkv" | "mov" | "avi" => "Video. İzleyip bitirdiysen silebilirsin.",
        _ if idle_days > 180 => "Altı aydan uzun süredir değişmemiş.",
        _ => "Büyük dosya. Ne olduğundan emin değilsen silme.",
    }
}

/// İndirilenler, Masaüstü, Videolar ve Belgeler'deki 100 MB'tan büyük dosyalar. Sadece öneri.
pub fn big_files() -> Vec<Value> {
    fn rec(d: &Path, depth: u32, out: &mut Vec<(u64, u64, PathBuf)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
            // Bağlantılar ve OneDrive'ın yalnızca bulutta duran dosyaları atlanır.
            if m.file_attributes() & (0x400 | 0x1000 | 0x0040_0000) != 0 {
                continue;
            }
            if m.is_dir() {
                if depth < 6 {
                    rec(&e.path(), depth + 1, out);
                }
            } else if m.len() >= 100 << 20 {
                let days = m.modified().ok().and_then(|t| t.elapsed().ok()).map_or(0, |d| d.as_secs() / 86400);
                out.push((m.len(), days, e.path()));
            }
        }
    }
    let mut out = vec![];
    for d in under("USERPROFILE", &["Downloads", "Desktop", "Videos", "Documents"]) {
        rec(&d, 0, &mut out);
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.0));
    out.truncate(60);
    *LAST.lock() = out.iter().map(|x| x.2.to_string_lossy().to_string()).collect();
    out.iter()
        .map(|(b, d, p)| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            json!({"path": p.to_string_lossy(), "name": name, "bytes": b, "days": d, "hint": hint(&name, *d)})
        })
        .collect()
}

pub fn trash(path: &str) -> Res<()> {
    if !LAST.lock().iter().any(|p| p == path) {
        return Err("Bu dosya son taramada yoktu; listeyi yenile.".into());
    }
    recycle(path)?;
    LAST.lock().retain(|p| p != path);
    store::log("temizlik", "Geri Dönüşüm Kutusu'na taşındı", path, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("anka-t-{n}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("alt")).unwrap();
        std::fs::write(d.join("alt\\a.txt"), "12345").unwrap();
        d
    }
    #[test]
    fn scan_counts_without_deleting() {
        let d = dir("say");
        let mut a = (0, 0, 0);
        walk(&d, None, false, &mut a);
        assert_eq!(a, (5, 1, 0));
        assert!(d.join("alt\\a.txt").exists());
    }
    #[test]
    fn fresh_files_survive() {
        let d = dir("taze");
        let mut a = (0, 0, 0);
        walk(&d, Some(SystemTime::now() - Duration::from_secs(3600)), true, &mut a);
        assert_eq!(a.1, 0);
        assert!(d.join("alt\\a.txt").exists());
    }
    #[test]
    fn delete_keeps_root() {
        let d = dir("sil");
        let mut a = (0, 0, 0);
        walk(&d, None, true, &mut a);
        assert_eq!(a.1, 1);
        assert!(d.exists() && !d.join("alt").exists());
    }
    #[test]
    fn dangerous_roots_are_refused() {
        assert!(!safe_root(Path::new("C:\\")));
        assert!(!safe_root(Path::new("Temp")));
        assert!(under("BOYLE_DEGISKEN_YOK", &["Temp"]).is_empty());
    }
    #[test]
    fn trash_only_accepts_scanned_paths() {
        assert!(trash("C:\\Windows\\System32\\kernel32.dll").is_err());
    }
}
