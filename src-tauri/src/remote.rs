//! Anka Mobil: aynı arayüzü ev ağındaki telefona açar. Varsayılan olarak kapalıdır.
//! Güvenlik: 128 bitlik eşleştirme anahtarı (karekodda), yalnızca yerel ağ adresleri, sabit Host denetimi ve
//! izinli komut listesi (main.rs: remote_call). Silme, kaldırma, güncelleme ve dosya seçme telefondan yapılamaz.
use crate::{net, store, util::*};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::Read;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tiny_http::{Header, Method, Request, Response, Server};

const PORT: u16 = 47816;
const RULE: &str = "Anka Mobil";

struct Running { server: Arc<Server>, host: String }
static RUN: Lazy<Mutex<Option<Running>>> = Lazy::new(Default::default);
static EVENTS: Lazy<Mutex<VecDeque<(u64, &'static str, Value)>>> = Lazy::new(Default::default);
static SEQ: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicUsize = AtomicUsize::new(0);
static FAILS: Lazy<Mutex<(u32, Option<Instant>)>> = Lazy::new(Default::default);
static SEEN: Lazy<Mutex<Option<Instant>>> = Lazy::new(Default::default);

pub type Call = Arc<dyn Fn(&str, Value) -> Res<Value> + Send + Sync>;

/// Arayüze giden olaylar telefona da ulaşsın (son 200).
pub fn push(topic: &'static str, v: &Value) {
    if RUN.lock().is_none() {
        return;
    }
    let mut e = EVENTS.lock();
    e.push_back((SEQ.fetch_add(1, Ordering::SeqCst) + 1, topic, v.clone()));
    while e.len() > 200 {
        e.pop_front();
    }
}

fn token() -> String {
    let t = store::settings().remote_key;
    if t.len() == 32 {
        return t;
    }
    renew_key()
}
fn renew_key() -> String {
    use windows::Win32::Security::Cryptography::*;
    let mut b = [0u8; 16];
    let ok = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
    assert!(ok, "rastgele sayı üretilemedi");
    let t = hex(&b);
    let k = t.clone();
    let _ = store::update_settings(|s| s.remote_key = k);
    t
}

/// Süresi içerikten bağımsız karşılaştırma.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (p, q)| x | (p ^ q)) == 0
}

pub fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        IpAddr::V6(v) => v.is_loopback() || v.to_ipv4_mapped().is_some_and(|v| v.is_private() || v.is_loopback()),
    }
}

fn asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    macro_rules! f { ($p:literal) => { include_bytes!(concat!("../../ui/", $p)) as &[u8] }; }
    Some(match path {
        "/style.css" => (f!("style.css"), "text/css"),
        "/app.js" => (f!("app.js"), "text/javascript"),
        "/themes.js" => (f!("themes.js"), "text/javascript"),
        "/remote.js" => (f!("remote.js"), "text/javascript"),
        "/manifest.json" => (f!("manifest.json"), "application/manifest+json"),
        "/assets/mark.svg" => (f!("assets/mark.svg"), "image/svg+xml"),
        "/assets/devre.svg" => (f!("assets/devre.svg"), "image/svg+xml"),
        "/assets/icon.png" => (f!("assets/icon.png"), "image/png"),
        "/assets/fonts/newsreader-latin-wght-normal.woff2" => (f!("assets/fonts/newsreader-latin-wght-normal.woff2"), "font/woff2"),
        "/assets/fonts/newsreader-latin-ext-wght-normal.woff2" => (f!("assets/fonts/newsreader-latin-ext-wght-normal.woff2"), "font/woff2"),
        _ => return None,
    })
}

fn page() -> String {
    include_str!("../../ui/index.html")
        .replace("<script src=\"themes.js\">", "<script src=\"remote.js\"></script>\n<script src=\"themes.js\">")
        .replace("</title>", "</title>\n<link rel=\"manifest\" href=\"manifest.json\"><link rel=\"apple-touch-icon\" href=\"assets/icon.png\"><meta name=\"apple-mobile-web-app-capable\" content=\"yes\"><meta name=\"mobile-web-app-capable\" content=\"yes\"><meta name=\"theme-color\" content=\"#141216\">")
}

