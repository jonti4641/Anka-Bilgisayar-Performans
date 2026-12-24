# Anka Bilgisayar Performans

Windows 11 için performans, temizlik, güvenlik ve pencere aracı. Rust + Tauri 2, arayüz düz HTML/CSS/JS.

> Uygulama imzasızdır ve yönetici izni ister; SmartScreen veya antivirüs uyarı verebilir. Ayarları değiştirmeden önce uygulama içinden geri yükleme noktası oluştur. FPS artışı garanti edilmez; Anka gerçek değeri ölçer. Kaspersky, VirusTotal, AMD, NVIDIA, Microsoft ve oyun yapımcılarıyla bağlantısı yoktur.

| Sayfa | Ne yapar | Kod |
|---|---|---|
| Sorunlar | Disk, RAM hızı, ekran Hz'i, sürücü, çökme kayıtları | `src-tauri/src/diag.rs` |
| Performans | Geri alınabilir ayarlar. Katalog: `ui/data/tweaks.json` | `tweaks.rs` |
| Oyunlar | Oyun Modu, PresentMon ile FPS ölçümü, kanıtlı ayar, FPS nöbetçisi, Minecraft (Fabric + Sodium) | `game.rs`, `guard.rs`, `mc.rs` |
| Ekran kartı | AMD (ADLX) ve NVIDIA (NVAPI) sürücü ayarları, geri alınabilir | `gpu.rs` |
| Temizlik | Önbellek ve artıklar, büyük dosya önerileri | `clean.rs` |
| Uygulamalar | Edge, Kamera vb. kaldırma, başlangıç programları. Katalog: `ui/data/apps.json` | `apps.rs`, `startup.rs` |
| Güvenlik | Kaspersky (`avp.com`) ve VirusTotal API v3 | `kaspersky.rs`, `vt.rs` |
| Bağlantı | Modem ve internet gecikmesini ayrı ölçer, sorunun hangi tarafta olduğunu söyler | `net.rs` |
| Telefon | Aynı arayüzü ev ağındaki telefona açar, canlı FPS gösterir. Varsayılan kapalı | `remote.rs`, `ui/remote.js` |
| Discord girişi | İsteğe bağlı, yalnızca ad ve resim (OAuth2 + PKCE). `CLIENT_ID` boşken görünmez | `discord.rs` |
| Pencereler | Başlık çubuğunu kırpar, düğmeleri bırakır (pencere stiline dokunmaz) | `frameless.rs` |

## Güncelleme yayınlama

Uygulama açılırken bu deponun Releases sayfasına bakar (`update.rs`). Yeni sürüm için:

1. `src-tauri/tauri.conf.json` ve `src-tauri/Cargo.toml` içindeki sürümü yükselt, derle.
2. `v1.4.0` biçiminde etiketle bir yayın aç; adında `setup` geçen `.exe` ya da `Kurulum` geçen `.zip` dosyasını ekle.

İndirilen dosya, GitHub'ın bildirdiği SHA-256 özetiyle karşılaştırılmadan çalıştırılmaz.

## Windows'ta derleme

[Rust](https://rustup.rs) kurulu olmalı. `src-tauri` klasöründe:

```
cargo install tauri-cli --version "^2" --locked
cargo tauri build --target x86_64-pc-windows-msvc
```

`.cargo/config.toml` Linux'tan çapraz derleme (mingw) içindir.

## Test

- Rust: `cargo test` (Linux'ta Wine ile, Windows'ta doğrudan). Kayıt defterinde yalnızca kendi test anahtarlarını kullanır.
- Büyütülmüş pencere testi Wine'da yalnızca `wine explorer /desktop=shell,1600x1000 <test.exe>` içinde anlamlıdır.
- Sürücü testi: `dev/mock-gpu.cpp` üreticilerin resmî başlıklarıyla derlenir; yolu `ANKA_amdadlx64` ve `ANKA_nvapi64` ile verilir.
- Temalar: `node dev/contrast.js` her temanın okunabilirliğini denetler.
- Arayüz: `node dev/shots.js <klasör>` örnek veriyle bütün sayfaları açar, etkileşimleri dener.

## Güvenlik kararları

- Arayüz arka uca komut ya da silinecek yol gönderemez; silinebilecek klasörler ve değiştirilebilecek ayarlar kodda sabittir.
- Her ayar önce eski değeri `%LOCALAPPDATA%\Anka\backups.json` içine yazar.
- VirusTotal anahtarı DPAPI ile şifrelenir. Dosya yalnızca açık onayla yüklenir.
- Telefon bağlantısı 128 bitlik anahtar ister, yalnızca yerel ağdan ve sabit adresle yanıt verir; izinli komutlar `main.rs` içindeki `remote_call` listesindedir. Trafik şifreli değildir (HTTP).
- Oyunlara ve diğer uygulamalara kod enjekte edilmez.

Üçüncü taraf: Intel PresentMon 2.4.1 (MIT), Newsreader yazı tipi (OFL).

Tema renkleri şu açık kaynak projelerden uyarlandı: Dracula, Nord, Catppuccin, Gruvbox, Tokyo Night, One Dark Pro, Solarized, Rosé Pine, Everforest, Kanagawa, Night Owl, Synthwave '84. "Devre Kartı" ve "Maker Açık" özgündür; Arduino ile bağlantısı yoktur.
