//! Nöbetçi: Oyun Modu'nda her oturumun ortasında kısa bir ölçüm alır, oyunun kendi geçmişiyle karşılaştırır.
//! Belirgin düşüş olursa son iyi ölçümden bu yana bilgisayarda neyin değiştiğini söyler.
use crate::{game::Measure, startup, store, tweaks, util::*};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use winreg::{enums::*, RegKey};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Context {
    pub driver: String,
    pub windows: String,
    pub power: String,
    pub startup: BTreeSet<String>,
}
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Record {
    pub time: u64,
    pub game: String,
    pub fps: f64,
    pub low1: f64,
    pub cap: f64,
    pub ctx: Context,
    /// Düşüş bulunduysa açıklaması.
    pub alert: Option<Alert>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Alert {
    pub fps: f64,
    pub low1: f64,
    pub usual: f64,
    pub changes: Vec<String>,
}

const GPU_CLASS: &str = "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}";

pub fn context() -> Context {
    let s = |p: &str, n: &str| tweaks::reg_value("HKLM", p, n);
    let mut driver = BTreeSet::new();
    if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(GPU_CLASS, KEY_READ | KEY_WOW64_64KEY) {
        for sub in k.enum_keys().flatten().filter(|n| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit())) {
            let p = format!("{GPU_CLASS}\\{sub}");
            if let (Some(n), Some(v)) = (s(&p, "DriverDesc").as_str(), s(&p, "DriverVersion").as_str()) {
                driver.insert(format!("{n} {v}"));
            }
        }
    }
    let nt = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    Context {
        driver: driver.into_iter().collect::<Vec<_>>().join(", "),
        windows: format!("{}.{}", s(nt, "CurrentBuild").as_str().unwrap_or("?"), s(nt, "UBR").as_u64().unwrap_or(0)),
        power: tweaks::power_active(),
        startup: startup::list().into_iter().filter(|i| i.enabled).map(|i| i.name).collect(),
    }
}

pub fn changes(old: &Context, new: &Context) -> Vec<String> {
    let mut v = vec![];
    if old.driver != new.driver && !new.driver.is_empty() {
        v.push(format!("Ekran kartı sürücüsü değişti: {} → {}", old.driver, new.driver));
    }
    if old.windows != new.windows {
        v.push(format!("Windows güncellendi: {} → {}", old.windows, new.windows));
    }
    let add: Vec<&str> = new.startup.difference(&old.startup).map(String::as_str).collect();
    if !add.is_empty() {
        v.push(format!("Başlangıca eklendi: {}", add.join(", ")));
    }
    v
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// En az üç eski ölçüm olmadan yorum yapılmaz. Sınıra takılı oyunda ortalamaya değil yalnızca takılmaya bakılır.
pub fn compare(past: &[Record], fps: f64, low1: f64, cap: f64, ctx: &Context) -> Option<Alert> {
    let good: Vec<&Record> = past.iter().filter(|r| r.alert.is_none()).rev().take(8).collect();
    if good.len() < 3 {
        return None;
    }
    let (uf, ul) = (median(good.iter().map(|r| r.fps).collect()), median(good.iter().map(|r| r.low1).collect()));
    let (df, dl) = (100.0 * (fps / uf - 1.0), 100.0 * (low1 / ul - 1.0));
    // Sınır yeni konduysa (ör. VSync açıldıysa) düşüş gerçektir; eskiden de aynı sınırdaysa ortalama anlamsızdır.
    let same_cap = cap > 0.0 && good.iter().all(|r| r.cap == cap);
    if !((df <= -12.0 && !same_cap) || dl <= -25.0) {
        return None;
    }
    let mut ch = changes(&good[0].ctx, ctx);
    if cap > 0.0 && !same_cap {
        ch.insert(0, format!("FPS artık {cap:.0} sınırına takılı"));
    }
    Some(Alert { fps: df, low1: dl, usual: uf, changes: ch })
}

pub fn records() -> Vec<Record> {
    store::load("nobetci.json")
}

pub fn add(m: &Measure) -> Res<Option<Alert>> {
    let mut all = records();
    let past: Vec<Record> = all.iter().filter(|r| r.game == m.game).cloned().collect();
    let ctx = context();
    let alert = compare(&past, m.fps, m.low1, m.cap, &ctx);
    all.push(Record { time: now(), game: m.game.clone(), fps: m.fps, low1: m.low1, cap: m.cap, ctx, alert: alert.clone() });
    let extra = all.len().saturating_sub(300);
    all.drain(..extra);
    store::save("nobetci.json", &all)?;
    if let Some(a) = &alert {
        store::log("oyun", format!("{} normalden yavaş", m.game), format!("Alıştığın {:.0} FPS, şimdi {:.0}. {}", a.usual, m.fps, a.changes.join(" ")), None);
    }
    Ok(alert)
}

/// Bu düşüş yeni normal kabul edilsin.
pub fn accept(game: &str) -> Res<()> {
    let mut all = records();
    all.retain(|r| r.game != game);
    store::save("nobetci.json", &all)
}

/// Oyun başına son durum.
pub fn summary() -> Value {
    let all = records();
    let mut games: Vec<&str> = all.iter().map(|r| r.game.as_str()).collect();
    games.sort();
    games.dedup();
    json!(games.iter().map(|g| {
        let v: Vec<&Record> = all.iter().filter(|r| r.game == *g).collect();
        let last = v[v.len() - 1];
        json!({"game": g, "count": v.len(), "fps": last.fps, "low1": last.low1, "time": last.time, "alert": last.alert, "history": v.iter().rev().take(20).rev().map(|r| r.fps).collect::<Vec<_>>()})
    }).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn r(fps: f64, low1: f64, cap: f64) -> Record {
        Record { fps, low1, cap, ctx: Context { driver: "RX 31.0".into(), windows: "26200.1".into(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn finds_regression_and_cause() {
        let past = [r(400.0, 200.0, 0.0), r(410.0, 210.0, 0.0), r(395.0, 190.0, 0.0)];
        let now = Context { driver: "RX 32.0".into(), windows: "26200.1".into(), startup: ["Yeni".to_string()].into(), ..Default::default() };
        let a = compare(&past, 320.0, 150.0, 0.0, &now).unwrap();
        assert!(a.fps < -18.0 && a.usual == 400.0);
        assert_eq!(a.changes.len(), 2, "{:?}", a.changes);
        assert!(a.changes[0].contains("31.0") && a.changes[1].contains("Yeni"));
        assert!(compare(&past, 380.0, 190.0, 0.0, &now).is_none(), "küçük fark uyarı olmamalı");
        assert!(compare(&past[..2], 100.0, 50.0, 0.0, &now).is_none(), "az veriyle yorum yok");
    }

    #[test]
    fn cap_handling() {
        let capped = [r(164.0, 80.0, 165.0), r(164.0, 82.0, 165.0), r(163.0, 79.0, 165.0)];
        let c = Context::default();
        assert!(compare(&capped, 163.0, 78.0, 165.0, &capped[0].ctx).is_none());
        assert!(compare(&capped, 164.0, 45.0, 165.0, &c).is_some(), "sınırda takılma artışı yakalanmalı");
        let free = [r(400.0, 200.0, 0.0), r(410.0, 210.0, 0.0), r(395.0, 190.0, 0.0)];
        assert!(compare(&free, 164.0, 150.0, 165.0, &free[0].ctx).unwrap().changes[0].contains("165 sınırına"));
    }

    #[test]
    fn context_reads_without_panicking() {
        let c = context();
        assert!(!c.windows.is_empty());
        assert!(changes(&c, &c).is_empty());
    }
}
