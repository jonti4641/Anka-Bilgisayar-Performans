//! GitHub Releases üzerinden güncelleme. Yalnızca aşağıdaki deponun yayınları kabul edilir; indirilen dosya GitHub'ın
//! bildirdiği SHA-256 özetiyle karşılaştırılır ve herkesin yazamadığı kurulum klasöründen çalıştırılır.
use crate::{store, util::*};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const REPO: &str = "jonti4641/Anka-Bilgisayar-Performans";
const MAX: u64 = 200 << 20;

fn api() -> String {
    #[cfg(test)]
    if let Ok(b) = std::env::var("ANKA_GH") {
        return b;
    }
    format!("https://api.github.com/repos/{REPO}/releases?per_page=10")
}
fn trusted(url: &str) -> bool {
    url.starts_with(&format!("https://github.com/{REPO}/releases/download/")) || (cfg!(test) && url.starts_with("http://127.0.0.1"))
}

/// "v1.2.0" -> [1, 2, 0]. Ek işaretli sürümler (1.2.0-beta) kabul edilmez.
pub fn version(s: &str) -> Option<[u32; 3]> {
    let mut it = s.trim().trim_start_matches(['v', 'V']).split('.');
    let mut n = || it.next()?.parse::<u32>().ok();
    let v = [n()?, n()?, n()?];
    it.next().is_none().then_some(v)
}

/// Yayın listesinden kurulabilir en yeni sürüm.
pub fn pick(list: &Value, current: &str) -> Option<Value> {
    let cur = version(current)?;
    list.as_array()?
        .iter()
        .filter(|r| r["draft"] != json!(true))
        .filter_map(|r| {
            let v = version(r["tag_name"].as_str()?)?;
            let assets = r["assets"].as_array()?;
            let good = |ext: &str| {
                assets.iter().find(|a| {
                    let n = a["name"].as_str().unwrap_or("").to_lowercase();
                    n.ends_with(ext) && (n.contains("setup") || n.contains("kurulum")) && a["state"].as_str().unwrap_or("uploaded") == "uploaded"
                })
            };
            let a = good(".exe").or_else(|| good(".zip"))?;
            let digest = a["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
            let (url, size) = (a["browser_download_url"].as_str()?, a["size"].as_u64()?);
            (v > cur && trusted(url) && digest.len() == 64 && size <= MAX).then(|| {
                (v, json!({"version": format!("{}.{}.{}", v[0], v[1], v[2]), "notes": r["body"].as_str().unwrap_or("").chars().take(4000).collect::<String>(),
                    "pre": r["prerelease"], "url": url, "size": size, "digest": digest, "name": a["name"]}))
            })
        })
        .max_by_key(|x| x.0)
        .map(|x| x.1)
}

fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(secs))).user_agent("anka-updater").tls_config(tls()).build().into()
}

/// `manual`: kullanıcı kendisi sordu; reddedilmiş sürüm de gösterilir.
pub fn check(manual: bool) -> Res<Value> {
    let s = store::settings();
    if !manual && !s.update_auto {
        return Ok(Value::Null);
    }
    let mut r = match agent(20).get(api()).header("accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(Value::Null),
        Err(ureq::Error::StatusCode(403 | 429)) => return Err("GitHub çok sık soruldu, bir saat sonra dene.".into()),
        Err(e) => return Err(format!("GitHub'a bağlanılamadı: {e}")),
    };
    let list: Value = r.body_mut().with_config().limit(8 << 20).read_json().map_err(es)?;
    Ok(pick(&list, env!("CARGO_PKG_VERSION")).filter(|u| manual || u["version"].as_str() != Some(s.update_rejected.as_str())).unwrap_or(Value::Null))
}

/// İndirir, doğrular ve kurulum dosyasının yolunu verir.
pub fn download(u: &Value, dir: &Path, emit: &dyn Fn(Value)) -> Res<PathBuf> {
    let url = u["url"].as_str().filter(|x| trusted(x)).ok_or("Beklenmeyen indirme adresi.")?;
    let size = u["size"].as_u64().unwrap_or(0);
    let mut r = agent(1200).get(url).call().map_err(|e| format!("İndirilemedi: {e}"))?;
    let mut body = r.body_mut().with_config().limit(MAX).reader();
    let (mut data, mut buf, mut shown) = (Vec::with_capacity(size as usize), vec![0u8; 1 << 16], 101);
    loop {
        let n = body.read(&mut buf).map_err(|e| format!("İndirme yarıda kaldı: {e}"))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        let p = 100 * data.len() as u64 / size.max(1);
        if p != shown {
            shown = p;
            emit(json!({"percent": p.min(100)}));
        }
    }
    if hex(&Sha256::digest(&data)) != u["digest"].as_str().unwrap_or("") {
        return Err("İndirilen dosya GitHub'daki özetle uyuşmuyor, kurulmadı.".into());
    }
    if data.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| "Zip açılamadı.".to_string())?;
        let i = (0..z.len()).find(|i| z.by_index(*i).is_ok_and(|f| f.name().to_lowercase().ends_with("setup.exe"))).ok_or("Zip içinde kurulum dosyası yok.")?;
        let mut out = vec![];
        z.by_index(i).map_err(es)?.take(MAX).read_to_end(&mut out).map_err(es)?;
        data = out;
    }
    if !data.starts_with(b"MZ") {
        return Err("İndirilen dosya bir kurulum programı değil.".into());
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).map_err(|e| format!("Güncelleme klasörü açılamadı: {e}"))?;
    // Dosya adı dışarıdan alınmaz.
    let p = dir.join("anka-guncelleme.exe");
    std::fs::write(&p, data).map_err(es)?;
    Ok(p)
}

