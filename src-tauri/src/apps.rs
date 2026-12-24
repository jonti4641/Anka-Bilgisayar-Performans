//! Windows ile gelen uygulamaları kaldırma ve geri kurma. Yalnızca katalogdaki paketler kaldırılabilir.
use crate::{store, tweaks, util::*};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Deserialize, Serialize, Clone)]
pub struct App {
    pub id: String,
    pub title: String,
    pub what: String,
    pub advice: String,
    pub store: String,
    pub warn: String,
}
pub static CATALOG: Lazy<Vec<App>> = Lazy::new(|| serde_json::from_str(include_str!("../../ui/data/apps.json")).expect("apps.json"));

fn edge_setup() -> Option<PathBuf> {
    let base = PathBuf::from(env("ProgramFiles(x86)")).join("Microsoft\\Edge\\Application");
    std::fs::read_dir(base).ok()?.flatten().map(|e| e.path().join("Installer\\setup.exe")).filter(|p| p.exists()).max()
}

fn onedrive() -> Option<PathBuf> {
    [sys32("OneDriveSetup.exe"), PathBuf::from(env("SystemRoot")).join("SysWOW64\\OneDriveSetup.exe")].into_iter().find(|p| p.exists())
}

/// Masaüstü/Belgeler OneDrive'a taşınmış mı? Öyleyse kaldırmak dosyaları kaybolmuş gibi gösterir.
fn onedrive_holds_files() -> bool {
    let k = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\User Shell Folders";
    ["Desktop", "Personal", "My Pictures"].iter().any(|n| tweaks::reg_value("HKCU", k, n).as_str().is_some_and(|p| p.contains("OneDrive")))
}

fn onedrive_present() -> bool {
    tweaks::reg_value("HKCU", "Software\\Microsoft\\OneDrive", "OneDriveTrigger")
        .as_str()
        .is_some_and(|p| PathBuf::from(startup_path(p)).exists())
}
fn startup_path(p: &str) -> String {
    crate::startup::exe_of(p)
}

pub fn list() -> Res<Value> {
    let out = powershell("@(Get-AppxPackage -AllUsers | Where-Object { @($_.PackageUserInformation | Where-Object { \"$($_.InstallState)\" -eq 'Installed' }).Count -gt 0 } | Select-Object -ExpandProperty Name -Unique) -join \"`n\"")?;
    let have: HashSet<&str> = out.lines().map(str::trim).collect();
    let mut v: Vec<Value> = CATALOG
        .iter()
        .map(|a| {
            let mut j = serde_json::to_value(a).unwrap();
            j["installed"] = json!(have.contains(a.id.as_str()));
            j
        })
        .collect();
    v.insert(0, json!({"id": "onedrive", "title": "OneDrive", "what": "Bulut yedekleme. Windows ile açılır, arka planda eşitleme yapar.", "advice": "sana kalmış", "store": "",
        "warn": if onedrive_holds_files() { "Masaüstün ya da Belgelerin şu an OneDrive içinde. Önce OneDrive ayarlarından yedeklemeyi durdurman gerekir." } else { "Yalnızca bulutta duran dosyalara onedrive.com'dan ulaşırsın." },
        "installed": onedrive_present()}));
    v.insert(0, json!({"id": "edge", "title": "Microsoft Edge", "what": "Windows'un kaldırmana izin vermediği tarayıcı. Diğer uygulamaların kullandığı WebView2 yerinde kalır.", "advice": "sana kalmış", "store": "",
        "warn": "Resmî olmayan bir yöntemdir; Windows güncellemesi Edge'i geri getirebilir. Önce başka bir tarayıcı kurulu olsun. Emin değilsen Performans sayfasındaki 'Edge'i sustur' yeterlidir.",
        "installed": edge_setup().is_some()}));
    Ok(json!(v))
}

fn title(id: &str) -> Res<String> {
    match id {
        "edge" => Ok("Microsoft Edge".into()),
        "onedrive" => Ok("OneDrive".into()),
        _ => CATALOG.iter().find(|a| a.id == id).map(|a| a.title.clone()).ok_or_else(|| "Bu uygulama listede yok.".into()),
    }
}

