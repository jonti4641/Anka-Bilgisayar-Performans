// node dev/shots.js <çıktı klasörü> : her sayfayı açar, etkileşimleri dener, görüntü alır.
const { chromium } = require("playwright"), fs = require("fs"), path = require("path"), assert = require("assert");
const out = process.argv[2], ui = path.join(__dirname, "../ui"), rd = f => fs.readFileSync(path.join(ui, f), "utf8");
(async () => {
  const b = await chromium.launch(); const errs = [];
  const open = async (theme, w = 1180, hh = 780) => {
    const p = await b.newPage({ viewport: { width: w, height: hh }, deviceScaleFactor: +process.env.DPR || 1 });
    p.on("pageerror", e => errs.push(e.message)); p.on("console", m => m.type() === "error" && errs.push(m.text()));
    await p.addInitScript(`window.__THEME__="${theme}";window.__TWEAKS__=${rd("data/tweaks.json")};window.__APPS__=${rd("data/apps.json")};${fs.readFileSync(path.join(__dirname, "mock.js"), "utf8")}`);
    await p.goto("file://" + ui + "/index.html"); await p.waitForTimeout(300); return p;
  };
  const nav = async (p, t) => { await p.click(`#links >> text="${t}"`); await p.waitForTimeout(250); };
  const shot = (p, n) => p.screenshot({ path: `${out}/${n}.png` });
  const p = await open("dark");
  await p.waitForTimeout(5000); await shot(p, "1-ana");
  await p.fill(".ask input", "edge kaldir"); await p.waitForTimeout(100); await shot(p, "1b-komut");
  assert((await p.textContent(".ask li")).includes("Microsoft Edge kaldır"));
  await p.fill(".ask input", "roblox"); await p.keyboard.press("Enter"); await p.waitForTimeout(300);
  assert.equal(await p.textContent("h1"), "Pencereler");
  for (const [t, n] of [["Sorunlar", "2-sorunlar"], ["Performans", "3-performans"], ["Oyunlar", "4-oyunlar"], ["Ekran kartı", "4b-ekran-karti"], ["Temizlik", "5-temizlik"], ["Uygulamalar", "6-uygulamalar"], ["Güvenlik", "7-guvenlik"], ["Pencereler", "8-pencereler"], ["Yapılanlar", "9-gecmis"], ["Ayarlar", "10-ayarlar"]]) {
    await nav(p, t); await p.waitForTimeout(200); await shot(p, n);
    const wide = await p.evaluate(() => { const m = document.querySelector("#page"); return m.scrollWidth > m.clientWidth; }); assert(!wide, "yatay taşma: " + t);
  }
  // Riskli ayar: vazgeçince uygulanmamalı, onaylayınca uygulanmalı.
  await nav(p, "Performans");
  const hv = p.locator("#t-hvci .sw"), calls = () => p.evaluate(() => window.__CALLS__.filter(c => c[0] === "tweak_set"));
  await hv.click(); await p.waitForTimeout(100); await shot(p, "3b-onay"); await p.click("dialog >> text=Vazgeç"); await p.waitForTimeout(100);
  assert.equal(await hv.getAttribute("aria-checked"), "false"); assert.equal((await calls()).length, 0);
  await hv.click(); await p.click("dialog >> text=Yine de uygula"); await p.waitForTimeout(100);
  assert.equal(await hv.getAttribute("aria-checked"), "true"); assert.equal((await calls()).length, 1);
  // Temizlik: onaysız silme yok.
  await nav(p, "Temizlik"); await p.click("text=/temizle$/"); await p.keyboard.press("Escape"); await p.waitForTimeout(100);
  assert.equal(await p.evaluate(() => window.__CALLS__.filter(c => c[0] === "clean_run").length), 0);
  // Güvenlik: tek düğmeyle iki tarama.
  await nav(p, "Güvenlik"); await p.click("text=Dosya seç ve ikisiyle tara"); await p.waitForTimeout(700);
  assert(await p.isVisible(".dial")); assert(await p.isVisible("text=Tehdit bulunmadı.")); await p.locator(".dial").scrollIntoViewIfNeeded(); await shot(p, "7b-virustotal");
  await p.evaluate(() => { window.__PICK__ = "C:\\yeni.exe"; }); await p.click("text=Dosya seç ve ikisiyle tara"); await p.waitForTimeout(600); assert(await p.isVisible("text=daha önce görmemiş"));
  await nav(p, "Oyunlar"); await p.click("text=Sürümü seç ve hızlandır"); await p.waitForTimeout(150); assert.equal(await p.inputValue("#mc select"), "1.21.8"); await p.click("#mc >> text=Kur"); await p.waitForTimeout(300); assert(await p.isVisible("text=Anka 1.21.8"));
  // Sınıra takılı ölçüm işlemciye yüklenmemeli, takılma kazancı yazılmalı.
  assert(await p.isVisible("text=165 sınırına takılı")); assert(await p.isVisible("text=+%43"));
  await p.click("text=Dene ve kanıtla"); await p.waitForTimeout(600); assert(await p.isVisible("text=Kazandırdı, bırakıldı")); await shot(p, "4c-kanit"); await p.locator("#olc").scrollIntoViewIfNeeded(); await p.evaluate(() => document.querySelector("#olc").scrollIntoView()); await shot(p, "4d-olcum");
  await nav(p, "Ekran kartı"); assert(await p.isVisible("text=Sürücün FPS'ini tutuyor")); await p.click("text=/Önerilen 2 ayarı/"); await p.waitForTimeout(400); assert(await p.isVisible("text=Hepsini geri al")); assert(!(await p.isVisible("text=Sürücün FPS'ini tutuyor")));
  const l = await open("light"); await shot(l, "11-ana-acik"); for (const [t, n] of [["Performans", "12-performans-acik"], ["Pencereler", "13-pencereler-acik"]]) { await nav(l, t); await shot(l, n); }
  const s = await open("dark", 860, 600); await nav(s, "Oyunlar"); await shot(s, "14-kucuk"); assert(!(await s.evaluate(() => { const m = document.querySelector("#page"); return m.scrollWidth > m.clientWidth; })));
  await b.close(); assert.deepEqual(errs, []); console.log("tamam");
})().catch(e => { console.error(e); process.exit(1); });
