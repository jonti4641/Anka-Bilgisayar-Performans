//! Bütünleşik pencere: klasik Windows başlık çubuğunu (simge + yazı + boş şerit) kaldırır, yerine sağ üste
//! yalnızca küçült / büyüt / kapat düğmelerini koyar. Kendi tasarımlı çubuğu olan uygulamalara dokunmaz.
//!
//! Pencerenin stiline dokunulmaz: Roblox gibi uygulamalar çubuğu kendileri çizer ve stil değişince de çizmeye devam
//! eder; üstelik çerçevesi alınan pencere büyütülünce görev çubuğunu kapatır. Bunun yerine pencere kırpılır:
//! büyütülmüşse çubuk ekranın üstünden dışarı kaydırılır, değilse pencere bölgesiyle kesilir. Uygulamaya kod yüklenmez,
//! düğmeler bize ait ayrı bir pencerede çizilir. Kapatınca ya da Anka'dan çıkınca özgün hâl geri konur.
use crate::store;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;
use windows::core::{w, BOOL, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const MSG_REFRESH: u32 = WM_APP + 1;
const MSG_QUIT: u32 = WM_APP + 2;
/// windows kasasında "Controls" altında durduğu için burada tanımlı.
const WM_MOUSELEAVE: u32 = 0x02A3;

/// Hiçbir koşulda dokunulmayanlar: sistem, güvenlik yazılımı ve hile korumalı rekabetçi oyunlar.
const NEVER: &[&str] = &[
    "anka.exe", "explorer.exe", "applicationframehost.exe", "systemsettings.exe", "taskmgr.exe", "mmc.exe", "consent.exe",
    "lockapp.exe", "searchhost.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "textinputhost.exe",
    "avp.exe", "avpui.exe", "ksde.exe", "ksdeui.exe",
    "valorant.exe", "valorant-win64-shipping.exe", "riotclientservices.exe", "vgtray.exe", "faceitclient.exe", "faceitservice.exe",
    "cs2.exe", "fortniteclient-win64-shipping.exe", "easyanticheat_eos.exe", "beservice.exe", "league of legends.exe", "r5apex.exe",
];

// ---------- Çizim (saf, piksel dizisi üretir) ----------

pub const GRIP: i32 = 22;
pub const BTN: i32 = 36;
pub const BAR_W: i32 = GRIP + 3 * BTN;
pub const BAR_H: i32 = 24;
pub const CORNER: i32 = 18;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone { None, Grip, Min, Max, Close }

pub fn zone_at(x: i32, s: f32) -> Zone {
    let x = (x as f32 / s) as i32;
    match x {
        _ if x < 0 => Zone::None,
        _ if x < GRIP => Zone::Grip,
        _ if x < GRIP + BTN => Zone::Min,
        _ if x < GRIP + 2 * BTN => Zone::Max,
        _ => Zone::Close,
    }
}

fn seg(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    (px - a.0 - t * dx).hypot(py - a.1 - t * dy)
}

/// Ön çarpımlı BGRA. Kenarlar uzaklık fonksiyonuyla yumuşatılır, her ölçekte keskin kalır.
pub fn draw_bar(s: f32, hover: Zone, active: bool, zoomed: bool) -> (i32, i32, Vec<u32>) {
    let (w, h) = ((BAR_W as f32 * s).round() as i32, (BAR_H as f32 * s).round() as i32);
    let mut px = vec![0u32; (w * h) as usize];
    let cov = |d: f32| (0.5 - d * s).clamp(0.0, 1.0);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            // Yalnızca sol alt köşesi yuvarlak zemin: uygulamanın köşesine oturur.
            let r = 10.0;
            let bh = BAR_H as f32;
            let shape = if fx < r && fy > bh - r { cov((fx - r).hypot(fy - (bh - r)) - r) } else { 1.0 };
            let z = zone_at(x, s);
            let (mut c, mut a) = ([24.0f32, 22.0, 26.0], if active { 0.72 } else { 0.42 });
            if z == hover && z != Zone::None && z != Zone::Grip {
                (c, a) = if z == Zone::Close { ([224.0, 58.0, 46.0], 1.0) } else { ([92.0, 86.0, 98.0], 0.95) };
            }
            let cy = bh / 2.0;
            let mid = |i: i32| (GRIP + BTN * i) as f32 + BTN as f32 / 2.0;
            let g = match z {
                Zone::Grip => {
                    let mut d = f32::MAX;
                    for gx in [9.0, 14.0] {
                        for gy in [cy - 5.0, cy, cy + 5.0] {
                            d = d.min((fx - gx).hypot(fy - gy) - 1.1);
                        }
                    }
                    cov(d) * 0.7
                }
                Zone::Min => cov(seg(fx, fy, (mid(0) - 4.5, cy), (mid(0) + 4.5, cy)) - 0.6),
                Zone::Max => {
                    let sq = |cx: f32, cy: f32, e: f32| {
                        let q = ((fx - cx).abs() - e).max((fy - cy).abs() - e);
                        cov(q.abs() - 0.55)
                    };
                    let m = mid(1);
                    if zoomed {
                        let back = if fx < m + 2.2 && fy > cy - 2.2 { 0.0 } else { sq(m + 1.3, cy - 1.3, 3.5) };
                        sq(m - 1.3, cy + 1.3, 3.5).max(back)
                    } else {
                        sq(m, cy, 4.5)
                    }
                }
                Zone::Close => {
                    let m = mid(2);
                    let d = seg(fx, fy, (m - 4.5, cy - 4.5), (m + 4.5, cy + 4.5)).min(seg(fx, fy, (m + 4.5, cy - 4.5), (m - 4.5, cy + 4.5)));
                    cov(d - 0.6)
                }
                Zone::None => 0.0,
            };
            px[(y * w + x) as usize] = blend(c, a * shape, g * shape * if active { 1.0 } else { 0.85 });
        }
    }
    (w, h, px)
}

pub fn draw_corner(s: f32, hover: bool) -> (i32, i32, Vec<u32>) {
    let n = (CORNER as f32 * s).round() as i32;
    let mut px = vec![0u32; (n * n) as usize];
    let e = CORNER as f32;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let d = [7.0f32, 11.0].iter().map(|k| seg(fx, fy, (e - 2.0, e - k), (e - k, e - 2.0))).fold(f32::MAX, f32::min);
            let g = (0.5 - (d - 0.6) * s).clamp(0.0, 1.0);
            // Saydam pikseller fareyi geçirir; tutamaç üçgeninin içi 1/255 opak kalsın ki yakalanabilsin.
            let inside = fx + fy > e;
            let base = if inside { if hover { 0.35 } else { 0.01 } } else { 0.0 };
            px[(y * n + x) as usize] = blend([24.0, 22.0, 26.0], base, g * if hover { 1.0 } else { 0.55 });
        }
    }
    (n, n, px)
}