pub fn remove(id: &str) -> Res<()> {
    let t = title(id)?;
    match id {
        "edge" => {
            let setup = edge_setup().ok_or("Edge zaten kurulu değil.")?;
            // Eski Edge klasöründe boş bir dosya olması, resmî kaldırıcının çalışmasına izin veriyor (winutil yöntemi).
            let dir = PathBuf::from(env("SystemRoot")).join("SystemApps\\Microsoft.MicrosoftEdge_8wekyb3d8bbwe");
            std::fs::create_dir_all(&dir).map_err(es)?;
            let stub = dir.join("MicrosoftEdge.exe");
            if !stub.exists() {
                std::fs::write(&stub, b"").map_err(es)?;
            }
            let r = run(&setup, &["--uninstall", "--system-level", "--force-uninstall"]);
            let exe = PathBuf::from(env("ProgramFiles(x86)")).join("Microsoft\\Edge\\Application\\msedge.exe");
            if exe.exists() {
                return Err(format!("Windows, Edge'in kaldırılmasına izin vermedi. 'Edge'i sustur' ayarını kullanabilirsin. {}", r.err().unwrap_or_default()));
            }
        }
        "onedrive" => {
            if onedrive_holds_files() {
                return Err("Masaüstün ya da Belgelerin OneDrive içinde duruyor. Önce OneDrive ayarları > Yedekleme bölümünden durdur, dosyalar geri taşınsın.".into());
            }
            let s = onedrive().ok_or("OneDrive kaldırıcısı bulunamadı.")?;
            run(s, &["/uninstall"])?;
        }
        _ => {
            let q = ps_quote(id);
            powershell(&format!(
                "$ErrorActionPreference='Stop'; Get-AppxPackage -AllUsers -Name {q} | Remove-AppxPackage -AllUsers; \
                 Get-AppxProvisionedPackage -Online | Where-Object DisplayName -eq {q} | Remove-AppxProvisionedPackage -Online | Out-Null"
            ))?;
        }
    }
    store::log("uygulama", format!("{t} kaldırıldı"), id, None);
    Ok(())
}

pub fn restore(id: &str) -> Res<String> {
    let t = title(id)?;
    let winget = PathBuf::from(env("LOCALAPPDATA")).join("Microsoft\\WindowsApps\\winget.exe");
    let common = ["--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity", "--silent"];
    let (pid, src) = match id {
        "edge" => ("Microsoft.Edge", "winget"),
        "onedrive" => ("Microsoft.OneDrive", "winget"),
        _ => (CATALOG.iter().find(|a| a.id == id).map(|a| a.store.as_str()).unwrap_or(""), "msstore"),
    };
    if pid.is_empty() {
        return Err(format!("{t} artık Microsoft Store'da sunulmuyor."));
    }
    let mut args = vec!["install", "--exact", "--id", pid, "--source", src];
    args.extend(common);
    match run(winget, &args) {
        Ok(_) => {
            store::log("uygulama", format!("{t} geri kuruldu"), "", None);
            Ok("Geri kuruldu.".into())
        }
        Err(e) if src == "msstore" => {
            open(&format!("ms-windows-store://pdp/?ProductId={pid}"))?;
            Ok(format!("Otomatik kurulamadı, Microsoft Store sayfasını açtım. ({})", e.lines().last().unwrap_or("")))
        }
        Err(e) => Err(e),
    }
}

/// Yalnızca kodda sabit olan adresler ve ms-settings bağlantıları için.
pub fn open(target: &str) -> Res<()> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let t = wide(target);
    let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), PCWSTR(t.as_ptr()), None, None, SW_SHOWNORMAL) };
    if r.0 as usize > 32 { Ok(()) } else { Err(format!("Açılamadı: {target}")) }
}

pub fn restore_point() -> Res<()> {
    powershell(
        "$ErrorActionPreference='Stop'; $d=$env:SystemDrive+'\\'; Enable-ComputerRestore -Drive $d; \
         $k='HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SystemRestore'; \
         $o=(Get-ItemProperty $k -Name SystemRestorePointCreationFrequency -ErrorAction SilentlyContinue).SystemRestorePointCreationFrequency; \
         Set-ItemProperty $k SystemRestorePointCreationFrequency 0 -Type DWord; \
         try { Checkpoint-Computer -Description 'Anka' -RestorePointType MODIFY_SETTINGS } finally { \
           if ($null -eq $o) { Remove-ItemProperty $k SystemRestorePointCreationFrequency } else { Set-ItemProperty $k SystemRestorePointCreationFrequency $o -Type DWord } }",
    )?;
    store::log("yedek", "Sistem geri yükleme noktası oluşturuldu", "Windows'ta 'Geri yükleme noktası oluştur' aramasından dönebilirsin.", None);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_protects_essentials() {
        for a in CATALOG.iter() {
            for bad in ["WindowsStore", "DesktopAppInstaller", "XboxIdentityProvider", "GamingServices", "VCLibs", "WebView", "SecHealthUI"] {
                assert!(!a.id.contains(bad), "{}", a.id);
            }
            assert!(!a.id.contains('*') && !a.id.contains('?'));
        }
        assert!(remove("Microsoft.WindowsStore").is_err());
    }
}
