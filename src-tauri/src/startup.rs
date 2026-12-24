//! Windows ile açılan programlar. Görev Yöneticisi'nin kullandığı StartupApproved anahtarı yazılır,
//! hiçbir kayıt silinmez.
use crate::{store, tweaks, util::*};
use serde::Serialize;
use std::path::Path;
use winreg::{enums::*, RegKey, RegValue};

#[derive(Serialize, Clone, Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub command: String,
    pub path: String,
    pub enabled: bool,
}

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN32: &str = "Software\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Run";
const APPROVED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved";

/// Komut satırından exe yolunu ayıkla: tırnaklı, boşluklu ve parametreli biçimler.
pub fn exe_of(cmd: &str) -> String {
    let c = expand(cmd.trim());
    if let Some(r) = c.strip_prefix('"') {
        return r.split('"').next().unwrap_or("").to_string();
    }
    match c.to_lowercase().find(".exe") {
        // to_lowercase bayt uzunluğunu değiştirebilir (İ), bu yüzden sınırı denetle.
        Some(i) if c.is_char_boundary(i + 4) => c[..i + 4].to_string(),
        _ => c,
    }
}

pub fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        match rest[a + 1..].find('%') {
            Some(b) if std::env::var(&rest[a + 1..a + 1 + b]).is_ok_and(|_| b > 0) => {
                out.push_str(&env(&rest[a + 1..a + 1 + b]));
                rest = &rest[a + b + 2..];
            }
            _ => {
                out.push('%');
                rest = &rest[a + 1..];
            }
        }
    }
    out + rest
}

fn approved(hive: &str, sub: &str, name: &str) -> bool {
    // İlk baytın en düşük biti 1 ise kapalıdır (03 = kapalı, 02/06 = açık).
    tweaks::reg_read(hive, &format!("{APPROVED}\\{sub}"), name).and_then(|v| v.bytes.first().copied()).map_or(true, |b| b & 1 == 0)
}

fn folders() -> [(&'static str, String); 2] {
    let tail = "Microsoft\\Windows\\Start Menu\\Programs\\Startup";
    [("HKCU", format!("{}\\{tail}", env("APPDATA"))), ("HKLM", format!("{}\\{tail}", env("ProgramData")))]
}

pub fn list() -> Vec<Item> {
    let mut v = vec![];
    for (hive, path, sub) in [("HKCU", RUN, "Run"), ("HKLM", RUN, "Run"), ("HKLM", RUN32, "Run32")] {
        let root = RegKey::predef(if hive == "HKCU" { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE });
        let Ok(k) = root.open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY) else { continue };
        for (name, val) in k.enum_values().flatten() {
            let command = val.to_string();
            v.push(Item {
                id: format!("{hive}|{sub}|{name}"),
                enabled: approved(hive, sub, &name),
                path: exe_of(&command),
                name,
                command,
            });
        }
    }
    for (hive, dir) in folders() {
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let file = f.file_name().to_string_lossy().to_string();
            if file.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            v.push(Item {
                id: format!("{hive}|StartupFolder|{file}"),
                name: Path::new(&file).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(file.clone()),
                enabled: approved(hive, "StartupFolder", &file),
                command: f.path().to_string_lossy().to_string(),
                path: f.path().to_string_lossy().to_string(),
            });
        }
    }
    v.sort_by_key(|i| (!i.enabled, i.name.to_lowercase()));
    v
}

pub fn set(id: &str, on: bool) -> Res<()> {
    let item = list().into_iter().find(|i| i.id == id).ok_or("Bu başlangıç kaydı artık yok.")?;
    let mut p = id.splitn(3, '|');
    let (hive, sub, name) = (p.next().unwrap(), p.next().unwrap_or(""), p.next().unwrap_or(""));
    let root = RegKey::predef(if hive == "HKCU" { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE });
    let (k, _) = root.create_subkey_with_flags(format!("{APPROVED}\\{sub}"), KEY_WRITE | KEY_WOW64_64KEY).map_err(es)?;
    let mut bytes = vec![0u8; 12];
    bytes[0] = if on { 2 } else { 3 };
    k.set_raw_value(name, &RegValue { bytes: bytes.into(), vtype: REG_BINARY }).map_err(es)?;
    store::log("başlangıç", format!("{} {}", item.name, if on { "başlangıçta açılacak" } else { "başlangıçtan çıkarıldı" }), item.command, None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_commands() {
        assert_eq!(exe_of(r#""C:\Program Files\A b\x.exe" --tray"#), r"C:\Program Files\A b\x.exe");
        assert_eq!(exe_of(r"C:\Program Files\A b\x.EXE /min"), r"C:\Program Files\A b\x.EXE");
        assert_eq!(expand("100% %YOKBOYLE% x"), "100% %YOKBOYLE% x");
        assert!(!expand("%SystemRoot%\\x").contains('%'));
    }
    #[test]
    fn toggle_roundtrip() {
        tweaks::reg_write("HKCU", RUN, "AnkaT", &serde_json::json!("C:\\a.exe")).unwrap();
        let st = || list().into_iter().find(|i| i.name == "AnkaT").unwrap().enabled;
        assert!(st());
        set("HKCU|Run|AnkaT", false).unwrap();
        assert!(!st());
        set("HKCU|Run|AnkaT", true).unwrap();
        assert!(st());
        assert!(set("HKCU|Run|yok", true).is_err());
    }
}
