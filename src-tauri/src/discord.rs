//! İsteğe bağlı Discord girişi: yalnızca ad ve resim (scope: identify). OAuth2 + PKCE kullanılır, gizli anahtar gerekmez.
//! Erişim anahtarı saklanmaz: profil okunur okunmaz iptal edilir. Profil yalnızca bu bilgisayarda durur.
use crate::{store, util::*};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Discord Developer Portal > OAuth2 > Client ID. Gizli değildir. Boşken giriş düğmesi görünmez.
pub const CLIENT_ID: &str = "1585737083107024938";
const PORT: u16 = 47817;
const FILE: &str = "discord.json";
static BUSY: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

fn api() -> String {
    #[cfg(test)]
    if let Ok(b) = std::env::var("ANKA_DISCORD") {
        return b;
    }
    "https://discord.com/api/v10".into()
}
fn cdn() -> String {
    #[cfg(test)]
    if let Ok(b) = std::env::var("ANKA_DISCORD") {
        return b;
    }
    "https://cdn.discordapp.com".into()
}

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn base64(b: &[u8], url: bool) -> String {
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                s.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else if !url {
                s.push('=');
            }
        }
    }
    if url { s.replace('+', "-").replace('/', "_") } else { s }
}
/// RFC 7636
fn challenge(verifier: &str) -> String {
    base64(&Sha256::digest(verifier.as_bytes()), true)
}

/// Tarayıcının döndüğü istek satırı: (kod ya da hata, state). Bizimle ilgisi olmayan istek None.
fn parse(line: &str) -> Option<(Result<String, String>, String)> {
    let q = line.strip_prefix("GET /discord?")?.split(' ').next()?;
    let get = |k: &str| q.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).unwrap_or("").to_string();
    let code = get("code");
    let ok = !code.is_empty() && code.len() < 200 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    Some((if ok { Ok(code) } else { Err(get("error")) }, get("state")))
}

fn wait_code(l: &TcpListener, state: &str, limit: Duration) -> Res<String> {
    l.set_nonblocking(true).map_err(es)?;
    let end = Instant::now() + limit;
    while Instant::now() < end {
        if STOP.load(Ordering::SeqCst) {
            return Err("Giriş iptal edildi.".into());
        }
        let Ok((c, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let _ = c.set_nonblocking(false);
        let _ = c.set_read_timeout(Some(Duration::from_secs(3)));
        let mut line = String::new();
        let mut r = BufReader::new(c);
        if r.by_ref().take(4096).read_line(&mut line).is_err() {
            continue;
        }
        // state tutmuyorsa istek bizim başlattığımız girişten gelmiyordur.
        let hit = parse(&line).filter(|x| x.1 == state);
        let (code, text) = match &hit {
            Some((Ok(_), _)) => ("200 OK", "Giriş tamam. Bu sekmeyi kapatıp Anka'ya dönebilirsin."),
            Some((Err(_), _)) => ("200 OK", "Giriş yapılmadı. Bu sekmeyi kapatabilirsin."),
            None => ("404 Not Found", ""),
        };
        let body = format!("<!doctype html><meta charset=utf-8><title>Anka</title><body style=\"margin:0;height:100vh;display:grid;place-items:center;background:#19161c;color:#f0ebf1;font:20px system-ui\"><p>{text}");
        let _ = write!(r.get_mut(), "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}", body.len());
        match hit {
            Some((Ok(c), _)) => return Ok(c),
            Some((Err(_), _)) => return Err("Discord'da izin verilmedi.".into()),
            None => {}
        }
    }
    Err("Giriş için ayrılan 3 dakika doldu, yeniden dene.".into())
}
use std::io::Read;

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(25))).user_agent("Anka (desktop, 1.0)").tls_config(tls()).build().into()
}

fn fetch_profile(code: &str, verifier: &str, redirect: &str) -> Res<Value> {
    let a = agent();
    let fail = |e: ureq::Error| match e {
        ureq::Error::StatusCode(c) => format!("Discord girişi kabul etmedi (HTTP {c})."),
        e => format!("Discord'a bağlanılamadı: {e}"),
    };
    let t: Value = a
        .post(format!("{}/oauth2/token", api()))
        .send_form([("client_id", CLIENT_ID), ("grant_type", "authorization_code"), ("code", code), ("redirect_uri", redirect), ("code_verifier", verifier)])
        .map_err(fail)?.body_mut().read_json().map_err(es)?;
    let token = t["access_token"].as_str().ok_or("Discord beklenmeyen yanıt verdi.")?;
    let me = a.get(format!("{}/users/@me", api())).header("Authorization", format!("Bearer {token}")).call().map_err(fail).and_then(|mut r| r.body_mut().read_json::<Value>().map_err(es));
    let _ = a.post(format!("{}/oauth2/token/revoke", api())).send_form([("client_id", CLIENT_ID), ("token", token)]);
    let me = me?;
    let (id, user) = (me["id"].as_str().unwrap_or(""), me["username"].as_str().unwrap_or(""));
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || user.is_empty() {
        return Err("Discord profili okunamadı.".into());
    }
    let name: String = me["global_name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(user).chars().take(40).collect();
    let avatar = me["avatar"].as_str().filter(|h| h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).and_then(|h| {
        let mut r = a.get(format!("{}/avatars/{id}/{h}.png?size=128", cdn())).call().ok()?;
        let b = r.body_mut().with_config().limit(1 << 20).read_to_vec().ok()?;
        b.starts_with(b"\x89PNG").then(|| format!("data:image/png;base64,{}", base64(&b, false)))
    });
    // Discord numarası bile saklanmaz; arayüze yalnızca bu üçü gerekir.
    Ok(json!({"name": name, "user": user.chars().take(40).collect::<String>(), "avatar": avatar}))
}

pub fn login() -> Res<Value> {
    if CLIENT_ID.is_empty() {
        return Err("Discord girişi bu sürümde henüz açık değil.".into());
    }
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Giriş zaten sürüyor, tarayıcıya bak.".into());
    }
    STOP.store(false, Ordering::SeqCst);
    let r = (|| {
        let l = TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| "Giriş penceresi açılamadı (47817 numaralı kapı dolu).".to_string())?;
        let (state, verifier) = (random_hex(16)?, random_hex(32)?);
        let redirect = format!("http://127.0.0.1:{PORT}/discord");
        crate::apps::open(&format!(
            "https://discord.com/oauth2/authorize?client_id={CLIENT_ID}&response_type=code&scope=identify&redirect_uri=http%3A%2F%2F127.0.0.1%3A{PORT}%2Fdiscord&state={state}&code_challenge={}&code_challenge_method=S256",
            challenge(&verifier)
        ))?;
        let code = wait_code(&l, &state, Duration::from_secs(180))?;
        fetch_profile(&code, &verifier, &redirect)
    })();
    BUSY.store(false, Ordering::SeqCst);
    let p = r?;
    store::save(FILE, &p)?;
    Ok(p)
}