fn blend(c: [f32; 3], a: f32, glyph: f32) -> u32 {
    let out = glyph + a * (1.0 - glyph);
    let ch = |v: f32| ((255.0 * glyph + v * a * (1.0 - glyph)).round() as u32).min(255);
    (((out * 255.0).round() as u32) << 24) | (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}

// ---------- Pencere inceleme ----------

unsafe fn style(h: HWND) -> u32 {
    GetWindowLongPtrW(h, GWL_STYLE) as u32
}

unsafe fn text(h: HWND) -> String {
    let mut b = [0u16; 256];
    let n = GetWindowTextW(h, &mut b);
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

unsafe fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = GetClassNameW(h, &mut b);
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

pub fn exe_path(pid: u32) -> String {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        if ok { String::from_utf16_lossy(&b[..n as usize]) } else { String::new() }
    }
}

unsafe fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    GetWindowThreadProcessId(h, Some(&mut pid));
    pid
}

fn exe_name(pid: u32) -> String {
    exe_path(pid).rsplit('\\').next().unwrap_or("").to_string()
}

unsafe fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as *mut _, 4).is_ok() && v != 0
}

/// Uygulamanın kendi çubuğu varsa içerik alanı pencerenin en üstünden başlar.
/// Klasik çubukta ise içerik, çubuk yüksekliği kadar aşağıdadır.
pub fn has_classic_bar(style: u32, client_offset: i32, caption_h: i32) -> bool {
    style & WS_CAPTION.0 == WS_CAPTION.0 && client_offset * 10 >= caption_h * 7
}

/// Çubuğunu içerik alanının içine çizdiği bilinen uygulamalar ve çubuğun yüksekliği (%100 ölçekte piksel).
const DRAWS_OWN: &[(&str, i32)] = &[("robloxplayerbeta.exe", 30)];

/// Otomatik bulunana ek olarak üstten kesilecek pay. Kullanıcının uygulamaya özel ince ayarı buna eklenir.
fn extra_trim(exe: &str, classic: bool, cfg: &store::Frameless) -> i32 {
    let auto = match DRAWS_OWN.iter().find(|x| x.0 == exe) {
        _ if classic => 0,
        Some(x) => x.1,
        None => 30,
    };
    auto + cfg.trim.get(exe).copied().unwrap_or(0)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State { Managed, Eligible, OwnBar, Blocked, UserOff, Ignore }

unsafe fn classic_bar(h: HWND) -> bool {
    let (mut wr, mut pt) = (RECT::default(), POINT::default());
    if GetWindowRect(h, &mut wr).is_err() || !ClientToScreen(h, &mut pt).as_bool() {
        return false;
    }
    has_classic_bar(style(h), pt.y - wr.top, GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(h).max(96)))
}

unsafe fn inspect(h: HWND, exe: &str, cfg: &store::Frameless) -> State {
    let st = style(h);
    if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h) || IsHungAppWindow(h).as_bool() {
        return State::Ignore;
    }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
    if st & WS_CHILD.0 != 0 || ex & WS_EX_TOOLWINDOW.0 != 0 || owned || exe.is_empty() {
        return State::Ignore;
    }
    let cls = class(h);
    // İletişim kutuları ve küçültülemeyen pencereler ana pencere değildir.
    if cls == "#32770" || cls == "Progman" || cls == "WorkerW" || GetWindowTextLengthW(h) == 0 {
        return State::Ignore;
    }
    let low = exe.to_lowercase();
    if NEVER.contains(&low.as_str()) || cls == "ConsoleWindowClass" {
        return State::Blocked;
    }
    if st & WS_MINIMIZEBOX.0 == 0 {
        return State::Ignore;
    }
    let rule = cfg.rules.get(&low).map(String::as_str);
    if !classic_bar(h) && rule != Some("always") && !DRAWS_OWN.iter().any(|x| x.0 == low) {
        return State::OwnBar;
    }
    match rule {
        Some("never") => State::UserOff,
        Some("always") => State::Eligible,
        _ if cfg.scope == "all" => State::Eligible,
        _ => State::UserOff,
    }
}

