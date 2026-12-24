//! VirusTotal API v3 istemcisi. Önce yalnızca dosyanın SHA-256 özeti sorulur; dosya, kullanıcı açıkça isterse yüklenir.
use crate::{store, util::*};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::io::Read;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

fn base() -> String {
    #[cfg(any(test, debug_assertions))]
    if let Ok(b) = std::env::var("ANKA_VT_BASE") {
        return b;
    }
    "https://www.virustotal.com/api/v3".into()
}

fn dpapi(data: &[u8], protect: bool) -> Res<Vec<u8>> {
    unsafe {
        let inb = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        if protect {
            CryptProtectData(&inb, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).map_err(es)?;
        } else {
            CryptUnprotectData(&inb, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).map_err(es)?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Ok(v)
    }
}

pub fn set_key(key: &str) -> Res<()> {
    let k = key.trim();
    if k.is_empty() {
        return store::update_settings(|s| s.vt_key.clear());
    }
    if k.len() != 64 || !k.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Bu bir VirusTotal API anahtarı gibi görünmüyor (64 karakter olmalı).".into());
    }
    let enc = hex(&dpapi(k.as_bytes(), true)?);
    store::update_settings(|s| s.vt_key = enc)
}

fn key() -> Res<String> {
    let s = store::settings().vt_key;
    if s.is_empty() {
        return Err("Önce VirusTotal API anahtarını gir.".into());
    }
    let b = unhex(&s).ok_or("Anahtar okunamadı.").map_err(es)?;
    String::from_utf8(dpapi(&b, false).map_err(|_| "Kayıtlı anahtar bu Windows hesabında açılamadı; yeniden gir.".to_string())?).map_err(es)
}

/// Ücretsiz hesap sınırı: dakikada 4 istek. Aşmak yerine sırada bekletir.
static CALLS: Lazy<Mutex<VecDeque<Instant>>> = Lazy::new(Default::default);
pub fn wait_needed(q: &mut VecDeque<Instant>, now: Instant) -> Option<Duration> {
    let win = Duration::from_secs(61);
    while q.front().is_some_and(|t| now.duration_since(*t) >= win) {
        q.pop_front();
    }
    (q.len() >= 4).then(|| win - now.duration_since(q[0]))
}
fn throttle(emit: &dyn Fn(Value)) {
    loop {
        let w = {
            let mut q = CALLS.lock();
            let w = wait_needed(&mut q, Instant::now());
            if w.is_none() {
                q.push_back(Instant::now());
            }
            w
        };
        match w {
            None => return,
            Some(d) => {
                emit(json!({"wait": d.as_secs() + 1}));
                std::thread::sleep(d);
            }
        }
    }
}

fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(secs)))
        .http_status_as_error(false)
        .tls_config(tls())
        .https_only(base().starts_with("https"))
        .build()
        .into()
}

fn finish(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Res<Option<Value>> {
    let mut r = r.map_err(|e| format!("VirusTotal'a bağlanılamadı: {e}"))?;
    match r.status().as_u16() {
        200 => r.body_mut().with_config().limit(32 << 20).read_json().map(Some).map_err(es),
        404 => Ok(None),
        401 | 403 => Err("VirusTotal anahtarı kabul etmedi. Ayarlardan kontrol et.".into()),
        429 => Err("VirusTotal kotası doldu (ücretsiz hesap: dakikada 4, günde 500 sorgu). Biraz sonra dene.".into()),
        c => Err(format!("VirusTotal hata döndürdü (HTTP {c}).")),
    }
}

fn get(path: &str, emit: &dyn Fn(Value)) -> Res<Option<Value>> {
    let k = key()?;
    throttle(emit);
    finish(agent(40).get(format!("{}{path}", base())).header("x-apikey", &k).call())
}

pub fn sha256(path: &str) -> Res<(String, u64)> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("Dosya okunamadı: {e}"))?;
    let (mut h, mut buf, mut n) = (Sha256::new(), vec![0u8; 1 << 20], 0u64);
    loop {
        let r = f.read(&mut buf).map_err(es)?;
        if r == 0 {
            break;
        }
        h.update(&buf[..r]);
        n += r as u64;
    }
    Ok((hex(&h.finalize()), n))
}