fn send(r: Request, code: u16, kind: &str, body: Vec<u8>) {
    let mut resp = Response::from_data(body).with_status_code(code);
    for (k, v) in [
        ("Content-Type", kind),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
        ("Referrer-Policy", "no-referrer"),
        ("Content-Security-Policy", "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'"),
    ] {
        resp.add_header(Header::from_bytes(k, v).unwrap());
    }
    let _ = r.respond(resp);
}
fn send_json(r: Request, code: u16, v: Value) {
    send(r, code, "application/json", v.to_string().into_bytes());
}

fn header(r: &Request, name: &'static str) -> String {
    r.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string()).unwrap_or_default()
}

fn handle(mut r: Request, host: &str, call: &Call) {
    let from_home = r.remote_addr().is_some_and(|a| local(a.ip()));
    // Host denetimi: başka bir sitenin alan adını bu adrese yönlendirip arayüzü okumasını engeller.
    if !from_home || header(&r, "Host") != host {
        return send(r, 403, "text/plain; charset=utf-8", "Yalnızca ev ağından açılabilir.".into());
    }
    let path = r.url().split('?').next().unwrap_or("").to_string();
    match (r.method().clone(), path.as_str()) {
        (Method::Get, "/") => return send(r, 200, "text/html; charset=utf-8", page().into_bytes()),
        (Method::Get, p) => {
            return match asset(p) {
                Some((b, t)) => send(r, 200, t, b.to_vec()),
                None => send(r, 404, "text/plain", vec![]),
            }
        }
        (Method::Post, "/api") => {}
        _ => return send(r, 405, "text/plain", vec![]),
    }
    {
        let mut f = FAILS.lock();
        if f.1.is_some_and(|t| t.elapsed().as_secs() < 60) {
            drop(f);
            return send_json(r, 429, json!({"err": "Çok fazla hatalı deneme. Bir dakika bekle."}));
        }
        if !same(&header(&r, "X-Anka"), &token()) {
            f.0 += 1;
            if f.0 >= 10 {
                *f = (0, Some(Instant::now()));
            }
            drop(f);
            return send_json(r, 401, json!({"err": "Eşleştirme geçersiz. Bilgisayardaki karekodu yeniden okut."}));
        }
        *f = (0, None);
    }
    *SEEN.lock() = Some(Instant::now());
    let mut body = String::new();
    if r.as_reader().take(64 << 10).read_to_string(&mut body).is_err() {
        return send_json(r, 400, json!({"err": "bozuk istek"}));
    }
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let cmd = v["cmd"].as_str().unwrap_or("");
    if cmd == "events" {
        let since = v["since"].as_u64();
        let e = EVENTS.lock();
        let last = SEQ.load(Ordering::SeqCst);
        // İlk soruşta eski olaylar gönderilmez, yalnızca numara verilir.
        let list: Vec<Value> = e.iter().filter(|x| since.is_some_and(|s| x.0 > s)).map(|x| json!([x.1, x.2])).collect();
        drop(e);
        return send_json(r, 200, json!({"ok": {"last": last, "list": list}}));
    }
    let out = match call(cmd, v["args"].clone()) {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"err": e}),
    };
    send_json(r, 200, out);
}

fn serve(server: Arc<Server>, host: String, call: Call) {
    std::thread::spawn(move || {
        for r in server.incoming_requests() {
            if BUSY.load(Ordering::SeqCst) >= 24 {
                send(r, 503, "text/plain", vec![]);
                continue;
            }
            BUSY.fetch_add(1, Ordering::SeqCst);
            let (h, c) = (host.clone(), call.clone());
            std::thread::spawn(move || {
                struct Done;
                impl Drop for Done {
                    fn drop(&mut self) {
                        BUSY.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                let _d = Done;
                handle(r, &h, &c);
            });
        }
    });
}

fn firewall(on: bool) {
    let ns = sys32("netsh.exe");
    let _ = run(&ns, &["advfirewall", "firewall", "delete", "rule", &format!("name={RULE}")]);
    if on {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let _ = run(&ns, &["advfirewall", "firewall", "add", "rule", &format!("name={RULE}"), "dir=in", "action=allow", "protocol=TCP",
            &format!("localport={PORT}"), "remoteip=localsubnet", &format!("program={exe}")]);
    }
}

pub fn start(call: Call) -> Res<()> {
    let mut run = RUN.lock();
    if run.is_some() {
        return Ok(());
    }
    let ip = net::local_ip().filter(|i| local(IpAddr::V4(*i))).ok_or("Ev ağı bulunamadı. Bilgisayar modeme bağlı olmalı.")?;
    let host = format!("{ip}:{PORT}");
    let server = Arc::new(Server::http((ip, PORT)).map_err(|e| format!("Telefon bağlantısı açılamadı: {e}"))?);
    firewall(true);
    serve(server.clone(), host.clone(), call);
    *run = Some(Running { server, host });
    Ok(())
}

pub fn stop() {
    let old = RUN.lock().take();
    if let Some(r) = old {
        r.server.unblock();
        // Açık kalan bağlantılardan gelen istekler yanıtsız kalmasın: telefon koptuğunu hemen anlasın.
        std::thread::spawn(move || {
            while let Ok(Some(q)) = r.server.recv_timeout(std::time::Duration::from_secs(20)) {
                send_json(q, 503, json!({"off": true}));
            }
        });
        firewall(false);
    }
    EVENTS.lock().clear();
}

pub fn renew() {
    renew_key();
}

fn qr(text: &str) -> String {
    let Ok(c) = qrcode::QrCode::new(text) else { return String::new() };
    let (w, colors) = (c.width(), c.to_colors());
    let d: String = colors.iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark).map(|(i, _)| format!("M{} {}h1v1h-1z", i % w + 4, i / w + 4)).collect();
    format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {0} {0}\" shape-rendering=\"crispEdges\"><path fill=\"#fff\" d=\"M0 0h{0}v{0}H0z\"/><path d=\"{d}\"/></svg>", w + 8)
}