fn top_windows() -> Vec<HWND> {
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

/// Süreç adı verilen metni içeren başlıklı görünür bir pencereye sahip mi? (Minecraft'ı diğer Java programlarından ayırmak için)
pub fn has_window(pid: u32, title: &str) -> bool {
    unsafe { top_windows().into_iter().any(|h| pid_of(h) == pid && IsWindowVisible(h).as_bool() && text(h).contains(title)) }
}

// ---------- Yönetici iş parçacığı ----------

struct Managed {
    soft: bool,
    bar: HWND,
    corner: HWND,
    hook: HWINEVENTHOOK,
    classic: bool,
    /// Yönetmeye başladığımızda Windows çerçevesi var mıydı? Yoksa çerçevesizlik "tam ekran" sayılmaz.
    framed: bool,
    /// Büyütülünce çubuğunu ekrana sabitleyen uygulama: kaydırmak işe yaramaz, çalışma alanını normal pencereyle doldururuz.
    clamps: bool,
    /// Büyütülmüş gibi gösterilen pencerenin dönülecek normal yeri.
    filled: Option<RECT>,
    /// Üstten kesilecek ek pay (%100 ölçekte piksel).
    extra: i32,
    /// Büyütülmüş pencerenin biz kaydırmadan önceki yeri.
    natural: Option<RECT>,
    /// Son uygulanan kırpma bölgesi (pencereye göre).
    crop: Option<RECT>,
    asked: Option<Instant>,
    fights: Vec<Instant>,
    /// Düğmelerin oturduğu görünür alan (ekrana göre).
    anchor: RECT,
}

#[derive(Default)]
struct Ui {
    managed: HashMap<isize, Managed>,
    /// Kendini ısrarla geri taşıyan pencereler: kavga etmek yerine rahat bırak.
    gave_up: HashMap<isize, Instant>,
    /// düğme penceresi -> hedef pencere
    owner: HashMap<isize, isize>,
    hover: Option<(isize, Zone)>,
    drag: Option<Drag>,
    /// "Üste gidince çıksın" kipi ve o an düğmeleri görünen pencere.
    reveal: bool,
    shown: Option<isize>,
}

#[derive(Clone, Copy)]
struct Drag { target: isize, start: POINT, rect: RECT, resize: bool, moved: bool }

thread_local!(static UI: RefCell<Ui> = RefCell::new(Ui::default()));
static THREAD: AtomicU32 = AtomicU32::new(0);
static MANAGED: parking_lot::Mutex<(Vec<isize>, Vec<isize>)> = parking_lot::Mutex::new((vec![], vec![]));

/// Son olaylar; yalnızca kullanıcı "tanı bilgisi" isterse görünür.
static NOTES: parking_lot::Mutex<Vec<String>> = parking_lot::Mutex::new(vec![]);
fn note(s: String) {
    let mut n = NOTES.lock();
    if n.last() != Some(&s) {
        n.push(s);
    }
    let extra = n.len().saturating_sub(30);
    n.drain(..extra);
}

/// Sorun bildirimi için: pencere ölçüleri ve kararlar. Pencere başlıkları kişisel bilgi içerebileceğinden yazılmaz.
pub fn report() -> String {
    let cfg = store::settings().frameless;
    let (man, gave) = MANAGED.lock().clone();
    let r = |r: RECT| format!("{},{} {}x{}", r.left, r.top, r.right - r.left, r.bottom - r.top);
    let mut out = vec![format!("Anka {} | açık={} kapsam={} yöntem={} iş parçacığı={}", env!("CARGO_PKG_VERSION"), cfg.enabled, cfg.scope, cfg.style, THREAD.load(Ordering::SeqCst) != 0)];
    for d in crate::diag::displays() {
        out.push(format!("ekran {}x{} @{},{} {} Hz ana={}", d["w"], d["h"], d["x"], d["y"], d["hz"], d["primary"]));
    }
    for h in top_windows() {
        unsafe {
            if !IsWindowVisible(h).as_bool() || cloaked(h) {
                continue;
            }
            let exe = exe_name(pid_of(h));
            let key = h.0 as isize;
            let st = if man.contains(&key) { State::Managed } else { inspect(h, &exe, &cfg) };
            if st == State::Ignore {
                continue;
            }
            let mut wr = RECT::default();
            let _ = GetWindowRect(h, &mut wr);
            out.push(format!("{exe} [{}] {st:?}{} stil={:08x} ek={:08x} pencere=({}) içerik=({}) alan=({}) büyük={} dpi={} kural={:?} kesme={:?}", class(h), if gave.contains(&key) { " BIRAKILDI" } else { "" },
                style(h), GetWindowLongPtrW(h, GWL_EXSTYLE) as u32, r(wr), r(client_rect(h)), r(work_area(h).0), IsZoomed(h).as_bool(), GetDpiForWindow(h), cfg.rules.get(&exe.to_lowercase()), cfg.trim.get(&exe.to_lowercase())));
        }
    }
    out.extend(NOTES.lock().iter().map(|n| format!("olay: {n}")));
    out.join("\n")
}

/// Sürecin en büyük penceresinin bulunduğu ekranın aygıt adı.
pub fn screen_of(pid: u32) -> Option<String> {
    unsafe {
        let area = |h: &HWND| { let mut r = RECT::default(); let _ = GetWindowRect(*h, &mut r); (r.right - r.left) as i64 * (r.bottom - r.top) as i64 };
        let h = top_windows().into_iter().filter(|h| pid_of(*h) == pid && IsWindowVisible(*h).as_bool()).max_by_key(area)?;
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi as *mut _ as *mut MONITORINFO).as_bool() {
            return None;
        }
        let n = mi.szDevice.iter().position(|c| *c == 0).unwrap_or(32);
        Some(String::from_utf16_lossy(&mi.szDevice[..n]))
    }
}

fn hw(v: isize) -> HWND {
    HWND(v as *mut _)
}

fn publish() {
    UI.with_borrow(|u| *MANAGED.lock() = (u.managed.keys().copied().collect(), u.gave_up.keys().copied().collect()));
}

unsafe fn work_area(h: HWND) -> (RECT, RECT) {
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
    (mi.rcWork, mi.rcMonitor)
}

/// SWP_NOSENDCHANGING: Windows, kaydırılmış pencereyi "en büyük pencere boyu"na kısaltmasın.
unsafe fn place(h: HWND, r: RECT) {
    let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS);
}

unsafe fn set_crop(h: HWND, r: Option<RECT>) {
    let rgn = r.map(|r| CreateRectRgn(r.left, r.top, r.right, r.bottom));
    if SetWindowRgn(h, rgn, true) == 0 {
        if let Some(g) = rgn {
            let _ = DeleteObject(g.into()); // başarılı olursa bölge Windows'undur
        }
    }
}

/// Pencerenin içeriğe göre payları (sol, üst, sağ, alt): üstteki pay kesilecek çubuktur.
pub fn insets(wr: RECT, client: RECT, extra: i32) -> RECT {
    RECT { left: client.left - wr.left, top: client.top + extra - wr.top, right: wr.right - client.right, bottom: wr.bottom - client.bottom }
}
/// İçeriği `area`ya tam oturtmak için pencerenin olması gereken yer.
pub fn outer(area: RECT, i: RECT) -> RECT {
    RECT { left: area.left - i.left, top: area.top - i.top, right: area.right + i.right, bottom: area.bottom + i.bottom }
}
fn inner(w: RECT, i: RECT) -> RECT {
    RECT { left: w.left + i.left, top: w.top + i.top, right: w.right - i.right, bottom: w.bottom - i.bottom }
}
fn far(a: RECT, b: RECT) -> bool {
    [a.left - b.left, a.top - b.top, a.right - b.right, a.bottom - b.bottom].iter().any(|d| d.abs() > 1)
}

unsafe fn client_rect(h: HWND) -> RECT {
    let (mut c, mut p) = (RECT::default(), POINT::default());
    let _ = GetClientRect(h, &mut c);
    let _ = ClientToScreen(h, &mut p);
    RECT { left: p.x, top: p.y, right: p.x + c.right, bottom: p.y + c.bottom }
}

unsafe fn soft_color(h: HWND) {
    // İçeriğin en üst satırındaki rengi al, çubuğu ve yazıyı aynı renge boya.
    if GetForegroundWindow() != h {
        return;
    }
    let (mut c, mut p) = (RECT::default(), POINT::default());
    let _ = GetClientRect(h, &mut c);
    let _ = ClientToScreen(h, &mut p);
    let dc = GetDC(None);
    let col = GetPixel(dc, p.x + c.right / 2, p.y + 2);
    ReleaseDC(None, dc);
    if col.0 == u32::MAX {
        return;
    }
    for a in [DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_BORDER_COLOR] {
        let _ = DwmSetWindowAttribute(h, a, &col.0 as *const _ as *const _, 4);
    }
}

unsafe fn overlay(kind_corner: bool) -> HWND {
    let inst = GetModuleHandleW(None).unwrap_or_default();
    CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        w!("AnkaOverlay"),
        if kind_corner { w!("corner") } else { w!("bar") },
        WS_POPUP, 0, 0, 1, 1, None, None, Some(inst.into()), None,
    )
    .unwrap_or_default()
}