/// VirusTotal yanıtını arayüzün kullandığı sade biçime çevirir.
pub fn simplify(d: &Value) -> Value {
    let a = &d["data"]["attributes"];
    let st = if a["last_analysis_stats"].is_object() { &a["last_analysis_stats"] } else { &a["stats"] };
    let rs = if a["last_analysis_results"].is_object() { &a["last_analysis_results"] } else { &a["results"] };
    let c = |k: &str| st[k].as_u64().unwrap_or(0);
    let (mal, sus) = (c("malicious"), c("suspicious"));
    let total = mal + sus + c("undetected") + c("harmless");
    let mut eng: Vec<Value> = rs.as_object().into_iter().flatten()
        .map(|(n, r)| json!({"engine": n, "category": r["category"], "result": r["result"]})).collect();
    let rank = |v: &Value| match v["category"].as_str().unwrap_or("") { "malicious" => 0, "suspicious" => 1, "undetected" | "harmless" => 2, _ => 3 };
    eng.sort_by_key(|e| (rank(e), e["engine"].as_str().unwrap_or("").to_lowercase()));
    let verdict = match (mal, sus, total) {
        (_, _, 0) => "bilinmiyor",
        (0, 0, _) => "temiz",
        (m, _, _) if m >= 4 => "zararlı",
        _ => "şüpheli",
    };
    json!({
        "found": true, "verdict": verdict, "malicious": mal, "suspicious": sus, "total": total, "engines": eng,
        "name": a["meaningful_name"], "type": a["type_description"], "size": a["size"], "sha256": a["sha256"], "url": a["url"],
        "label": a["popular_threat_classification"]["suggested_threat_label"],
        "signer": a["signature_info"]["signers"], "date": a["last_analysis_date"], "first_seen": a["first_submission_date"], "reputation": a["reputation"],
    })
}

pub fn check_file(path: &str, emit: &dyn Fn(Value)) -> Res<Value> {
    let (h, size) = sha256(path)?;
    let mut v = match get(&format!("/files/{h}"), emit)? {
        Some(d) => simplify(&d),
        None => json!({"found": false, "verdict": "bilinmiyor"}),
    };
    v["sha256"] = json!(h);
    v["size"] = json!(size);
    v["path"] = json!(path);
    log_result(path, &v);
    Ok(v)
}

fn log_result(what: &str, v: &Value) {
    store::log("güvenlik", format!("VirusTotal: {}", v["verdict"].as_str().unwrap_or("")),
        format!("{what} ({}/{})", v["malicious"].as_u64().unwrap_or(0), v["total"].as_u64().unwrap_or(0)), None);
}

fn poll(id: &str, emit: &dyn Fn(Value)) -> Res<()> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_=".contains(&b)) {
        return Err("VirusTotal beklenmeyen yanıt verdi.".into());
    }
    for _ in 0..24 {
        std::thread::sleep(Duration::from_secs(if cfg!(test) { 0 } else { 15 }));
        emit(json!({"stage": "Motorlar inceliyor…"}));
        let d = get(&format!("/analyses/{id}"), emit)?.unwrap_or(Value::Null);
        if d["data"]["attributes"]["status"] == "completed" {
            return Ok(());
        }
    }
    Err("İnceleme uzun sürdü. Birkaç dakika sonra aynı dosyayı yeniden sorgula.".into())
}

pub fn upload(path: &str, emit: &dyn Fn(Value)) -> Res<Value> {
    let (h, size) = sha256(path)?;
    if size > 650 << 20 {
        return Err("VirusTotal en fazla 650 MB dosya kabul eder.".into());
    }
    let url = if size > 32 << 20 {
        get("/files/upload_url", emit)?.and_then(|v| v["data"].as_str().map(String::from)).ok_or("Yükleme adresi alınamadı.")?
    } else {
        format!("{}/files", base())
    };
    if !url.starts_with("https://") && base().starts_with("https") {
        return Err("Yükleme adresi güvenli değil.".into());
    }
    emit(json!({"stage": "Dosya yükleniyor…"}));
    // Dosya adı kişisel bilgi içerebilir; sabit ad gönderilir.
    let b = format!("anka{}", &h[..24]);
    let head = format!("--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"dosya\"\r\nContent-Type: application/octet-stream\r\n\r\n");
    let foot = format!("\r\n--{b}--\r\n");
    let len = head.len() as u64 + size + foot.len() as u64;
    let f = std::fs::File::open(path).map_err(es)?;
    let mut body = std::io::Cursor::new(head).chain(f.take(size)).chain(std::io::Cursor::new(foot));
    let k = key()?;
    throttle(emit);
    let r = finish(
        agent(1800).post(&url).header("x-apikey", &k).header("content-type", format!("multipart/form-data; boundary={b}"))
            .header("content-length", len.to_string()).send(ureq::SendBody::from_reader(&mut body)),
    )?
    .ok_or("Yükleme kabul edilmedi.")?;
    poll(r["data"]["id"].as_str().unwrap_or(""), emit)?;
    let d = get(&format!("/files/{h}"), emit)?.ok_or("Sonuç henüz hazır değil.")?;
    let mut v = simplify(&d);
    v["path"] = json!(path);
    v["sha256"] = json!(h);
    v["size"] = json!(size);
    log_result(path, &v);
    Ok(v)
}