pub fn status() -> Value {
    let run = RUN.lock();
    let Some(r) = run.as_ref() else { return json!({"on": false}) };
    // Anahtar # işaretinden sonra: tarayıcı bu kısmı ağ üzerinden göndermez.
    let url = format!("http://{}/#{}", r.host, token());
    json!({"on": true, "url": url, "address": r.host, "qr": qr(&url), "seen": SEEN.lock().map(|t| t.elapsed().as_secs())})
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpStream;

    fn http(host: &str, raw: String) -> (u16, String) {
        let mut s = TcpStream::connect(host).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        (out[9..12].parse().unwrap(), out)
    }

    #[test]
    fn only_paired_phones_and_allowed_hosts() {
        let server = Arc::new(Server::http("127.0.0.1:0").unwrap());
        let host = server.server_addr().to_ip().unwrap().to_string();
        serve(server, host.clone(), Arc::new(|c, a| if c == "live" { Ok(json!({"cpu": 5, "a": a})) } else { Err("yasak".into()) }));
        let key = token();
        assert_eq!((key.len(), key == renew_key()), (32, false));
        let key = token();
        let post = |h: &str, k: &str, b: &str| http(&host, format!("POST /api HTTP/1.1\r\nHost: {h}\r\nX-Anka: {k}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len()));
        let get = |h: &str, p: &str| http(&host, format!("GET {p} HTTP/1.1\r\nHost: {h}\r\nConnection: close\r\n\r\n"));
        let (c, b) = get(&host, "/");
        assert!(c == 200 && b.contains("remote.js") && b.contains("frame-ancestors 'none'") && !b.contains(&key), "sayfa anahtarı içermemeli");
        assert_eq!(get("kotu.example.com", "/").0, 403, "DNS yönlendirme engellenmeli");
        assert_eq!(get(&host, "/../Cargo.toml").0, 404);
        assert_eq!(get(&host, "/api").0, 404);
        let live = r#"{"cmd":"live","args":{"x":1}}"#;
        assert_eq!(post(&host, "", live).0, 401);
        assert_eq!(post(&host, &"0".repeat(32), live).0, 401);
        let (c, b) = post(&host, &key, live);
        assert!(c == 200 && b.contains(r#""cpu":5"#));
        assert!(post(&host, &key, r#"{"cmd":"uninstall"}"#).1.contains("yasak"));
        for _ in 0..10 { post(&host, "yanlis", live); }
        assert_eq!(post(&host, &key, live).0, 429, "deneme yanılma kilitlenmeli");
        *FAILS.lock() = (0, None);
    }

    #[test]
    fn address_filter_and_qr() {
        for (a, ok) in [("192.168.1.5", true), ("10.0.0.2", true), ("127.0.0.1", true), ("8.8.8.8", false), ("::ffff:192.168.1.2", true), ("2001:db8::1", false)] {
            assert_eq!(local(a.parse().unwrap()), ok, "{a}");
        }
        assert!(qr("http://192.168.1.5:47816/#abc").contains("<path"));
    }
}
