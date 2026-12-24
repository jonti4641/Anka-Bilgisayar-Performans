//! Minecraft Java hızlandırma: Fabric + açık kaynak performans modları (Sodium, Lithium...), resmî kaynaklardan.
//! Mevcut modlara ve dünyalara dokunmaz: ayrı mod klasörü olan yeni bir başlatıcı profili ekler.
use crate::{diag, store, util::*};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use std::path::{Path, PathBuf};
use std::time::Duration;

const MODS: &[(&str, &str)] = &[
    ("fabric-api", "Fabric API"), ("sodium", "Sodium"), ("lithium", "Lithium"),
    ("ferrite-core", "FerriteCore"), ("immediatelyfast", "ImmediatelyFast"), ("entityculling", "Entity Culling"),
];

fn api(var: &str, def: &str) -> String {
    #[cfg(any(test, debug_assertions))]
    if let Ok(b) = std::env::var(var) {
        return b;
    }
    let _ = var;
    def.into()
}
fn modrinth() -> String { api("ANKA_MODRINTH", "https://api.modrinth.com/v2") }
fn fabric() -> String { api("ANKA_FABRIC", "https://meta.fabricmc.net/v2") }

fn get(url: &str, limit: u64) -> Res<Vec<u8>> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(120))).user_agent("anka/1.0.0").tls_config(tls()).build().into();
    let mut r = a.get(url).call().map_err(|e| format!("İndirilemedi ({}): {e}", url.split('/').nth(2).unwrap_or("")))?;
    r.body_mut().with_config().limit(limit).read_to_vec().map_err(es)
}
fn get_json(url: &str) -> Res<Value> {
    serde_json::from_slice(&get(url, 64 << 20)?).map_err(es)
}

fn root() -> PathBuf {
    PathBuf::from(env("APPDATA")).join(".minecraft")
}

/// "1.21.8" ya da "26.1" gibi; ön sürümler ("25w14a", "1.21-pre1") değil. Yol ve adres içinde kullanılacağı için sıkı.
pub fn is_release(v: &str) -> bool {
    v.len() <= 12 && v.contains('.') && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}
fn ver_key(v: &str) -> Vec<u32> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