unsafe fn manage(h: HWND, soft: bool, exe: &str, cfg: &store::Frameless) {
    let classic = classic_bar(h);
    let extra = extra_trim(exe, classic, cfg);
    let (mut bar, mut corner) = (HWND::default(), HWND::default());
    if soft {
        soft_color(h);
    } else {
        bar = overlay(false);
        if style(h) & WS_THICKFRAME.0 != 0 {
            corner = overlay(true);
        }
    }
    let hook = SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE, None, Some(on_event), pid_of(h), GetWindowThreadProcessId(h, None), WINEVENT_OUTOFCONTEXT);
    UI.with_borrow_mut(|u| {
        for o in [bar, corner] {
            if !o.is_invalid() {
                u.owner.insert(o.0 as isize, h.0 as isize);
            }
        }
        u.managed.insert(h.0 as isize, Managed { soft, bar, corner, hook, classic, framed: style(h) & WS_CAPTION.0 == WS_CAPTION.0, clamps: false, filled: None, extra, natural: None, crop: None, asked: None, fights: vec![], anchor: RECT::default() });
    });
    sync(h);
}

unsafe fn unmanage(h: HWND) {
    let Some(m) = UI.with_borrow_mut(|u| {
        let m = u.managed.remove(&(h.0 as isize))?;
        u.owner.remove(&(m.bar.0 as isize));
        u.owner.remove(&(m.corner.0 as isize));
        Some(m)
    }) else { return };
    let _ = UnhookWinEvent(m.hook);
    for o in [m.bar, m.corner] {
        if !o.is_invalid() {
            let _ = DestroyWindow(o);
        }
    }
    if !IsWindow(Some(h)).as_bool() {
        return;
    }
    if m.soft {
        let def = 0xFFFF_FFFFu32; // DWMWA_COLOR_DEFAULT
        for a in [DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_BORDER_COLOR] {
            let _ = DwmSetWindowAttribute(h, a, &def as *const _ as *const _, 4);
        }
        return;
    }
    if m.crop.is_some() {
        set_crop(h, None);
    }
    if let Some(back) = m.filled {
        place(h, back);
        let _ = ShowWindowAsync(h, SW_MAXIMIZE);
    } else if let Some(r) = m.natural.filter(|_| IsZoomed(h).as_bool()) {
        place(h, r);
    }
}

unsafe fn paint(o: HWND, x: i32, y: i32, (w, h, px): (i32, i32, Vec<u32>)) {
    let screen = GetDC(None);
    let dc = CreateCompatibleDC(Some(screen));
    let bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    if let Ok(bmp) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
        let old = SelectObject(dc, bmp.into());
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let _ = UpdateLayeredWindow(o, Some(screen), Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: h }), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteObject(bmp.into());
    }
    let _ = DeleteDC(dc);
    ReleaseDC(None, screen);
}

unsafe fn scale(h: HWND) -> f32 {
    GetDpiForWindow(h).max(96) as f32 / 96.0
}

/// Pencereyi kırp, düğmeleri üstüne ve doğru katmana yerleştir.
unsafe fn sync(h: HWND) {
    sync_at(h, None)
}