pub fn staging() -> Res<PathBuf> {
    let exe = std::env::current_exe().map_err(es)?;
    Ok(exe.parent().ok_or("kurulum klasörü yok")?.join("guncelleme"))
}

/// Kurulumu başlatır; dönünce uygulama kapanmalıdır. Kurulum bitince Anka'yı kendisi yeniden açar (installer.nsh).
pub fn install(expected: &str, emit: &dyn Fn(Value)) -> Res<()> {
    let u = check(true)?;
    if u["version"].as_str() != Some(expected) {
        return Err("Bu sürüm artık yayında değil. Ayarlardan yeniden denetle.".into());
    }
    let p = download(&u, &staging()?, emit)?;
    store::log("güncelleme", format!("Anka {expected} kuruluyor"), "GitHub'dan indirildi, özeti doğrulandı.", None);
    std::process::Command::new(p).args(["/P", "/UPDATE", "/ANKAYENIDEN"]).spawn().map(|_| ()).map_err(|e| format!("Kurulum başlatılamadı: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    fn rel(tag: &str, asset: &str, digest: Value, url: &str) -> Value {
        json!({"tag_name": tag, "draft": false, "prerelease": true, "body": "notlar", "assets": [{"name": asset, "size": 10, "digest": digest, "browser_download_url": url}]})
    }

    #[test]
    fn picks_newest_valid_release() {
        let d = json!(format!("sha256:{}", "a".repeat(64)));
        let u = |t: &str| format!("https://github.com/{REPO}/releases/download/{t}/x");
        let l = json!([
            rel("v1.3.0", "Anka-1.3.0-Kurulum.zip", d.clone(), &u("v1.3.0")),
            rel("v1.10.0", "Anka_1.10.0_x64-setup.exe", d.clone(), &u("v1.10.0")),
            rel("v9.0.0", "Anka_setup.exe", d.clone(), "https://github.com/baskasi/Anka/releases/download/v9/x"),
            rel("v8.0.0", "Anka_setup.exe", Value::Null, &u("v8")),
            rel("v7.0.0", "notlar.txt", d.clone(), &u("v7")),
            rel("v6.0.0-beta", "Anka_setup.exe", d.clone(), &u("v6")),
        ]);
        assert_eq!(pick(&l, "1.2.0").unwrap()["version"], "1.10.0", "başka depo, özetsiz, kurulumsuz ve beta yayınlar elenmeli");
        assert!(pick(&l, "1.10.0").is_none());
        assert!(pick(&json!({"message": "Not Found"}), "1.0.0").is_none());
    }

    #[test]
    fn download_verifies_and_unpacks() {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        z.start_file("Anka_2.0.0_x64-setup.exe", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"MZkurulum").unwrap();
        let file = z.finish().unwrap().into_inner();
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/a.zip", l.local_addr().unwrap());
        let body = file.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut r = BufReader::new(c);
                let mut h = String::new();
                while r.read_line(&mut h).unwrap() > 2 { h.clear(); }
                write!(r.get_mut(), "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).unwrap();
                r.get_mut().write_all(&body).unwrap();
            }
        });
        let dir = std::env::temp_dir().join("anka-gunc");
        let _ = std::fs::remove_dir_all(&dir);
        let bad = json!({"url": url, "size": file.len(), "digest": "0".repeat(64)});
        assert!(download(&bad, &dir, &|_| {}).unwrap_err().contains("özet"));
        assert!(!dir.exists(), "doğrulanmayan dosya diske yazılmamalı");
        let ok = json!({"url": url, "size": file.len(), "digest": hex(&Sha256::digest(&file))});
        let p = download(&ok, &dir, &|_| {}).unwrap();
        assert_eq!(std::fs::read(p).unwrap(), b"MZkurulum");
        assert!(download(&json!({"url": "https://example.com/x"}), &dir, &|_| {}).is_err());
    }

    /// Gerçek GitHub yanıtını okur: `cargo test live_ -- --ignored`
    #[test]
    #[ignore]
    fn live_check() {
        check(true).unwrap();
    }
}
