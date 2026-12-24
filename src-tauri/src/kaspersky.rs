//! Kaspersky ile çalışma. Ürünün kendi komut satırı aracı (avp.com) kullanılır; tarama motoru ve lisans Kaspersky'nindir.
use crate::{store, util::*};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;

static CHILD: Lazy<Mutex<Option<u32>>> = Lazy::new(Default::default);

/// Sürümü en yeni olan "Kaspersky Lab\Kaspersky*\avp.com".
pub fn find() -> Option<PathBuf> {
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = vec![];
    for root in ["ProgramFiles(x86)", "ProgramFiles"] {
        let base = env(root);
        if base.is_empty() {
            continue;
        }
        for dir in ["Kaspersky Lab", "Kaspersky"] {
            for e in std::fs::read_dir(Path::new(&base).join(dir)).into_iter().flatten().flatten() {
                let p = e.path().join("avp.com");
                if let Ok(m) = std::fs::metadata(&p) {
                    v.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), p));
                }
            }
        }
    }
    v.sort();
    v.pop().map(|x| x.1)
}

/// productState: orta baytta 0x10 = koruma açık, son baytta 0x10 = veritabanı eski.
pub fn av_state(state: u64) -> (bool, bool) {
    ((state >> 8) & 0xF0 == 0x10, state & 0x10 == 0)
}

pub fn status() -> Value {
    let exe = find();
    let list: Value = powershell(
        "ConvertTo-Json -Compress @(Get-CimInstance -Namespace root\\SecurityCenter2 AntiVirusProduct -ErrorAction SilentlyContinue | ForEach-Object { @{name=\"$($_.displayName)\";state=[int64]$_.productState} })",
    )
    .ok()
    .and_then(|s| serde_json::from_str(s.trim()).ok())
    .unwrap_or(Value::Null);
    let items = match list { Value::Array(a) => a, Value::Null => vec![], x => vec![x] };
    let k = items.iter().find(|a| a["name"].as_str().is_some_and(|n| n.contains("Kaspersky")));
    let st = k.and_then(|a| a["state"].as_u64()).map(av_state);
    json!({
        "installed": exe.is_some() || k.is_some(),
        "cli": exe.as_ref().map(|p| p.to_string_lossy().to_string()),
        "product": exe.as_ref().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string())
            .or(k.and_then(|a| a["name"].as_str()).map(String::from)),
        "active": st.map(|s| s.0), "updated": st.map(|s| s.1),
        "others": items.iter().filter_map(|a| a["name"].as_str()).filter(|n| !n.contains("Kaspersky")).collect::<Vec<_>>(),
        "running": CHILD.lock().is_some(),
    })
}

/// avp.com argümanları. `treat` kapalıyken yalnızca bildirir, hiçbir dosyaya dokunmaz.
pub fn scan_args(kind: &str, path: &str, treat: bool, report: &str) -> Res<Vec<String>> {
    let mut a = vec!["SCAN".to_string()];
    match kind {
        "quick" => a.extend(["/MEMORY".into(), "/STARTUP".into()]),
        "full" => a.push("/ALL".into()),
        "path" => {
            // '/' ile başlayan ya da göreli yol, avp.com'a parametre gibi gidebilir.
            if !Path::new(path).is_absolute() || path.contains('"') {
                return Err("Geçersiz yol.".into());
            }
            a.push(path.trim_end_matches('\\').to_string() + if path.len() <= 3 { "\\" } else { "" });
        }
        _ => return Err("Bilinmeyen tarama türü.".into()),
    }
    a.push(if treat { "/i1" } else { "/i0" }.into());
    a.push(format!("/R:{report}"));
    Ok(a)
}

/// Çıktıdaki "Total detected: 3" / "Обнаружено" gibi özet satırlarından sayı çek.
pub fn detected(text: &str) -> Option<u64> {
    text.lines().rev().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        let k = k.to_lowercase();
        if !(["detected", "threats", "algılanan", "tespit", "tehdit"].iter().any(|w| k.contains(w))) {
            return None;
        }
        v.trim().split_whitespace().next()?.parse().ok()
    })
}

/// "temiz" yalnızca Kaspersky açıkça 0 bildirdiyse söylenir; özet okunamadıysa kullanıcı kayda yönlendirilir.
/// 101/102: Kaspersky komut satırında "tehdit işlendi / bulundu" kodları.
pub fn verdict(code: i32, detected: Option<u64>) -> &'static str {
    match (code, detected) {
        (_, Some(n)) if n > 0 => "tehdit",
        (101 | 102, _) => "tehdit",
        (0, Some(_)) => "temiz",
        (0, None) => "bitti",
        _ => "belirsiz",
    }
}