/// `at`: sürüklerken pencerenin gideceği yer. Taşıma isteği eşzamansız olduğu için gerçek konum bir adım geriden gelir;
/// düğmeler doğrudan hedef konuma çizilir.
unsafe fn sync_at(h: HWND, at: Option<RECT>) {
    let key = h.0 as isize;
    let Some((bar, corner, soft, extra, crop, framed, clamps, filled)) =
        UI.with_borrow(|u| u.managed.get(&key).map(|m| (m.bar, m.corner, m.soft, m.extra, m.crop, m.framed, m.clamps, m.filled)))
    else { return };
    if !IsWindow(Some(h)).as_bool() {
        return unmanage(h);
    }
    if soft {
        return;
    }
    let put = |f: &dyn Fn(&mut Managed)| UI.with_borrow_mut(|u| u.managed.get_mut(&key).map(f));
    let hide = |o: HWND| {
        let _ = ShowWindow(o, SW_HIDE);
    };
    let real_zoom = IsZoomed(h).as_bool();
    let (work, mon) = work_area(h);
    let c = client_rect(h);
    if real_zoom && clamps {
        // Win+Yukarı gibi yollarla gerçekten büyütüldü: yine doldurulmuş normal pencereye çevir.
        fill(h);
        return;
    }
    let zoomed = real_zoom || filled.is_some();
    // Oyun tam ekrana geçti: kırpma ve düğmeler çekilsin.
    let full = at.is_none() && ((framed && style(h) & WS_CAPTION.0 != WS_CAPTION.0) || (!zoomed && c.left <= mon.left && c.top <= mon.top && c.right >= mon.right && c.bottom >= mon.bottom));
    if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked(h) || full {
        hide(bar);
        hide(corner);
        if full && crop.is_some() {
            set_crop(h, None);
            put(&|m| m.crop = None);
        }
        return;
    }
    if IsHungAppWindow(h).as_bool() {
        return;
    }
    let mut wr = RECT::default();
    let _ = GetWindowRect(h, &mut wr);
    let ins = insets(wr, c, (extra as f32 * scale(h)).round() as i32);
    let r = if zoomed {
        if filled.is_some() {
            // Normal pencere: çubuk bölgeyle kesilir, içerik yine çalışma alanını doldurur.
            let cut = inner(RECT { left: 0, top: 0, right: wr.right - wr.left, bottom: wr.bottom - wr.top }, ins);
            if crop != Some(cut) {
                set_crop(h, Some(cut));
                put(&|m| m.crop = Some(cut));
            }
        } else if crop.is_some() {
            set_crop(h, None);
            put(&|m| m.crop = None);
        }
        // İçerik çalışma alanını doldurur (görev çubuğu açıkta kalır), çubuk ekranın dışında kalır.
        let want = outer(work, ins);
        let recent = UI.with_borrow(|u| u.managed.get(&key).and_then(|m| m.asked).is_some_and(|t| t.elapsed().as_millis() < 300));
        if far(wr, want) && !recent {
            put(&|m| {
                m.natural.get_or_insert(wr);
                m.asked = Some(Instant::now());
                m.fights.retain(|t| t.elapsed().as_secs() < 10);
                m.fights.push(Instant::now());
            });
            let tries = UI.with_borrow(|u| u.managed.get(&key).map_or(0, |m| m.fights.len()));
            if real_zoom && tries > 2 {
                note(format!("{} kaydırmaya direndi, doldurma yöntemine geçildi", exe_name(pid_of(h))));
                put(&|m| {
                    m.clamps = true;
                    m.natural = None;
                    m.fights.clear();
                });
                fill(h);
                return;
            }
            if tries > 6 {
                note(format!("{} direniyor: istenen {want:?}, olan {wr:?}", exe_name(pid_of(h))));
                unmanage(h);
                UI.with_borrow_mut(|u| u.gave_up.insert(key, Instant::now()));
                return publish();
            }
            place(h, want);
        }
        work
    } else {
        let w = at.unwrap_or(wr);
        let cut = inner(RECT { left: 0, top: 0, right: w.right - w.left, bottom: w.bottom - w.top }, ins);
        if crop != Some(cut) {
            set_crop(h, Some(cut));
        }
        put(&|m| {
            m.natural = None;
            m.crop = Some(cut);
        });
        inner(w, ins)
    };
    put(&|m| m.anchor = r);
    let s = scale(h);
    let hover = UI.with_borrow(|u| u.hover);
    let hz = |o: HWND| hover.filter(|x| x.0 == o.0 as isize).map_or(Zone::None, |x| x.1);
    let active = GetForegroundWindow() == h || hz(bar) != Zone::None;
    let hidden = UI.with_borrow(|u| u.reveal && u.shown != Some(key) && u.drag.is_none());
    if hidden {
        hide(bar);
    } else {
        let bmp = draw_bar(s, hz(bar), active, zoomed);
        paint(bar, r.right - bmp.0, r.top, bmp);
    }
    if !corner.is_invalid() {
        if zoomed {
            let _ = ShowWindow(corner, SW_HIDE);
        } else {
            let bmp = draw_corner(s, hz(corner) != Zone::None);
            paint(corner, r.right - bmp.0, r.bottom - bmp.1, bmp);
        }
    }
    // Hedefin hemen üstü: başka pencereler düğmeleri de örtsün.
    let top = |x: HWND| GetWindowLongPtrW(x, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
    let fl = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    for o in [bar, corner] {
        if o.is_invalid() || (o == corner && zoomed) || (o == bar && hidden) {
            continue;
        }
        let prev = GetWindow(h, GW_HWNDPREV).unwrap_or_default();
        if prev == o {
            let _ = ShowWindow(o, SW_SHOWNOACTIVATE);
            continue;
        }
        let after = if prev.is_invalid() || (top(prev) && !top(h)) { if top(h) { HWND_TOPMOST } else { HWND_TOP } } else { prev };
        let _ = SetWindowPos(o, Some(after), 0, 0, 0, 0, fl);
        if top(o) && !top(h) {
            let _ = SetWindowPos(o, Some(HWND_NOTOPMOST), 0, 0, 0, 0, fl);
        }
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if h.is_invalid() || (ev != EVENT_SYSTEM_FOREGROUND && (obj != 0 || child != 0)) {
        return;
    }
    let known = UI.with_borrow(|u| u.managed.contains_key(&(h.0 as isize)));
    if ev == EVENT_SYSTEM_FOREGROUND {
        refresh();
        let all: Vec<isize> = UI.with_borrow(|u| u.managed.keys().copied().collect());
        for t in all {
            sync(hw(t));
        }
    } else if known {
        if ev == EVENT_OBJECT_DESTROY {
            unmanage(h);
            publish();
        } else {
            sync(h);
        }
    }
}

fn refresh() {
    let cfg = store::settings().frameless;
    let soft = cfg.style == "soft";
    UI.with_borrow_mut(|u| u.reveal = cfg.reveal);
    unsafe {
        let cur: Vec<(isize, bool)> = UI.with_borrow(|u| u.managed.iter().map(|(k, m)| (*k, m.soft)).collect());
        for (k, was_soft) in &cur {
            let exe = exe_name(pid_of(hw(*k))).to_lowercase();
            let rule = cfg.rules.get(&exe).map(String::as_str);
            let classic = UI.with_borrow(|u| u.managed.get(k).is_some_and(|m| m.classic));
            let trim = extra_trim(&exe, classic, &cfg);
            let ours = classic || rule == Some("always") || DRAWS_OWN.iter().any(|x| x.0 == exe);
            if UI.with_borrow_mut(|u| u.managed.get_mut(k).is_some_and(|m| std::mem::replace(&mut m.extra, trim) != trim)) {
                sync(hw(*k));
            }
            let want = cfg.enabled && ours && *was_soft == soft && rule != Some("never") && (cfg.scope == "all" || rule == Some("always"));
            if !want || !IsWindow(Some(hw(*k))).as_bool() {
                unmanage(hw(*k));
            } else if soft {
                soft_color(hw(*k));
            } else if UI.with_borrow(|u| u.drag.is_none()) {
                sync(hw(*k)); // kaçan bir konum olayı varsa düğmeler yerine otursun
            }
        }
        if cfg.enabled {
            for h in top_windows() {
                let key = h.0 as isize;
                if UI.with_borrow(|u| u.managed.contains_key(&key) || u.gave_up.get(&key).is_some_and(|t| t.elapsed().as_secs() < 60)) {
                    continue;
                }
                if !IsWindowVisible(h).as_bool() {
                    continue; // süreç adını boşuna sorma
                }
                let exe = exe_name(pid_of(h));
                if inspect(h, &exe, &cfg) == State::Eligible {
                    manage(h, soft, &exe.to_lowercase(), &cfg);
                }
            }
        }
    }
    publish();
}

/// "Üste gidince çıksın": imleç sağ üst köşeye değince düğmeler belirir, uzaklaşınca kaybolur.
unsafe fn poll_reveal() {
    if !UI.with_borrow(|u| u.reveal && u.drag.is_none()) {
        return;
    }
    let (f, mut p) = (GetForegroundWindow(), POINT::default());
    let _ = GetCursorPos(&mut p);
    let s = scale(f);
    let (old, new) = UI.with_borrow_mut(|u| {
        let old = u.shown;
        let key = f.0 as isize;
        u.shown = u.managed.get(&key).filter(|m| !m.soft).and_then(|m| {
            let h = if old == Some(key) { BAR_H as f32 * s + 8.0 } else { 3.0 };
            let w = BAR_W as f32 * s * if old == Some(key) { 1.2 } else { 1.0 };
            (p.x <= m.anchor.right && p.x as f32 >= m.anchor.right as f32 - w && p.y >= m.anchor.top && (p.y - m.anchor.top) as f32 <= h).then_some(key)
        });
        (old, u.shown)
    });
    if old != new {
        for k in [old, new].into_iter().flatten() {
            sync(hw(k));
        }
    }
}

/// Çalışma alanını normal (büyütülmemiş) pencereyle doldur.
unsafe fn fill(h: HWND) {
    let mut wp = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let _ = GetWindowPlacement(h, &mut wp);
    let mut back = wp.rcNormalPosition;
    // rcNormalPosition çalışma alanına göredir; ekran koordinatına çevir.
    let (work, mon) = work_area(h);
    let (dx, dy) = (work.left - mon.left, work.top - mon.top);
    back = RECT { left: back.left + dx, top: back.top + dy, right: back.right + dx, bottom: back.bottom + dy };
    UI.with_borrow_mut(|u| {
        if let Some(m) = u.managed.get_mut(&(h.0 as isize)) {
            m.filled = Some(back);
            m.asked = None;
            m.fights.clear();
        }
    });
    if IsZoomed(h).as_bool() {
        let _ = ShowWindow(h, SW_RESTORE);
    }
    sync(h);
}

unsafe fn toggle_max(t: HWND) {
    let key = t.0 as isize;
    let (clamps, filled) = UI.with_borrow(|u| u.managed.get(&key).map_or((false, None), |m| (m.clamps, m.filled)));
    if let Some(back) = filled {
        UI.with_borrow_mut(|u| u.managed.get_mut(&key).map(|m| m.filled = None));
        place(t, back);
        return sync_at(t, Some(back));
    }
    if clamps {
        return fill(t);
    }
    let c = if IsZoomed(t).as_bool() { SC_RESTORE } else { SC_MAXIMIZE };
    let _ = PostMessageW(Some(t), WM_SYSCOMMAND, WPARAM(c as usize), LPARAM(0));
}

unsafe extern "system" fn wndproc(o: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(Some(t)) = UI.try_with(|u| u.try_borrow().ok().and_then(|u| u.owner.get(&(o.0 as isize)).copied())).ok() else {
        return DefWindowProcW(o, msg, wp, lp);
    };
    let target = hw(t);
    let is_corner = || UI.with_borrow(|u| u.managed.get(&t).is_some_and(|m| m.corner == o));
    let set_hover = |z: Option<(isize, Zone)>| {
        if UI.with_borrow_mut(|u| std::mem::replace(&mut u.hover, z) != z) {
            sync(target);
        }
    };
    let x = (lp.0 & 0xFFFF) as i16 as i32;
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let id = if is_corner() { IDC_SIZENWSE } else { IDC_ARROW };
            if let Ok(c) = LoadCursorW(None, id) {
                SetCursor(Some(c));
            }
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            if let Some(mut d) = UI.with_borrow(|u| u.drag) {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let (dx, dy) = (p.x - d.start.x, p.y - d.start.y);
                if !d.moved && dx.abs().max(dy.abs()) < 4 {
                    return LRESULT(0);
                }
                let filled = UI.with_borrow_mut(|u| u.managed.get_mut(&t).filter(|_| !d.moved && !d.resize).and_then(|m| m.filled.take()));
                if !d.moved && !d.resize && (filled.is_some() || IsZoomed(target).as_bool()) {
                    // Büyütülmüş pencere sürüklenince normal boyuna dönsün ve imlecin altında kalsın.
                    let mut r = RECT::default();
                    if let Some(back) = filled {
                        r = back;
                    } else {
                        let _ = ShowWindow(target, SW_RESTORE);
                        let _ = GetWindowRect(target, &mut r);
                    }
                    let w = r.right - r.left;
                    let left = d.start.x - w + (BAR_W as f32 * scale(target)) as i32;
                    d.rect = RECT { left, top: d.start.y - 12, right: left + w, bottom: d.start.y - 12 + r.bottom - r.top };
                }
                d.moved = true;
                UI.with_borrow_mut(|u| u.drag = Some(d));
                let mut r = d.rect;
                if d.resize {
                    r.right = (r.right + dx).max(r.left + 320);
                    r.bottom = (r.bottom + dy).max(r.top + 200);
                } else {
                    r = RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy };
                }
                place(target, r);
                sync_at(target, Some(r));
                return LRESULT(0);
            }
            let mut e = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: o, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut e);
            set_hover(Some((o.0 as isize, if is_corner() { Zone::Grip } else { zone_at(x, scale(target)) })));
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            set_hover(None);
            return LRESULT(0);
        }
        WM_LBUTTONDBLCLK if !is_corner() && zone_at(x, scale(target)) == Zone::Grip => {
            toggle_max(target);
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let _ = SetForegroundWindow(target);
            let c = is_corner();
            if c || zone_at(x, scale(target)) == Zone::Grip {
                let (mut p, mut r) = (POINT::default(), RECT::default());
                let _ = GetCursorPos(&mut p);
                let _ = GetWindowRect(target, &mut r);
                UI.with_borrow_mut(|u| u.drag = Some(Drag { target: t, start: p, rect: r, resize: c, moved: false }));
            }
            SetCapture(o);
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            UI.with_borrow_mut(|u| u.drag = None);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let d = UI.with_borrow_mut(|u| u.drag.take());
            let _ = ReleaseCapture();
            if let Some(d) = d {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                // Ekranın tepesine bırakınca büyüt: Windows'taki alışkanlık.
                if d.moved && !d.resize && d.target == t && p.y <= work_area(target).1.top + 2 {
                    toggle_max(target);
                }
                return LRESULT(0);
            }
            let y = (lp.0 >> 16 & 0xFFFF) as i16 as i32;
            let s = scale(target);
            if x >= 0 && y >= 0 && x < (BAR_W as f32 * s) as i32 && y < (BAR_H as f32 * s) as i32 {
                match zone_at(x, s) {
                    Zone::Min => drop(PostMessageW(Some(target), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0))),
                    Zone::Max => toggle_max(target),
                    Zone::Close => drop(PostMessageW(Some(target), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0))),
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(o, msg, wp, lp)
}

