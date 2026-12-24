//! İnce ayar motoru. Katalog ui/data/tweaks.json içindedir; her işlem önce eski durumu yedekler.
use crate::{store, util::*};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use winreg::enums::*;
use winreg::{RegKey, RegValue, HKEY};

#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Op {
    /// `value: null` = değeri sil. `def` = Windows varsayılanı (yedek yoksa buna dönülür).
    Reg { hive: String, path: String, name: String, value: Value, #[serde(default)] def: Value },
    /// "A=1;B=0;" biçimli metnin içindeki tek anahtar.
    Kv { hive: String, path: String, name: String, key: String, value: String },
    Service { name: String, start: u32, def: u32 },
    Power,
    Hibernate,
    Disallow { exe: String },
}

#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct Tweak {
    pub id: String,
    pub group: String,
    pub title: String,
    pub what: String,
    pub impact: String,
    pub risk: String,
    #[serde(default)]
    pub warn: String,
    #[serde(default)]
    pub reboot: bool,
    #[serde(default)]
    pub recommended: bool,
    pub ops: Vec<Op>,
}

pub static CATALOG: Lazy<Vec<Tweak>> =
    Lazy::new(|| serde_json::from_str(include_str!("../../ui/data/tweaks.json")).expect("tweaks.json"));

fn hive(h: &str) -> HKEY {
    if h == "HKCU" { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE }
}

fn enc_raw(v: &RegValue) -> Value {
    json!({"t": v.vtype.clone() as u32, "b": hex(&v.bytes)})
}

fn dec_raw(v: &Value) -> Option<RegValue> {
    let bytes = unhex(v["b"].as_str()?)?;
    let vtype = match v["t"].as_u64()? {
        1 => REG_SZ, 2 => REG_EXPAND_SZ, 3 => REG_BINARY, 4 => REG_DWORD, 7 => REG_MULTI_SZ, 11 => REG_QWORD,
        _ => return None,
    };
    Some(RegValue { bytes: bytes.into(), vtype })
}

pub fn reg_read(h: &str, path: &str, name: &str) -> Option<RegValue> {
    RegKey::predef(hive(h)).open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY).ok()?.get_raw_value(name).ok()
}

pub fn reg_value(h: &str, path: &str, name: &str) -> Value {
    let Some(v) = reg_read(h, path, name) else { return Value::Null };
    match v.vtype {
        REG_DWORD if v.bytes.len() >= 4 => json!(u32::from_le_bytes([v.bytes[0], v.bytes[1], v.bytes[2], v.bytes[3]])),
        REG_SZ | REG_EXPAND_SZ => {
            let u: Vec<u16> = v.bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            json!(String::from_utf16_lossy(&u).trim_end_matches('\0'))
        }
        _ => json!({"raw": hex(&v.bytes)}),
    }
}

fn open_rw(h: &str, path: &str) -> Res<RegKey> {
    RegKey::predef(hive(h))
        .create_subkey_with_flags(path, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY)
        .map(|x| x.0)
        .map_err(|e| format!("{h}\\{path}: {e}"))
}

pub fn reg_write(h: &str, path: &str, name: &str, v: &Value) -> Res<()> {
    let r = match v {
        Value::Null => return reg_delete(h, path, name),
        Value::Number(n) => open_rw(h, path)?.set_value(name, &(n.as_u64().unwrap_or(0) as u32)),
        Value::String(s) => open_rw(h, path)?.set_value(name, s),
        _ => return Err("desteklenmeyen kayıt defteri değeri".into()),
    };
    r.map_err(|e| format!("{h}\\{path}\\{name}: {e}"))
}

pub fn reg_delete(h: &str, path: &str, name: &str) -> Res<()> {
    let Ok(k) = RegKey::predef(hive(h)).open_subkey_with_flags(path, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY) else {
        return if reg_read(h, path, name).is_none() { Ok(()) } else { Err(format!("{h}\\{path}: erişilemedi")) };
    };
    match k.delete_value(name) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{h}\\{path}\\{name}: {e}")),
        _ => Ok(()),
    }
}

pub fn kv_set(text: &str, key: &str, value: Option<&str>) -> String {
    let mut out: Vec<String> = text
        .split(';')
        .filter(|p| !p.trim().is_empty() && p.split('=').next().map(str::trim) != Some(key))
        .map(|p| p.trim().to_string())
        .collect();
    if let Some(v) = value {
        out.push(format!("{key}={v}"));
    }
    out.iter().map(|p| format!("{p};")).collect()
}

pub fn kv_get(text: &str, key: &str) -> Option<String> {
    text.split(';').find_map(|p| p.split_once('=').filter(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string()))
}