fn stream(exe: &Path, args: &[String], emit: &dyn Fn(Value)) -> Res<(i32, String)> {
    let mut child = {
        let mut slot = CHILD.lock();
        if slot.is_some() {
            return Err("Zaten bir Kaspersky işlemi sürüyor.".into());
        }
        let c = hidden(exe).args(args).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("Kaspersky başlatılamadı: {e}"))?;
        *slot = Some(c.id());
        c
    };
    let mut out = child.stdout.take().unwrap();
    let (mut all, mut line, mut buf) = (String::new(), Vec::new(), [0u8; 4096]);
    while let Ok(n) = out.read(&mut buf) {
        if n == 0 {
            break;
        }
        for b in &buf[..n] {
            if *b == b'\n' || *b == b'\r' {
                let t = decode(&line).trim().to_string();
                line.clear();
                if !t.is_empty() {
                    emit(json!({"line": t}));
                    if all.len() < 1 << 20 {
                        all.push_str(&t);
                        all.push('\n');
                    }
                }
            } else {
                line.push(*b);
            }
        }
    }
    all.push_str(&decode(&line));
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(-1);
    *CHILD.lock() = None;
    Ok((code, all))
}

pub fn scan(kind: &str, path: &str, treat: bool, emit: &dyn Fn(Value)) -> Res<Value> {
    let exe = find().ok_or("Kaspersky bulunamadı. Kurulu ve güncel olduğundan emin ol.")?;
    let report = data_dir().join("kaspersky-rapor.txt");
    let _ = std::fs::remove_file(&report);
    let args = scan_args(kind, path, treat, &report.to_string_lossy())?;
    let (code, text) = stream(&exe, &args, emit)?;
    let rep = std::fs::read(&report).map(|b| decode_report(&b)).unwrap_or_default();
    let count = detected(&text).or_else(|| detected(&rep));
    let verdict = verdict(code, count);
    store::log("güvenlik", match verdict { "tehdit" => "Kaspersky tehdit buldu", "temiz" => "Kaspersky taraması temiz", "bitti" => "Kaspersky taraması bitti, sonuç özeti okunamadı", _ => "Kaspersky taraması tamamlanamadı" },
        format!("{} (kod {code})", if kind == "path" { path } else if kind == "full" { "Tam tarama" } else { "Hızlı tarama" }), None);
    Ok(json!({"code": code, "verdict": verdict, "detected": count, "output": tail(&text, 6000), "report": tail(&rep, 6000)}))
}

fn decode_report(b: &[u8]) -> String {
    if b.starts_with(&[0xff, 0xfe]) {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    decode(b)
}

fn tail(s: &str, n: usize) -> String {
    let c = s.chars().count();
    s.chars().skip(c.saturating_sub(n)).collect()
}

pub fn update(emit: &dyn Fn(Value)) -> Res<Value> {
    let exe = find().ok_or("Kaspersky bulunamadı.")?;
    let (code, text) = stream(&exe, &["UPDATE".into()], emit)?;
    Ok(json!({"code": code, "output": tail(&text, 4000)}))
}

pub fn cancel() -> Res<()> {
    let Some(pid) = *CHILD.lock() else { return Ok(()) };
    run(sys32("taskkill.exe"), &["/PID", &pid.to_string(), "/T", "/F"]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn args_never_modify_files_unless_asked() {
        let a = scan_args("path", "C:\\Users\\a b\\x.exe", false, "C:\\r.txt").unwrap();
        assert_eq!(a, ["SCAN", "C:\\Users\\a b\\x.exe", "/i0", "/R:C:\\r.txt"]);
        assert!(scan_args("path", "D:\\", true, "r").unwrap().contains(&"D:\\".to_string()));
        assert!(scan_args("path", "/ALL", false, "r").is_err());
        assert!(scan_args("path", "x\" /i4", false, "r").is_err());
    }
    #[test]
    fn summary_parsing() {
        assert_eq!(detected("Processed objects: 10\nTotal detected:\t3\nSuspicions: 0"), Some(3));
        assert_eq!(detected("Total ok: 9"), None);
    }
    #[test]
    fn clean_needs_evidence() {
        assert_eq!(verdict(0, Some(0)), "temiz");
        assert_eq!(verdict(0, None), "bitti");
        assert_eq!(verdict(0, Some(2)), "tehdit");
        assert_eq!(verdict(102, None), "tehdit");
        assert_eq!(verdict(1, Some(0)), "belirsiz");
    }
    #[test]
    fn security_center_state() {
        assert_eq!(av_state(0x41000), (true, true)); // 266240
        assert_eq!(av_state(0x41010), (true, false)); // 266256
        assert_eq!(av_state(0x40000), (false, true)); // 262144
    }
}