pub fn check_url(url: &str, emit: &dyn Fn(Value)) -> Res<Value> {
    let u = url.trim();
    let u = if u.contains("://") { u.to_string() } else { format!("https://{u}") };
    if !(u.starts_with("http://") || u.starts_with("https://")) || u.len() > 4000 || u.contains(char::is_whitespace) || !u.contains('.') {
        return Err("Geçerli bir web adresi gir.".into());
    }
    let k = key()?;
    throttle(emit);
    let r = finish(agent(40).post(format!("{}/urls", base())).header("x-apikey", &k).send_form([("url", u.as_str())]))?.ok_or("Adres kabul edilmedi.")?;
    let id = r["data"]["id"].as_str().unwrap_or("").to_string();
    poll(&id, emit)?;
    let d = get(&format!("/analyses/{id}"), emit)?.ok_or("Sonuç alınamadı.")?;
    let mut v = simplify(&d);
    v["url"] = json!(u);
    log_result(&u, &v);
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn verdicts() {
        let mk = |m, s, u| simplify(&json!({"data":{"attributes":{"last_analysis_stats":{"malicious":m,"suspicious":s,"undetected":u}}}}))["verdict"].clone();
        assert_eq!(mk(0, 0, 70), "temiz");
        assert_eq!(mk(1, 0, 70), "şüpheli");
        assert_eq!(mk(30, 0, 40), "zararlı");
        assert_eq!(mk(0, 0, 0), "bilinmiyor");
    }

    #[test]
    fn rate_limit_is_four_per_minute() {
        let t = Instant::now();
        let mut q: VecDeque<Instant> = [t, t, t].into();
        assert!(wait_needed(&mut q, t).is_none());
        q.push_back(t);
        assert!(wait_needed(&mut q, t).unwrap() > Duration::from_secs(55));
        assert!(wait_needed(&mut q, t + Duration::from_secs(62)).is_none());
    }

    #[test]
    fn hash_is_right() {
        let p = std::env::temp_dir().join("anka-h.txt");
        std::fs::write(&p, "abc").unwrap();
        assert_eq!(sha256(p.to_str().unwrap()).unwrap().0, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    /// Sahte sunucuyla uçtan uca: 404 -> yükle -> bekle -> sonuç. Anahtar başlıkta gider, dosya adı gitmez.
    #[test]
    fn upload_flow_against_mock() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        std::env::set_var("ANKA_VT_BASE", format!("http://{}", l.local_addr().unwrap()));
        let seen = std::sync::Arc::new(Mutex::new(Vec::<(String, String, bool)>::new()));
        let s2 = seen.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut r = BufReader::new(c);
                let (mut first, mut len, mut keyed) = (String::new(), 0usize, false);
                r.read_line(&mut first).unwrap();
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    if h.trim().is_empty() { break; }
                    let l = h.to_lowercase();
                    if let Some(v) = l.strip_prefix("content-length:") { len = v.trim().parse().unwrap(); }
                    keyed |= l.starts_with("x-apikey: aaaa");
                }
                let mut b = vec![0; len];
                r.read_exact(&mut b).unwrap();
                let n = s2.lock().iter().filter(|x| x.0.starts_with("GET /files/")).count();
                let ok = r#"{"data":{"id":"an-1","attributes":{"status":"completed","last_analysis_stats":{"malicious":0,"undetected":60}}}}"#;
                let (code, body) = if first.starts_with("GET /files/") && n == 0 { ("404 Not Found", "{}") } else { ("200 OK", ok) };
                s2.lock().push((first.trim().into(), String::from_utf8_lossy(&b).into(), keyed));
                write!(r.get_mut(), "HTTP/1.1 {code}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        set_key(&"a".repeat(64)).unwrap();
        assert!(!store::settings().vt_key.contains("aaaa"), "anahtar düz metin saklanmamalı");
        let p = std::env::temp_dir().join("gizli-ad.txt");
        std::fs::write(&p, "icerik").unwrap();
        let p = p.to_str().unwrap();
        assert_eq!(check_file(p, &|_| {}).unwrap()["found"], json!(false));
        CALLS.lock().clear();
        let v = upload(p, &|_| {}).unwrap();
        assert_eq!(v["verdict"], "temiz");
        let s = seen.lock();
        assert!(s.iter().all(|x| x.2), "her istekte anahtar olmalı");
        let up = s.iter().find(|x| x.0.starts_with("POST /files")).unwrap();
        assert!(up.1.contains("icerik") && !up.1.contains("gizli-ad"));
        assert!(set_key("kısa").is_err());
    }
}