fn thread_main(ready: std::sync::mpsc::Sender<()>) {
    unsafe {
        let mut m = MSG::default();
        let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE); // ileti kuyruğunu oluştur
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: w!("AnkaOverlay"), ..Default::default() };
        RegisterClassW(&wc);
        let _hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let slow = SetTimer(None, 0, 1500, None);
        SetTimer(None, 0, 80, None);
        THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
        let _ = ready.send(());
        refresh();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.hwnd.is_invalid() {
                match m.message {
                    MSG_REFRESH => {
                        UI.with_borrow_mut(|u| u.gave_up.clear());
                        refresh();
                    }
                    WM_TIMER if m.wParam.0 == slow => refresh(),
                    WM_TIMER => poll_reveal(),
                    MSG_QUIT => break,
                    _ => {}
                }
                continue;
            }
            DispatchMessageW(&m);
        }
        let all: Vec<isize> = UI.with_borrow(|u| u.managed.keys().copied().collect());
        for t in all {
            unmanage(hw(t));
        }
        UI.with_borrow_mut(|u| u.gave_up.clear());
        publish();
        THREAD.store(0, Ordering::SeqCst);
    }
}

/// Ayarlar değişince çağrılır. Özellik kapalıysa iş parçacığı da çalışmaz.
pub fn apply_settings() {
    let on = store::settings().frameless.enabled;
    let t = THREAD.load(Ordering::SeqCst);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, if on { MSG_REFRESH } else { MSG_QUIT }, WPARAM(0), LPARAM(0));
        }
    } else if on {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || thread_main(tx));
        let _ = rx.recv_timeout(std::time::Duration::from_secs(3));
    }
}

