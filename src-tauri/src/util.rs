//! Ortak yardımcılar: gizli süreç çalıştırma, PowerShell, metin çözme, yollar.
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use windows::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub type Res<T> = Result<T, String>;

pub fn es<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// Uygulamanın kendi verisi: %LOCALAPPDATA%\Anka
pub fn data_dir() -> PathBuf {
    let base = std::env::var("ANKA_DATA").unwrap_or_else(|_| format!("{}\\Anka", env("LOCALAPPDATA")));
    let p = PathBuf::from(base);
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// System32 içindeki araçları tam yolla çağır; PATH'e güvenme (yönetici olarak çalışıyoruz).
pub fn sys32(exe: &str) -> PathBuf {
    let root = match env("SystemRoot") {
        s if s.is_empty() => "C:\\Windows".to_string(),
        s => s,
    };
    PathBuf::from(root).join("System32").join(exe)
}

pub fn hidden(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null());
    c
}

/// Konsol araçlarının çıktısı: önce UTF-8, olmazsa sistemin OEM kod sayfası (Türkçe: 857).
pub fn decode(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    unsafe {
        let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
        let n = MultiByteToWideChar(CP_OEMCP, flags, bytes, None);
        let mut buf = vec![0u16; n.max(0) as usize];
        MultiByteToWideChar(CP_OEMCP, flags, bytes, Some(&mut buf));
        String::from_utf16_lossy(&buf)
    }
}

/// Komutu çalıştırır; sıfırdan farklı çıkış kodu hatadır.
pub fn run(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> Res<String> {
    let name = program.as_ref().to_string_lossy().to_string();
    let out = hidden(program).args(args).output().map_err(|e| format!("{name}: {e}"))?;
    let text = decode(&out.stdout);
    if out.status.success() {
        return Ok(text);
    }
    let err = decode(&out.stderr);
    let msg = if err.trim().is_empty() { text } else { err };
    Err(format!("{} (kod {})", msg.trim(), out.status.code().unwrap_or(-1)))
}

pub fn powershell(script: &str) -> Res<String> {
    let exe = sys32("WindowsPowerShell\\v1.0\\powershell.exe");
    let full = format!(
        "$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;{script}"
    );
    run(exe, &["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", &full])
}

/// PowerShell tek tırnaklı metin kaçışı.
pub fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''").replace('\u{2019}', "\u{2019}\u{2019}").replace('\u{2018}', "\u{2018}\u{2018}"))
}

/// Windows'un TLS'i ve sertifika deposu kullanılır (bkz. Cargo.toml).
pub fn tls() -> ureq::tls::TlsConfig {
    use ureq::tls::*;
    TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build()
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// İşletim sisteminin güvenli üretecinden rastgele bayt.
pub fn random_hex(n: usize) -> Res<String> {
    use windows::Win32::Security::Cryptography::*;
    let mut b = vec![0u8; n];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(es)?;
    Ok(hex(&b))
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Dosyayı/klasörü Geri Dönüşüm Kutusu'na taşır (kalıcı silmez).
pub fn recycle(path: &str) -> Res<()> {
    use windows::Win32::UI::Shell::*;
    let mut from = wide(path);
    from.push(0);
    let flags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING;
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows::core::PCWSTR(from.as_ptr()),
        fFlags: flags.0 as u16,
        ..Default::default()
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted.as_bool() {
        return Err(format!("Geri Dönüşüm Kutusu'na taşınamadı (kod {r})"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_roundtrip() {
        assert_eq!(unhex(&hex(&[0, 255, 16])).unwrap(), vec![0, 255, 16]);
        assert!(unhex("abc").is_none());
        assert!(unhex("zz").is_none());
    }
    #[test]
    fn quoting() {
        assert_eq!(ps_quote("a'b"), "'a''b'");
    }
    #[test]
    fn decode_never_panics() {
        assert_eq!(decode("ığüş".as_bytes()), "ığüş");
        let _ = decode(&[0xff, 0xfe, 0x80]);
    }
}