pub fn cancel() {
    STOP.store(true, Ordering::SeqCst);
}

pub fn logout() -> Res<()> {
    match std::fs::remove_file(data_dir().join(FILE)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(es(e)),
        _ => Ok(()),
    }
}

pub fn status() -> Value {
    json!({"ready": !CLIENT_ID.is_empty(), "profile": store::load::<Value>(FILE)})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_and_base64_vectors() {
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"); // RFC 7636, Ek B
        assert_eq!((base64(b"a", false), base64(b"ab", false), base64(b"abc", false)), ("YQ==".into(), "YWI=".into(), "YWJj".into()));
    }

    #[test]
    fn callback_parsing() {
        let (c, s) = parse("GET /discord?code=abc-1&state=xy HTTP/1.1").unwrap();
        assert_eq!((c.unwrap(), s.as_str()), ("abc-1".into(), "xy"));
        assert!(parse("GET /discord?error=access_denied&state=xy HTTP/1.1").unwrap().0.is_err());
        assert!(parse("GET /discord?code=%0d%0a&state=xy HTTP/1.1").unwrap().0.is_err());
        assert!(parse("GET /favicon.ico HTTP/1.1").is_none());
    }

    #[test]
    fn wrong_state_is_ignored() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = l.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let hit = |p: &str| {
                let mut s = std::net::TcpStream::connect(a).unwrap();
                write!(s, "GET {p} HTTP/1.1\r\n\r\n").unwrap();
                let mut o = String::new();
                let _ = s.read_to_string(&mut o);
                o
            };
            assert!(hit("/discord?code=saldirgan&state=baska").contains("404"));
            assert!(hit("/discord?code=dogru&state=bizim").contains("Giriş tamam"));
        });
        assert_eq!(wait_code(&l, "bizim", Duration::from_secs(10)).unwrap(), "dogru");
        t.join().unwrap();
    }

    #[test]
    fn profile_from_mock_discord() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        std::env::set_var("ANKA_DISCORD", format!("http://{}", l.local_addr().unwrap()));
        let seen = std::sync::Arc::new(parking_lot::Mutex::new(String::new()));
        let s2 = seen.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut r = BufReader::new(c);
                let (mut first, mut len, mut auth) = (String::new(), 0usize, false);
                r.read_line(&mut first).unwrap();
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap() < 3 { break; }
                    let h = h.to_lowercase();
                    if let Some(v) = h.strip_prefix("content-length:") { len = v.trim().parse().unwrap(); }
                    auth |= h.starts_with("authorization: bearer gizli");
                }
                let mut b = vec![0; len];
                r.read_exact(&mut b).unwrap();
                *s2.lock() += &format!("{} {}\n", first.trim(), String::from_utf8_lossy(&b));
                let body: Vec<u8> = if first.contains("/oauth2/token/revoke") { b"{}".to_vec() }
                    else if first.contains("/oauth2/token") { br#"{"access_token":"gizli","refresh_token":"r"}"#.to_vec() }
                    else if first.contains("/users/@me") && auth { r#"{"id":"123","username":"deneme","global_name":"Şahin","avatar":"a_1f","email":"x@y.z"}"#.as_bytes().to_vec() }
                    else { b"\x89PNGveri".to_vec() };
                write!(r.get_mut(), "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", body.len()).unwrap();
                r.get_mut().write_all(&body).unwrap();
            }
        });
        let p = fetch_profile("kod", "dogrulayici", "http://127.0.0.1:47817/discord").unwrap();
        assert_eq!((&p["name"], &p["user"]), (&json!("Şahin"), &json!("deneme")));
        assert!(p["avatar"].as_str().unwrap().starts_with("data:image/png;base64,"));
        let t = p.to_string();
        assert!(!t.contains("gizli") && !t.contains("123") && !t.contains("x@y.z"), "anahtar, numara ve e-posta saklanmamalı");
        let s = seen.lock();
        assert!(s.contains("code_verifier=dogrulayici") && s.contains("revoke token") == false && s.contains("/oauth2/token/revoke"), "{s}");
        assert!(!s.contains("secret"));
    }
}
