// Derlenmiş gerçek uygulamaya bağlanıp Rust komutlarını dener. WebView2 --remote-debugging-port=9333 ile açılmış olmalı.
const { chromium } = require("playwright");
(async () => {
  let b; for (let i = 0; i < 20 && !b; i++) { b = await chromium.connectOverCDP("http://127.0.0.1:9333").catch(() => null); if (!b) await new Promise(r => setTimeout(r, 1500)); }
  if (!b) throw Error("WebView2 açılmadı");
  const p = b.contexts()[0].pages()[0]; const errs = []; p.on("pageerror", e => errs.push(e.message)); p.on("console", m => m.type() === "error" && errs.push(m.text()));
  await p.waitForSelector("h1", { timeout: 15000 });
  const inv = (c, a) => p.evaluate(([c, a]) => window.__TAURI__.core.invoke(c, a || {}).then(v => ({ ok: v }), e => ({ err: String(e) })), [c, a]);
  const show = (n, v) => console.log(n.padEnd(22), JSON.stringify(v).slice(0, 210));
  for (const [c, a] of [["live"], ["top_processes"], ["settings_get"], ["startup_list"], ["clean_scan"], ["big_files"], ["windows_list"], ["games"], ["kav_status"], ["mc_versions"], ["history"], ["vt_file", { path: "C:\\x" }], ["fps_measure", { exe: "cs2.exe", label: "a", secs: 10 }], ["trash", { path: "C:\\windows\\win.ini" }], ["open_known", { key: "calc.exe" }], ["kav_scan", { kind: "quick", path: "" }]]) show(c, await inv(c, a));
  for (const id of ["game-dvr", "windowed-opt", "suggestions", "mouse-accel"]) {
    const st = async () => (await inv("tweak_list")).ok.find(t => t.id === id).active;
    const a = await st(), on = await inv("tweak_set", { id, on: true }), m = await st(), off = await inv("tweak_set", { id, on: false }), z = await st();
    console.log("ayar", id, a, "->", m, "->", z, on.err || "", off.err || "");
  }
  for (const t of ["Performans", "Oyunlar", "Temizlik", "Uygulamalar", "Güvenlik", "Pencereler", "Yapılanlar", "Ayarlar"]) { await p.click(`#links >> text="${t}"`); await p.waitForTimeout(500); console.log("sayfa", t, "|", await p.textContent("h1"), "|", (await p.textContent("#page")).length); }
  console.log("hatalar", errs);
  await b.close();
})().catch(e => { console.error("HATA", e.message); process.exit(1); });
