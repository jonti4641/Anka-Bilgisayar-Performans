//! Bağlantı testi: ping'i iki ayrı noktada ölçer. Modeme giden yol bozuksa sorun evin içinde (Wi-Fi, kablo),
//! modem temiz ama internet bozuksa sorun dışarıdadır.
use crate::util::*;
use serde::Serialize;
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::time::Duration;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Stats {
    pub avg: f64,
    /// Art arda gelen iki ölçümün ortalama farkı: oyunda "ışınlanma" hissi.
    pub jitter: f64,
    pub worst: f64,
    /// Yüzde.
    pub loss: f64,
}

pub fn stats(v: &[Option<f64>]) -> Stats {
    let ok: Vec<f64> = v.iter().flatten().copied().collect();
    let loss = 100.0 * (v.len() - ok.len()) as f64 / v.len().max(1) as f64;
    if ok.is_empty() {
        return Stats { loss, ..Default::default() };
    }
    let j = ok.windows(2).map(|w| (w[0] - w[1]).abs()).sum::<f64>() / (ok.len() - 1).max(1) as f64;
    Stats { avg: ok.iter().sum::<f64>() / ok.len() as f64, jitter: j, worst: ok.iter().copied().fold(0.0, f64::max), loss }
}

/// (durum, başlık, açıklama)
pub fn verdict(gw: Option<Stats>, net: Stats, wifi: bool) -> (&'static str, String, String) {
    if net.loss >= 100.0 {
        return ("kötü", "İnternete ulaşılamadı".into(), "Ping yanıtı gelmedi. Bağlantı yok ya da ağ ping'i engelliyor.".into());
    }
    // Birçok modem ping'e düşük öncelik verir; hiç yanıt vermiyorsa ondan sonuç çıkarma.
    let home = gw.filter(|g| g.loss < 100.0);
    if let Some(g) = home.filter(|g| g.loss >= 2.0 || g.jitter > 5.0 || g.avg > 15.0) {
        let tip = if wifi { "Oyunda Wi-Fi yerine kablo kullan. Olmuyorsa 5 GHz ağa geç ve modeme yaklaş." } else { "Kabloyu ve modemdeki girişi değiştirip dene, modemi yeniden başlat." };
        return ("kötü", "Sorun evin içinde".into(), format!("Bilgisayarınla modemin arasında bile gecikme var (dalgalanma {:.0} ms, kayıp %{:.0}). {tip}", g.jitter, g.loss));
    }
    if net.loss >= 2.0 || net.jitter > 12.0 {
        let where_ = if home.is_some() { "Modeme kadar yol temiz, bozulma dışarıda. " } else { "" };
        return ("orta", "İnternet hattında dalgalanma var".into(), format!("{where_}O sırada indirme yapan bir cihaz var mı bak. Yoksa bu ölçümü internet sağlayıcına göster."));
    }
    if wifi {
        return ("iyi", "Bağlantın şu an temiz".into(), "Wi-Fi'desin; oyunda ani sıçrama yaşarsan testi o sırada tekrarla.".into());
    }
    ("iyi", "Bağlantın temiz".into(), "Oyunda gecikme hissediyorsan sebebi büyük ihtimalle oyunun sunucusu ya da FPS'tir.".into())
}

struct Adapter { index: u32, gateway: Option<Ipv4Addr>, wifi: bool, ips: Vec<Ipv4Addr> }

fn adapters() -> Vec<Adapter> {
    let mut out = vec![];
    unsafe {
        let mut size = 64u32 << 10;
        let mut buf = vec![0u64; size as usize / 8];
        let mut r = GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(buf.as_mut_ptr() as *mut _), &mut size);
        if r == 111 {
            buf = vec![0u64; size as usize / 8 + 1];
            r = GetAdaptersAddresses(AF_INET.0 as u32, GAA_FLAG_INCLUDE_GATEWAYS, None, Some(buf.as_mut_ptr() as *mut _), &mut size);
        }
        if r != 0 {
            return out;
        }
        let ip = |s: *const SOCKADDR_IN| s.as_ref().map(|s| Ipv4Addr::from(s.sin_addr.S_un.S_addr.to_ne_bytes()));
        let mut a = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while let Some(x) = a.as_ref() {
            let mut ips = vec![];
            let mut u = x.FirstUnicastAddress;
            while let Some(y) = u.as_ref() {
                ips.extend(ip(y.Address.lpSockaddr as *const _));
                u = y.Next;
            }
            if x.OperStatus.0 == 1 && x.IfType != 24 {
                out.push(Adapter { index: x.Anonymous1.Anonymous.IfIndex, gateway: x.FirstGatewayAddress.as_ref().and_then(|g| ip(g.Address.lpSockaddr as *const _)), wifi: x.IfType == 71, ips });
            }
            a = x.Next;
        }
    }
    out
}

fn best_index() -> u32 {
    let mut best = 0u32;
    unsafe { GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut best) };
    best
}