const POWER_KEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Power\\User\\PowerSchemes";
const HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
const ULTIMATE: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
/// Bizim oluşturduğumuz "Nihai Performans" kopyası; sabit GUID sayesinde tekrar tekrar çoğalmaz.
const OURS: &str = "a17ca000-0a11-4b1a-9c11-f0e11a5e0001";

pub fn power_active() -> String {
    reg_value("HKLM", POWER_KEY, "ActivePowerScheme").as_str().unwrap_or("").to_lowercase()
}

pub fn power_set(guid: &str) -> Res<()> {
    run(sys32("powercfg.exe"), &["/setactive", guid]).map(|_| ())
}

pub fn power_max() -> Res<()> {
    let pc = sys32("powercfg.exe");
    if power_set(OURS).is_ok() {
        return Ok(());
    }
    if run(&pc, &["/duplicatescheme", ULTIMATE, OURS]).is_ok() && power_set(OURS).is_ok() {
        let _ = run(&pc, &["/changename", OURS, "Anka - Tam Performans"]);
        return Ok(());
    }
    power_set(HIGH).map_err(|_| "Bu bilgisayar yüksek performans planını desteklemiyor (bazı dizüstülerde normaldir).".to_string())
}

fn svc_path(name: &str) -> String {
    format!("SYSTEM\\CurrentControlSet\\Services\\{name}")
}

fn svc_start(name: &str) -> Option<u32> {
    reg_value("HKLM", &svc_path(name), "Start").as_u64().map(|v| v as u32)
}

fn svc_set(name: &str, start: u32, delayed: bool) -> Res<()> {
    let mode = match start { 2 if delayed => "delayed-auto", 2 => "auto", 3 => "demand", _ => "disabled" };
    run(sys32("sc.exe"), &["config", name, "start=", mode])?;
    // Durmuş/zaten çalışan hizmet hata döndürür; başlangıç türü asıl ayardır.
    if start == 4 {
        let _ = run(sys32("sc.exe"), &["stop", name]);
    } else if start == 2 {
        let _ = run(sys32("sc.exe"), &["start", name]);
    }
    Ok(())
}

const DISALLOW: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer";

fn disallow_entries() -> Vec<(String, String)> {
    let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(format!("{DISALLOW}\\DisallowRun")) else { return vec![] };
    k.enum_values().flatten().map(|(n, v)| (n, v.to_string())).collect()
}

fn disallow_set(exe: &str, on: bool) -> Res<()> {
    let key = format!("{DISALLOW}\\DisallowRun");
    let cur = disallow_entries();
    if on {
        if !cur.iter().any(|(_, v)| v.eq_ignore_ascii_case(exe)) {
            let slot = (1..).find(|i| !cur.iter().any(|(n, _)| *n == i.to_string())).unwrap();
            reg_write("HKCU", &key, &slot.to_string(), &json!(exe))?;
        }
        reg_write("HKCU", DISALLOW, "DisallowRun", &json!(1))
    } else {
        for (n, _) in cur.iter().filter(|(_, v)| v.eq_ignore_ascii_case(exe)) {
            reg_delete("HKCU", &key, n)?;
        }
        if disallow_entries().is_empty() {
            reg_delete("HKCU", DISALLOW, "DisallowRun")?;
        }
        Ok(())
    }
}

impl Op {
    pub fn active(&self) -> bool {
        match self {
            Op::Reg { hive, path, name, value, .. } => reg_value(hive, path, name) == *value,
            Op::Kv { hive, path, name, key, value } => {
                reg_value(hive, path, name).as_str().and_then(|t| kv_get(t, key)).as_deref() == Some(value)
            }
            // Bilgisayarda olmayan hizmet zaten çalışmıyordur.
            Op::Service { name, start, .. } => svc_start(name).map_or(true, |s| s == *start),
            Op::Power => [HIGH, ULTIMATE, OURS].contains(&power_active().as_str()),
            Op::Hibernate => reg_value("HKLM", "SYSTEM\\CurrentControlSet\\Control\\Power", "HibernateEnabled") == json!(0),
            Op::Disallow { exe } => disallow_entries().iter().any(|(_, v)| v.eq_ignore_ascii_case(exe)),
        }
    }

    fn snapshot(&self) -> Value {
        match self {
            Op::Reg { hive, path, name, .. } => reg_read(hive, path, name).map_or(Value::Null, |v| enc_raw(&v)),
            Op::Kv { hive, path, name, key, .. } => json!(reg_value(hive, path, name).as_str().and_then(|t| kv_get(t, key))),
            Op::Service { name, .. } => json!({
                "start": svc_start(name),
                "delayed": reg_value("HKLM", &svc_path(name), "DelayedAutostart") == json!(1)
            }),
            Op::Power => json!(power_active()),
            Op::Hibernate | Op::Disallow { .. } => json!(self.active()),
        }
    }

