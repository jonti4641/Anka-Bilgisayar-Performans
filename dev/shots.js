// node dev/shots.js <çıktı klasörü> : her sayfayı açar, etkileşimleri dener, görüntü alır.
const { chromium } = require("playwright"), fs = require("fs"), path = require("path"), assert = require("assert");
const out = process.argv[2], ui = path.join(__dirname, "../ui"), rd = f => fs.readFileSync(path.join(ui, f), "utf8");
(async () => {
  const b = await chromium.launch(); const errs = [];
  const open = async (theme, w = 1180, hh = 780, upd = false) => {
    const p = await b.newPage({ viewport: { width: w, height: hh }, deviceScaleFactor: +process.env.DPR || 1 });
    p.on("pageerror", e => errs.push(e.message)); p.on("console", m => m.type() === "error" && errs.push(m.text()));
    await p.addInitScript(`window.__THEME__="${theme}";window.__UPD__=${upd};window.__TWEAKS__=${rd("data/tweaks.json")};window.__APPS__=${rd("data/apps.json")};${fs.readFileSync(path.join(__dirname, "mock.js"), "utf8")}`);
    await p.goto("file://" + ui + "/index.html"); await p.waitForTimeout(1300); return p;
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
  assert(await p.isVisible("text=diğer ekranının hızına (165) takılı")); assert(await p.isVisible("text=Ölçülen: ana ekran, 240 Hz")); assert(await p.isVisible("text=+%43"));
  await p.click("text=Dene ve kanıtla"); await p.waitForTimeout(600); assert(await p.isVisible("text=Kazandırdı, bırakıldı")); await shot(p, "4c-kanit"); await p.locator("#olc").scrollIntoViewIfNeeded(); await p.evaluate(() => document.querySelector("#olc").scrollIntoView()); await shot(p, "4d-olcum");
  await nav(p, "Ekran kartı"); assert(await p.isVisible("text=Sürücün FPS'ini tutuyor")); await p.click("text=/Önerilen 2 ayarı/"); await p.waitForTimeout(400); assert(await p.isVisible("text=Hepsini geri al")); assert(!(await p.isVisible("text=Sürücün FPS'ini tutuyor")));
  await nav(p, "Bağlantı"); await p.click("text=Bağlantıyı test et"); await p.waitForTimeout(900); assert(await p.isVisible("text=Sorun evin içinde")); await shot(p, "4e-baglanti");
  // Güncelleme: Sonra -> kenarda kalır, tekrar açılır; Reddet -> sorulmaz ama elle denetlenince çıkar; Güncelle -> kurar.
  const u = await open("dracula", 1180, 780, true), box = u.locator("#update"), called = c => u.evaluate(c => window.__CALLS__.filter(x => x[0] === c).length, c);
  await u.waitForTimeout(1900); assert(await box.isVisible()); assert(!(await box.textContent()).includes("SHA")); await shot(u, "15-guncelleme");
  await box.locator("text=Sonra").click(); assert(!(await box.isVisible())); assert(await u.isVisible("#upnote")); await u.click("#upnote"); assert(await box.isVisible());
  await box.locator("text=Reddet").click(); await u.waitForTimeout(100); assert(!(await box.isVisible())); assert(!(await u.isVisible("#upnote"))); assert.equal(await called("update_reject"), 1);
  assert.equal(await u.evaluate(() => checkUpdate(false)), false, "reddedilen sürüm açılışta sorulmamalı");
  await nav(u, "Ayarlar"); await u.waitForTimeout(400); await shot(u, "10b-temalar"); await u.click("text=Şimdi denetle"); await u.waitForTimeout(200); assert(await box.isVisible());
  await box.locator("text=Güncelle").first().click(); await u.waitForTimeout(400); assert.equal(await called("update_install"), 1);
  // Discord girişi isteğe bağlı: girişsiz çalışır, girince ad görünür, çıkınca silinir.
  await u.evaluate(() => { document.querySelector("#update").hidden = true; }); await nav(u, "Ayarlar"); assert(!(await u.isVisible("#me"))); await u.click("text=Discord ile giriş yap"); await u.waitForTimeout(500); assert(await u.isVisible("#me")); await u.locator("text=@sahin").scrollIntoViewIfNeeded(); await shot(u, "18-discord");
  await nav(u, "Ana sayfa"); assert((await u.textContent("h1")).endsWith(", Şahin")); await nav(u, "Ayarlar"); await u.click("text=Çıkış yap"); await u.waitForTimeout(400); assert(!(await u.isVisible("#me")));
  // Her tema: uygulanmalı, taşma ve hata olmamalı.
  const ids = await u.evaluate(() => THEMES.map(t => t.id)); assert(ids.length >= 20 && ids.length <= 25);
  await u.evaluate(() => { document.querySelector("#update").hidden = true; });
  for (const id of ids) { await u.click(`.theme[data-id="${id}"]`); await u.waitForTimeout(80); assert.equal(await u.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()), await u.evaluate(i => THEMES.find(t => t.id === i).c[0], id)); }
  await u.waitForTimeout(700);
  if (process.env.THEMES) for (const id of ids) { await u.evaluate(i => theme(i), id); await nav(u, "Oyunlar"); await u.waitForTimeout(700); await shot(u, "tema-" + id); }
  await u.evaluate(() => { document.documentElement.dataset.anim = "off"; }); await nav(u, "Ana sayfa"); assert.equal(await u.evaluate(() => document.querySelector("#page").getAnimations({ subtree: true }).filter(a => a.animationName !== "spin").length), 0, "kapalıyken hareket olmamalı");
  // Kaldırma: vazgeçince çağrılmaz, onaylayınca geri alma seçeneğiyle çağrılır.
  await nav(u, "Ayarlar"); const rm = u.locator(".item", { hasText: "tamamen kaldır" }).locator("button"); await rm.click(); await u.click("dialog >> text=Vazgeç"); assert.equal(await called("uninstall"), 0); await rm.click(); await shot(u, "10c-kaldir"); await u.click("dialog >> text=/^Kaldır$/"); await u.waitForTimeout(100); assert.equal(await called("uninstall"), 1);
  await nav(p, "Pencereler"); await p.click("text=Tanı bilgisini kopyala"); await p.waitForTimeout(200); assert((await p.inputValue("textarea")).includes("Anka 1.3.0")); await shot(p, "8b-pencereler");
  await nav(p, "Telefon"); await p.click('[aria-label="Telefon bağlantısı"]'); await p.waitForTimeout(400); assert(await p.isVisible(".qr svg")); await shot(p, "16-telefon");
  await p.evaluate(() => { window.__LIVE__ = true; }); await nav(p, "Ana sayfa"); await p.waitForTimeout(4500); assert(+(await p.textContent(".live b")) > 380); await shot(p, "17-canli");
  // Telefon görünümü: her sayfada yatay taşma olmamalı, dokunma alanları en az 38 piksel.
  const m = await open("dark", 390, 844); await m.evaluate(() => { window.__LIVE__ = true; document.documentElement.dataset.remote = "1"; }); await m.waitForTimeout(1500);
  const tab = async t => { const b = m.locator(`#tabs >> text="${t}"`); if (await b.count()) return b.click(); await m.click('#tabs >> text="Diğer"'); await m.waitForTimeout(260); if (t === "Performans") await shot(m, "m-diger"); await m.click(`#sheet >> text="${t}"`); };
  await tab("Sorunlar"); await tab("Ana sayfa"); await m.waitForTimeout(3500); await shot(m, "m-ana");
  for (const t of ["Sorunlar", "Oyunlar", "Ekran kartı", "Performans", "Temizlik", "Uygulamalar", "Güvenlik", "Bağlantı", "Pencereler", "Yapılanlar", "Ayarlar"]) {
    await tab(t); await m.waitForTimeout(1000); await shot(m, "m-" + t.normalize("NFD").replace(/[^a-z]/gi, "").toLowerCase());
    const w = await m.evaluate(() => { const p = document.querySelector("#page"); return [p.scrollWidth, p.clientWidth, [...document.querySelectorAll("#page button,#page select")].filter(b => b.offsetHeight && b.offsetHeight < 30).length]; });
    assert(w[0] <= w[1], "telefonda taşma: " + t + w); assert.equal(w[2], 0, "küçük düğme: " + t);
  }
  const l = await open("light"); await shot(l, "11-ana-acik"); for (const [t, n] of [["Performans", "12-performans-acik"], ["Pencereler", "13-pencereler-acik"]]) { await nav(l, t); await shot(l, n); }
  const s = await open("dark", 860, 600); await nav(s, "Oyunlar"); await shot(s, "14-kucuk"); assert(!(await s.evaluate(() => { const m = document.querySelector("#page"); return m.scrollWidth > m.clientWidth; })));
  await b.close(); assert.deepEqual(errs, []); console.log("tamam");
})().catch(e => { console.error(e); process.exit(1); });