/// Çıkışta bütün pencereleri eski hâline getir.
pub fn shutdown() {
    let t = THREAD.load(Ordering::SeqCst);
    if t == 0 {
        return;
    }
    unsafe {
        let _ = PostThreadMessageW(t, MSG_QUIT, WPARAM(0), LPARAM(0));
    }
    for _ in 0..60 {
        if THREAD.load(Ordering::SeqCst) == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// Açık pencereler ve her biri için ne yapıldığı.
pub fn list() -> Vec<Value> {
    let cfg = store::settings().frameless;
    let (man, gave) = MANAGED.lock().clone();
    let mut seen = HashSet::new();
    let mut out = vec![];
    for h in top_windows() {
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                continue;
            }
            let exe = exe_name(pid_of(h));
            let key = h.0 as isize;
            let st = if man.contains(&key) { State::Managed } else { inspect(h, &exe, &cfg) };
            if st == State::Ignore || !seen.insert(exe.to_lowercase()) {
                continue;
            }
            let (state, why) = match st {
                State::Managed => ("on", "Başlık çubuğu kaldırıldı"),
                State::Eligible if gave.contains(&key) => ("resist", "Uygulama pencereyi geri taşıyor, rahat bırakıldı"),
                State::Eligible | State::UserOff => ("ready", "Klasik başlık çubuğu var"),
                State::OwnBar => ("own", "Kendi tasarımı var, dokunulmaz"),
                _ => ("blocked", "Sistem ya da korumalı uygulama, dokunulmaz"),
            };
            out.push(json!({"exe": exe, "title": text(h), "state": state, "why": why, "rule": cfg.rules.get(&exe.to_lowercase()), "trim": cfg.trim.get(&exe.to_lowercase()).copied().unwrap_or(0)}));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_classic_bar_only() {
        let c = WS_OVERLAPPEDWINDOW.0;
        assert!(has_classic_bar(c, 31, 23)); // Roblox, Not Defteri: çubuk var
        assert!(!has_classic_bar(c, 0, 23)); // Discord, Spotify, Opera, Steam: içerik en üstten başlar
        assert!(!has_classic_bar(c, 8, 23)); // büyütülmüş özel çubuk
        assert!(!has_classic_bar(WS_POPUP.0, 31, 23));
    }

    #[test]
    fn zones_and_pixels() {
        assert_eq!(zone_at(5, 1.0), Zone::Grip);
        assert_eq!(zone_at(GRIP + 1, 1.0), Zone::Min);
        assert_eq!(zone_at((BAR_W - 1) * 2, 2.0), Zone::Close);
        for s in [1.0, 1.25, 1.5, 2.0] {
            let (w, h, p) = draw_bar(s, Zone::Close, true, false);
            assert_eq!(p.len() as i32, w * h);
            // Ön çarpımlı alfa: hiçbir kanal alfadan büyük olamaz.
            assert!(p.iter().all(|v| (0..3).all(|i| (v >> (8 * i)) & 0xff <= (v >> 24) + 1)));
            assert_eq!(p[((h - 1) * w) as usize] >> 24, 0, "sol alt köşe yuvarlak");
        }
        if let Ok(dir) = std::env::var("ANKA_DUMP") {
            for (n, z, a, m) in [("idle", Zone::None, false, false), ("active", Zone::None, true, false), ("max", Zone::Max, true, true), ("close", Zone::Close, true, false)] {
                let (w, h, p) = draw_bar(3.0, z, a, m);
                let b: Vec<u8> = p.iter().flat_map(|v| v.to_le_bytes()).collect();
                std::fs::write(format!("{dir}\\bar-{n}-{w}x{h}.bgra"), b).unwrap();
            }
        }
    }

    unsafe extern "system" fn dummy(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, w, l)
    }

    /// Roblox gibi: çubuğu Windows'a bırakmaz, üstte 30 piksel ayırıp kendisi çizer.
    unsafe extern "system" fn own_nc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_NCCALCSIZE {
            (*(l.0 as *mut RECT)).top += 30;
            return LRESULT(0);
        }
        DefWindowProcW(h, m, w, l)
    }
    /// Çubuğu içerik alanının içine çizen pencere: içerik en üstten başlar.
    unsafe extern "system" fn in_client(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_NCCALCSIZE { LRESULT(0) } else { DefWindowProcW(h, m, w, l) }
    }

    /// Gerçek pencerede üç çubuk türü: kırp -> düğmeler görünen alanın sağ üstünde -> bırakınca stil, yer ve bölge aynen dönsün.
    #[test]
    fn crop_and_restore_real_windows() {
        unsafe {
            let inst = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: w!("AnkaOverlay"), ..Default::default() });
            let pump = || {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            };
            let rect = |h| { let mut r = RECT::default(); GetWindowRect(h, &mut r).unwrap(); r };
            let cfg = store::Frameless { enabled: true, ..Default::default() };
            let kinds: [(_, WNDPROC, &str, State); 3] = [(w!("T1"), Some(dummy), "deneme.exe", State::Eligible), (w!("T2"), Some(own_nc), "deneme.exe", State::Eligible), (w!("T3"), Some(in_client), "RobloxPlayerBeta.exe", State::Eligible)];
            for (cls, proc_, exe, want) in kinds {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: proc_, hInstance: inst.into(), lpszClassName: cls, ..Default::default() });
                let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), cls, w!("Deneme"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 100, 100, 640, 480, None, None, Some(inst.into()), None) else {
                    eprintln!("ekran yok, atlandı");
                    return;
                };
                pump();
                assert_eq!(inspect(h, exe, &cfg), want);
                assert_eq!(inspect(h, "VALORANT-Win64-Shipping.exe", &cfg), State::Blocked);
                let off = store::Frameless { rules: [(exe.to_lowercase(), "never".to_string())].into(), ..cfg.clone() };
                assert_eq!(inspect(h, exe, &off), State::UserOff);
                let (st, r0, c0) = (style(h), rect(h), client_rect(h));
                manage(h, false, &exe.to_lowercase(), &cfg);
                pump();
                assert_eq!(style(h), st, "stile dokunulmamalı: görev çubuğu bunun yüzünden kapanıyordu");
                let top = if exe.starts_with("Roblox") { c0.top + 30 } else { c0.top };
                let bar = UI.with_borrow(|u| u.managed[&(h.0 as isize)].bar);
                assert_eq!((rect(bar).right, rect(bar).top), (c0.right, top), "düğmeler görünen alanın sağ üstünde");
                let rgn = CreateRectRgn(0, 0, 0, 0);
                GetWindowRgn(h, rgn);
                let mut b = RECT::default();
                GetRgnBox(rgn, &mut b);
                assert_eq!((b.top, b.left), (top - r0.top, c0.left - r0.left), "çubuk kesilmeli");
                unmanage(h);
                pump();
                assert_eq!((style(h), rect(h)), (st, r0));
                assert_eq!(GetWindowRgn(h, rgn).0, 0, "bölge kaldırılmalı");
                assert!(!IsWindow(Some(bar)).as_bool());
                // Büyütülmüş: içerik çalışma alanını aynen doldurur, görev çubuğunun yeri boş kalır, stil değişmez.
                let _ = ShowWindow(h, SW_MAXIMIZE);
                pump();
                let (r0, work) = (rect(h), work_area(h).0);
                manage(h, false, &exe.to_lowercase(), &cfg);
                pump();
                if !IsZoomed(h).as_bool() {
                    // Wine, X11 altında taşınan büyütülmüş pencereyi küçültür; `explorer /desktop=shell,1600x1000` içinde çalıştır.
                    eprintln!("büyütülmüş hâl bu ekranda denenemedi");
                    unmanage(h);
                    DestroyWindow(h).unwrap();
                    continue;
                }
                let mut c = client_rect(h);
                c.top += if exe.starts_with("Roblox") { 30 } else { 0 };
                assert!(!far(c, work), "içerik {c:?}, çalışma alanı {work:?}");
                assert!(rect(h).top < work.top - 20 && IsZoomed(h).as_bool() && style(h) & WS_CAPTION.0 == WS_CAPTION.0);
                eprintln!("alan {work:?} ekran {:?}", work_area(h).1);
                unmanage(h);
                pump();
                assert_eq!(rect(h), r0, "büyütülmüş hâl aynen dönmeli");
                DestroyWindow(h).unwrap();
            }
        }
    }

    /// Büyütülünce içeriği her zaman ekranın 30 piksel altına sabitler: kaydırmak işe yaramaz.
    unsafe extern "system" fn clamped(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m == WM_NCCALCSIZE {
            let r = &mut *(l.0 as *mut RECT);
            if IsZoomed(h).as_bool() { *r = work_area(h).0; }
            r.top += 30;
            return LRESULT(0);
        }
        DefWindowProcW(h, m, w, l)
    }

    #[test]
    fn stubborn_maximized_window_is_filled_instead() {
        unsafe {
            let inst = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: w!("AnkaOverlay"), ..Default::default() });
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(clamped), hInstance: inst.into(), lpszClassName: w!("T4"), ..Default::default() });
            let pump = || { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } };
            // Çerçevesiz stil: eskiden "tam ekran" sanılıp hiç dokunulmuyordu.
            for st in [WS_OVERLAPPEDWINDOW, WS_OVERLAPPEDWINDOW & !WS_CAPTION] {
                let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("T4"), w!("Deneme"), st | WS_VISIBLE, 100, 100, 640, 480, None, None, Some(inst.into()), None) else { return };
                pump();
                let mut normal = RECT::default();
                GetWindowRect(h, &mut normal).unwrap();
                let _ = ShowWindow(h, SW_MAXIMIZE);
                pump();
                let cfg = store::Frameless { enabled: true, ..Default::default() };
                manage(h, false, "robloxplayerbeta.exe", &cfg);
                if !IsZoomed(h).as_bool() && UI.with_borrow(|u| u.managed[&(h.0 as isize)].filled.is_none()) {
                    eprintln!("büyütülmüş hâl bu ekranda denenemedi"); // bkz. crop_and_restore_real_windows
                    unmanage(h);
                    DestroyWindow(h).unwrap();
                    continue;
                }
                // İçerik payı, çerçeveli pencerede kendiliğinden bulunur; çerçevesizde bilinen 30 piksel eklenir. Burada çubuk zaten çerçevede.
                UI.with_borrow_mut(|u| u.managed.get_mut(&(h.0 as isize)).unwrap().extra = 0);
                let fits = || !far(client_rect(h), work_area(h).0);
                for _ in 0..12 {
                    if fits() { break; }
                    std::thread::sleep(std::time::Duration::from_millis(320));
                    sync(h);
                    pump();
                }
                if !IsZoomed(h).as_bool() && UI.with_borrow(|u| u.managed.get(&(h.0 as isize)).is_none_or(|m| m.filled.is_none())) {
                    eprintln!("büyütülmüş hâl bu ekranda denenemedi");
                    unmanage(h);
                    DestroyWindow(h).unwrap();
                    continue;
                }
                assert!(fits(), "içerik {:?} alan {:?}\n{}", client_rect(h), work_area(h).0, NOTES.lock().join("\n"));
                assert!(UI.with_borrow(|u| u.managed.contains_key(&(h.0 as isize)) && !u.gave_up.contains_key(&(h.0 as isize))));
                if UI.with_borrow(|u| u.managed[&(h.0 as isize)].filled.is_some()) {
                    toggle_max(h);
                    pump();
                    assert!(client_rect(h).right - client_rect(h).left < 700, "düğme normal boya döndürmeli: {:?}", client_rect(h));
                    toggle_max(h);
                    pump();
                    assert!(fits(), "düğme yeniden doldurmalı");
                }
                unmanage(h);
                pump();
                DestroyWindow(h).unwrap();
            }
            assert!(!report().contains("Deneme"), "raporda pencere başlığı olmamalı");
        }
    }

    #[test]
    fn maximized_content_fills_work_area_only() {
        // Ekran 1920x1080, görev çubuğu solda 48 piksel; büyütülmüş pencere 8 piksel taşar, çubuk 30 piksel.
        let work = RECT { left: 48, top: 0, right: 1920, bottom: 1080 };
        let wr = RECT { left: 40, top: -8, right: 1928, bottom: 1088 };
        let client = RECT { left: 48, top: 30, right: 1920, bottom: 1080 };
        for (c, extra) in [(client, 0), (RECT { top: 0, ..client }, 30)] {
            let i = insets(wr, c, extra);
            let w = outer(work, i);
            assert_eq!(w, RECT { top: -38, ..wr });
            assert_eq!(inner(w, i), work);
        }
    }
}