    fn apply(&self) -> Res<()> {
        match self {
            Op::Reg { hive, path, name, value, .. } => reg_write(hive, path, name, value),
            Op::Kv { hive, path, name, key, value } => {
                let cur = reg_value(hive, path, name);
                reg_write(hive, path, name, &json!(kv_set(cur.as_str().unwrap_or(""), key, Some(value))))
            }
            Op::Service { name, start, .. } => match svc_start(name) {
                None => Ok(()),
                Some(s) if s == *start => Ok(()),
                Some(_) => svc_set(name, *start, false),
            },
            Op::Power => power_max(),
            Op::Hibernate => run(sys32("powercfg.exe"), &["/hibernate", "off"]).map(|_| ()),
            Op::Disallow { exe } => disallow_set(exe, true),
        }
    }

    fn restore(&self, old: Option<&Value>) -> Res<()> {
        match self {
            Op::Reg { hive, path, name, def, .. } => match old {
                None => reg_write(hive, path, name, def),
                Some(Value::Null) => reg_delete(hive, path, name),
                Some(v) => {
                    let raw = dec_raw(v).ok_or("yedek okunamadı")?;
                    open_rw(hive, path)?.set_raw_value(name, &raw).map_err(es)
                }
            },
            Op::Kv { hive, path, name, key, .. } => {
                let cur = reg_value(hive, path, name);
                let next = kv_set(cur.as_str().unwrap_or(""), key, old.and_then(|v| v.as_str()));
                if next.is_empty() { reg_delete(hive, path, name) } else { reg_write(hive, path, name, &json!(next)) }
            }
            Op::Service { name, def, .. } => {
                if svc_start(name).is_none() {
                    return Ok(());
                }
                let start = old.and_then(|v| v["start"].as_u64()).map_or(*def, |v| v as u32);
                svc_set(name, start, old.map_or(false, |v| v["delayed"] == json!(true)))
            }
            Op::Power => {
                let g = old.and_then(|v| v.as_str()).filter(|g| g.len() == 36).unwrap_or("381b4222-f694-41f0-9685-ff5bb260df2e");
                power_set(g)
            }
            Op::Hibernate => match old {
                Some(Value::Bool(true)) => Ok(()),
                _ => run(sys32("powercfg.exe"), &["/hibernate", "on"]).map(|_| ()),
            },
            Op::Disallow { exe } => match old {
                Some(Value::Bool(true)) => Ok(()),
                _ => disallow_set(exe, false),
            },
        }
    }
}

pub fn find(id: &str) -> Res<&'static Tweak> {
    CATALOG.iter().find(|t| t.id == id).ok_or_else(|| format!("Bilinmeyen ayar: {id}"))
}

pub fn list() -> Vec<Value> {
    CATALOG
        .iter()
        .map(|t| {
            let mut v = serde_json::to_value(t).unwrap();
            v["active"] = json!(t.ops.iter().all(Op::active));
            v["by_anka"] = json!(store::backup_get(&t.id).is_some());
            v.as_object_mut().unwrap().remove("ops");
            v
        })
        .collect()
}

fn mouse_refresh(id: &str) {
    if id != "mouse-accel" {
        return;
    }
    // Oturumu kapatmadan etkinleşsin.
    use windows::Win32::UI::WindowsAndMessaging::*;
    let read = |n| reg_value("HKCU", "Control Panel\\Mouse", n).as_str().and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
    let mut v = [read("MouseThreshold1"), read("MouseThreshold2"), read("MouseSpeed")];
    unsafe {
        let _ = SystemParametersInfoW(SPI_SETMOUSE, 0, Some(v.as_mut_ptr() as *mut _), SPIF_SENDCHANGE);
    }
}

pub fn apply(t: &Tweak) -> Res<()> {
    store::backup_put(&t.id, t.ops.iter().map(Op::snapshot).collect())?;
    for (i, op) in t.ops.iter().enumerate() {
        if let Err(e) = op.apply() {
            // Yarım uygulanmış ayar bırakma: başarısız olan dahil geri sar.
            let old = store::backup_get(&t.id).unwrap_or_default();
            let failed: Vec<String> =
                t.ops[..=i].iter().enumerate().filter_map(|(j, o)| o.restore(old.get(j)).err()).collect();
            if failed.is_empty() {
                let _ = store::backup_drop(&t.id);
            }
            return Err(e);
        }
    }
    mouse_refresh(&t.id);
    store::log("ayar", format!("{} uygulandı", t.title), t.what.clone(), Some(t.id.clone()));
    Ok(())
}