/// İnternete çıkan kartın ağ geçidi ve Wi-Fi olup olmadığı.
fn gateway() -> Option<(Ipv4Addr, bool)> {
    let best = best_index();
    adapters().into_iter().find(|a| a.index == best).and_then(|a| Some((a.gateway?, a.wifi)))
}

/// Telefonun ulaşabileceği ev ağı adresi. VPN açıkken internete çıkan kart VPN'dir; o yüzden ağ geçidi ev adresi olan
/// kart öne alınır.
fn pick_local(list: &[Adapter], best: u32) -> Option<Ipv4Addr> {
    let home = |a: &Adapter| a.ips.iter().copied().find(|i| i.is_private());
    let score = |a: &&Adapter| (a.gateway.is_some_and(|g| g.is_private()), a.index == best);
    list.iter().filter(|a| home(a).is_some()).max_by_key(score).and_then(home)
}
pub fn local_ip() -> Option<Ipv4Addr> {
    pick_local(&adapters(), best_index())
}

fn ping(to: Ipv4Addr, n: usize, step: &dyn Fn(usize)) -> Res<Vec<Option<f64>>> {
    unsafe {
        let h = IcmpCreateFile().map_err(es)?;
        let mut out = vec![];
        let data = [0x41u8; 32];
        let mut reply = [0u64; 64];
        for i in 0..n {
            let t = std::time::Instant::now();
            let r = IcmpSendEcho(h, u32::from_ne_bytes(to.octets()), data.as_ptr() as *const _, 32, None, reply.as_mut_ptr() as *mut _, 512, 1000);
            let e = &*(reply.as_ptr() as *const ICMP_ECHO_REPLY);
            // Yanıt süresi tam milisaniyedir; kısa yollarda kendi saatimiz daha incedir.
            let ms = (t.elapsed().as_secs_f64() * 1000.0).min(e.RoundTripTime as f64 + 1.0);
            out.push((r > 0 && e.Status == 0).then_some(ms));
            step(i + 1);
            std::thread::sleep(Duration::from_millis(80));
        }
        let _ = IcmpCloseHandle(h);
        Ok(out)
    }
}

pub fn test(emit: &dyn Fn(Value)) -> Res<Value> {
    const N: usize = 50;
    let gw = gateway();
    let total = if gw.is_some() { N * 2 } else { N };
    let mut at = 0;
    let g = match gw {
        Some((ip, _)) => {
            let v = ping(ip, N, &|i| emit(json!({"percent": 100 * i / total})))?;
            at = N;
            Some(v)
        }
        None => None,
    };
    let net = ping(Ipv4Addr::new(1, 1, 1, 1), N, &|i| emit(json!({"percent": 100 * (at + i) / total})))?;
    let wifi = gw.is_some_and(|x| x.1);
    let (gs, ns) = (g.as_deref().map(stats), stats(&net));
    let (level, title, detail) = verdict(gs, ns, wifi);
    Ok(json!({"level": level, "title": title, "detail": detail, "wifi": wifi, "home": gs, "net": ns, "home_ms": g, "net_ms": net}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn math() {
        let s = stats(&[Some(10.0), Some(14.0), None, Some(12.0)]);
        assert_eq!((s.avg, s.jitter, s.worst, s.loss), (12.0, 3.0, 14.0, 25.0));
        assert_eq!(stats(&[None, None]).loss, 100.0);
    }
    #[test]
    fn blames_the_right_side() {
        let st = |avg, jitter, loss| Stats { avg, jitter, worst: avg, loss };
        assert!(verdict(Some(st(20.0, 9.0, 4.0)), st(40.0, 10.0, 4.0), true).2.contains("kablo"));
        assert!(verdict(Some(st(1.0, 0.3, 0.0)), st(60.0, 25.0, 5.0), false).1.contains("hattında"));
        assert_eq!(verdict(Some(st(1.0, 0.3, 0.0)), st(18.0, 1.0, 0.0), false).0, "iyi");
        // Ping'e yanıt vermeyen modem suçlanmaz.
        assert_eq!(verdict(Some(st(0.0, 0.0, 100.0)), st(18.0, 1.0, 0.0), false).0, "iyi");
        assert_eq!(verdict(None, st(0.0, 0.0, 100.0), false).0, "kötü");
    }
    #[test]
    fn phone_address_ignores_vpn() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        let home = Adapter { index: 3, gateway: Some(ip("192.168.1.1")), wifi: false, ips: vec![ip("192.168.1.20")] };
        let vpn = Adapter { index: 9, gateway: None, wifi: false, ips: vec![ip("10.8.0.2")] };
        let radmin = Adapter { index: 12, gateway: Some(ip("26.0.0.1")), wifi: false, ips: vec![ip("26.1.2.3")] };
        assert_eq!(pick_local(&[vpn, home, radmin], 9), Some(ip("192.168.1.20")));
        assert_eq!(pick_local(&[], 1), None);
    }
    #[test]
    fn real_call_does_not_crash() {
        let _ = gateway();
        assert_eq!(ping(Ipv4Addr::LOCALHOST, 2, &|_| {}).unwrap().len(), 2);
    }
}