pub fn versions() -> Res<Value> {
    if !root().is_dir() {
        return Err("Minecraft Java Edition bulunamadı. Resmî başlatıcıyı kurup oyunu en az bir kez aç.".into());
    }
    let d = get_json(&format!("{}/project/sodium/version?loaders=%5B%22fabric%22%5D", modrinth()))?;
    let mut v: Vec<String> = d.as_array().into_iter().flatten()
        .flat_map(|x| x["game_versions"].as_array().cloned().unwrap_or_default())
        .filter_map(|x| x.as_str().map(String::from)).filter(|x| is_release(x)).collect();
    v.sort_by_key(|x| std::cmp::Reverse(ver_key(x)));
    v.dedup();
    let have: Vec<String> = std::fs::read_dir(root().join("versions")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    Ok(json!({"versions": v, "installed": have, "ram": ram_gb(diag::live()["ram_total"].as_u64().unwrap_or(0))}))
}

/// Oyuna ayrılacak bellek. Fazlası çöp toplayıcıyı uzatıp takılma yapar, o yüzden 6 GB'ta durur.
pub fn ram_gb(total: u64) -> u64 {
    match total >> 30 { 0..=5 => 2, 6..=11 => 3, 12..=23 => 4, _ => 6 }
}

fn pick(list: &Value) -> Option<&Value> {
    let a = list.as_array()?;
    a.iter().find(|v| v["version_type"] == "release").or(a.first())
}

fn safe_name(n: &str) -> bool {
    !n.is_empty() && n.len() < 160 && !n.contains(['/', '\\', ':', '\0']) && !n.starts_with('.')
}

pub fn install(ver: &str, emit: &dyn Fn(Value)) -> Res<Value> {
    if !is_release(ver) {
        return Err("Geçersiz sürüm.".into());
    }
    if diag::processes().iter().any(|p| ["minecraftlauncher.exe", "minecraft.exe"].contains(&p.exe.to_lowercase().as_str())) {
        return Err("Önce Minecraft başlatıcısını kapat; açıkken profil listesini kendi kaydıyla ezer.".into());
    }
    install_to(&root(), ver, ram_gb(diag::live()["ram_total"].as_u64().unwrap_or(0)), emit)
}

fn install_to(mc: &Path, ver: &str, ram: u64, emit: &dyn Fn(Value)) -> Res<Value> {
    let profiles: Vec<PathBuf> = ["launcher_profiles.json", "launcher_profiles_microsoft_store.json"].iter().map(|f| mc.join(f)).filter(|p| p.exists()).collect();
    if profiles.is_empty() {
        return Err("Başlatıcı profili bulunamadı. Resmî başlatıcıyı bir kez açıp kapat.".into());
    }
    emit(json!({"stage": "Fabric hazırlanıyor"}));
    let loaders = get_json(&format!("{}/versions/loader/{ver}", fabric()))?;
    let loader = loaders.as_array().into_iter().flatten().map(|x| &x["loader"])
        .find(|l| l["stable"] == json!(true)).or(loaders[0].get("loader")).and_then(|l| l["version"].as_str())
        .filter(|v| safe_name(v)).ok_or("Bu sürüm için Fabric yok.")?.to_string();
    let prof = get_json(&format!("{}/versions/loader/{ver}/{loader}/profile/json", fabric()))?;
    let id = prof["id"].as_str().filter(|i| safe_name(i)).ok_or("Fabric yanıtı beklenmedik.")?.to_string();

    // Önce her şeyi indir ve doğrula, sonra diske koy: yarım kurulum kalmasın.
    let (mut files, mut names, mut skipped) = (vec![], vec![], vec![]);
    for (slug, title) in MODS {
        emit(json!({"stage": format!("{title} indiriliyor")}));
        let list = get_json(&format!("{}/project/{slug}/version?loaders=%5B%22fabric%22%5D&game_versions=%5B%22{ver}%22%5D", modrinth()))?;
        let Some(v) = pick(&list) else {
            skipped.push(*title);
            continue;
        };
        let fs = v["files"].as_array().cloned().unwrap_or_default();
        let f = fs.iter().find(|f| f["primary"] == json!(true)).or(fs.first()).ok_or("Mod dosyası yok.")?;
        let (url, name, sha) = (f["url"].as_str().unwrap_or(""), f["filename"].as_str().unwrap_or(""), f["hashes"]["sha512"].as_str().unwrap_or(""));
        let trusted = url.starts_with("https://cdn.modrinth.com/") || (cfg!(test) && url.starts_with("http://127.0.0.1"));
        if !trusted || !safe_name(name) || !name.ends_with(".jar") {
            return Err(format!("{title}: beklenmeyen indirme adresi."));
        }
        let data = get(url, 64 << 20)?;
        if hex(&Sha512::digest(&data)) != sha.to_lowercase() {
            return Err(format!("{title}: indirilen dosyanın özeti tutmuyor, kurulum durduruldu."));
        }
        files.push((name.to_string(), data));
        names.push(*title);
    }
    if !names.contains(&"Sodium") {
        return Err(format!("Sodium henüz {ver} sürümünü desteklemiyor."));
    }
    emit(json!({"stage": "Profil ekleniyor"}));
    let rel = format!("anka-mods/{ver}");
    let dir = mc.join("anka-mods").join(ver);
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| format!("Eski mod klasörü silinemedi (oyun açık olabilir): {e}"))?;
    }
    std::fs::create_dir_all(&dir).map_err(es)?;
    for (n, d) in &files {
        std::fs::write(dir.join(n), d).map_err(es)?;
    }
    let vd = mc.join("versions").join(&id);
    std::fs::create_dir_all(&vd).map_err(es)?;
    std::fs::write(vd.join(format!("{id}.json")), serde_json::to_vec_pretty(&prof).map_err(es)?).map_err(es)?;

    let stamp = "1970-01-02T00:00:00.000Z";
    for p in &profiles {
        let raw = std::fs::read(p).map_err(es)?;
        let mut j: Value = serde_json::from_slice(&raw).map_err(|_| "Başlatıcı profil dosyası okunamadı, değiştirilmedi.".to_string())?;
        std::fs::write(p.with_extension("json.anka-yedek"), &raw).map_err(es)?;
        if !j["profiles"].is_object() {
            j["profiles"] = json!({});
        }
        j["profiles"][format!("anka-{ver}")] = json!({
            "created": stamp, "lastUsed": stamp, "icon": "Furnace_On", "name": format!("Anka {ver}"), "type": "custom", "lastVersionId": id,
            // Göreli yol: kullanıcı adında boşluk varsa başlatıcı bağımsız değişkenleri bölmesin.
            "javaArgs": format!("-Xmx{ram}G -XX:+UnlockExperimentalVMOptions -XX:+UseG1GC -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M -Dfabric.modsFolder={rel}"),
        });
        let tmp = p.with_extension("json.anka-tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(&j).map_err(es)?).map_err(es)?;
        std::fs::rename(&tmp, p).map_err(es)?;
    }
    store::log("oyun", format!("Minecraft {ver} hızlandırıldı"), format!("Başlatıcıda 'Anka {ver}' profilini seç. Modlar: {}", names.join(", ")), None);
    Ok(json!({"profile": format!("Anka {ver}"), "mods": names, "skipped": skipped}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn version_filter() {
        assert!(is_release("1.21.8") && is_release("26.1"));
        for v in ["25w14a", "1.21-pre1", "../..", "1..2", "", "1.21/x"] {
            assert!(!is_release(v), "{v}");
        }
        assert!(ver_key("1.21.10") > ver_key("1.21.9"));
        assert_eq!((ram_gb(8 << 30), ram_gb(16 << 30), ram_gb(64 << 30)), (3, 4, 6));
    }

    /// Gerçek sunuculara bağlanır: `cargo test live_ -- --ignored`
    #[test]
    #[ignore]
    fn live_apis() {
        let d = get_json("https://api.modrinth.com/v2/project/sodium/version?loaders=%5B%22fabric%22%5D&game_versions=%5B%221.21.8%22%5D").unwrap();
        assert!(pick(&d).unwrap()["files"][0]["url"].as_str().unwrap().starts_with("https://cdn.modrinth.com/"));
        let l = get_json("https://meta.fabricmc.net/v2/versions/loader/1.21.8").unwrap();
        let v = l[0]["loader"]["version"].as_str().unwrap();
        let p = get_json(&format!("https://meta.fabricmc.net/v2/versions/loader/1.21.8/{v}/profile/json")).unwrap();
        assert!(safe_name(p["id"].as_str().unwrap()) && p["inheritsFrom"] == "1.21.8");
    }

    #[test]
    fn install_against_mock() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        std::env::set_var("ANKA_MODRINTH", &base);
        std::env::set_var("ANKA_FABRIC", &base);
        let b2 = base.clone();
        let bad = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let bad2 = bad.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut r = BufReader::new(c);
                let mut first = String::new();
                r.read_line(&mut first).unwrap();
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap() == 0 || h.trim().is_empty() { break; }
                }
                let path = first.split(' ').nth(1).unwrap_or("").to_string();
                let body = if path.ends_with("/profile/json") {
                    json!({"id": "fabric-loader-0.17-1.21.8", "inheritsFrom": "1.21.8"}).to_string()
                } else if path.starts_with("/versions/loader/") {
                    json!([{"loader": {"version": "0.18-beta", "stable": false}}, {"loader": {"version": "0.17", "stable": true}}]).to_string()
                } else if path.starts_with("/jar/") {
                    if bad2.load(std::sync::atomic::Ordering::SeqCst) { "bozuk".into() } else { "jar".to_string() }
                } else if path.contains("/entityculling/") {
                    "[]".into()
                } else {
                    let slug = path.split('/').nth(2).unwrap();
                    json!([{"version_type": "release", "files": [{"primary": true, "url": format!("{b2}/jar/{slug}"), "filename": format!("{slug}.jar"),
                        "hashes": {"sha512": hex(&Sha512::digest(b"jar"))}}]}]).to_string()
                };
                write!(r.get_mut(), "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let mc = std::env::temp_dir().join("anka-mc");
        let _ = std::fs::remove_dir_all(&mc);
        std::fs::create_dir_all(&mc).unwrap();
        assert!(install_to(&mc, "1.21.8", 4, &|_| {}).is_err(), "profil dosyası yokken kurmamalı");
        std::fs::write(mc.join("launcher_profiles.json"), r#"{"profiles":{"benim":{"name":"Benim"}},"settings":{"x":1}}"#).unwrap();
        bad.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(install_to(&mc, "1.21.8", 4, &|_| {}).unwrap_err().contains("özeti"));
        assert!(!mc.join("anka-mods").exists(), "bozuk indirmede diske bir şey yazılmamalı");
        bad.store(false, std::sync::atomic::Ordering::SeqCst);
        let r = install_to(&mc, "1.21.8", 4, &|_| {}).unwrap();
        assert_eq!(r["skipped"], json!(["Entity Culling"]));
        let j: Value = serde_json::from_slice(&std::fs::read(mc.join("launcher_profiles.json")).unwrap()).unwrap();
        assert_eq!((&j["profiles"]["benim"]["name"], &j["settings"]["x"]), (&json!("Benim"), &json!(1)));
        assert_eq!(j["profiles"]["anka-1.21.8"]["lastVersionId"], "fabric-loader-0.17-1.21.8");
        assert!(mc.join("anka-mods\\1.21.8\\sodium.jar").exists() && mc.join("versions\\fabric-loader-0.17-1.21.8\\fabric-loader-0.17-1.21.8.json").exists());
    }
}