pub fn undo(t: &Tweak) -> Res<()> {
    let old = store::backup_get(&t.id);
    let errs: Vec<String> = t
        .ops
        .iter()
        .enumerate()
        .filter_map(|(i, op)| op.restore(old.as_ref().and_then(|o| o.get(i))).err())
        .collect();
    mouse_refresh(&t.id);
    if !errs.is_empty() {
        return Err(errs.join("\n")); // yedek duruyor, tekrar denenebilir
    }
    store::backup_drop(&t.id)?;
    store::log("geri", format!("{} geri alındı", t.title), "Önceki değerler geri yüklendi.", None);
    Ok(())
}

/// Kaldırmadan önce: Anka'nın değiştirdiği her ayarı geri alır. Geri alınamayanların açıklamasını döndürür.
pub fn undo_all() -> Vec<String> {
    let mut errs = vec![];
    for id in store::backup_ids() {
        let r = if id == crate::gpu::BACKUP { crate::gpu::undo() } else { find(&id).and_then(undo) };
        if let Err(e) = r {
            errs.push(format!("{id}: {e}"));
        }
    }
    if power_active() == OURS {
        let _ = power_set("381b4222-f694-41f0-9685-ff5bb260df2e");
    }
    let _ = run(sys32("powercfg.exe"), &["/delete", OURS]);
    errs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_is_valid() {
        let mut ids: Vec<_> = CATALOG.iter().map(|t| &t.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(n, ids.len(), "tekrarlanan kimlik");
        for t in CATALOG.iter() {
            assert!(!t.ops.is_empty(), "{}", t.id);
            assert!(["yüksek", "orta", "düşük", "yok"].contains(&t.impact.as_str()), "{}", t.id);
            assert!(["güvenli", "dikkat", "riskli"].contains(&t.risk.as_str()), "{}", t.id);
            assert!(t.risk == "güvenli" || !t.warn.is_empty(), "{} uyarısız", t.id);
            assert!(!(t.recommended && t.risk == "riskli"), "{} riskli ama önerilen", t.id);
        }
    }

    #[test]
    fn kv_merge_keeps_other_keys() {
        let s = kv_set("VRROptimizeEnable=0;SwapEffectUpgradeEnable=0;", "SwapEffectUpgradeEnable", Some("1"));
        assert_eq!(s, "VRROptimizeEnable=0;SwapEffectUpgradeEnable=1;");
        assert_eq!(kv_get(&s, "VRROptimizeEnable").as_deref(), Some("0"));
        assert_eq!(kv_set(&s, "SwapEffectUpgradeEnable", None), "VRROptimizeEnable=0;");
    }

    /// Gerçek kayıt defterinde: uygula -> tekrar uygula -> geri al, ilk değer aynen dönmeli.
    #[test]
    fn registry_roundtrip_restores_original() {
        let p = "Software\\AnkaTest";
        reg_write("HKCU", p, "Var", &json!("ilk")).unwrap();
        reg_delete("HKCU", p, "Yok").unwrap();
        let op = |name: &str| Op::Reg { hive: "HKCU".into(), path: p.into(), name: name.into(), value: json!(1), def: Value::Null };
        let t = Tweak {
            id: "test-rt".into(), group: "".into(), title: "t".into(), what: "".into(), impact: "yok".into(),
            risk: "güvenli".into(), warn: "".into(), reboot: false, recommended: false, ops: vec![op("Var"), op("Yok")],
        };
        apply(&t).unwrap();
        apply(&t).unwrap();
        assert!(t.ops.iter().all(Op::active));
        undo(&t).unwrap();
        assert_eq!(reg_value("HKCU", p, "Var"), json!("ilk"));
        assert_eq!(reg_value("HKCU", p, "Yok"), Value::Null);
    }

    #[test]
    fn disallow_roundtrip() {
        disallow_set("baska.exe", true).unwrap();
        disallow_set("msedge.exe", true).unwrap();
        disallow_set("MSEDGE.exe", true).unwrap();
        assert_eq!(disallow_entries().len(), 2);
        disallow_set("msedge.exe", false).unwrap();
        assert_eq!(disallow_entries().len(), 1);
        assert_eq!(reg_value("HKCU", DISALLOW, "DisallowRun"), json!(1));
        disallow_set("baska.exe", false).unwrap();
        assert_eq!(reg_value("HKCU", DISALLOW, "DisallowRun"), Value::Null);
    }
}
