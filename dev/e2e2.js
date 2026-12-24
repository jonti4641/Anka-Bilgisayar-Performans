const { chromium } = require("playwright"), { execSync, spawn } = require("child_process"), assert = require("assert");
const S = process.env.S, x = c => execSync("DISPLAY=:77 xdotool " + c).toString(), wait = ms => new Promise(r => setTimeout(r, ms));
const shot = n => execSync(`DISPLAY=:77 import -window root ${S}/shots/${n}.png`);
const kill = n => { try { execSync(`pkill -x ${n}.exe`); } catch {} };
(async () => {
  const b = await chromium.connectOverCDP("http://127.0.0.1:9333"), p = b.contexts()[0].pages()[0];
  const inv = (c, a) => p.evaluate(([c, a]) => window.__TAURI__.core.invoke(c, a || {}).then(v => ({ ok: v }), e => ({ err: String(e) })), [c, a]);
  const run = f => spawn(S + "/w.sh", ["C:\\" + f], { detached: true, stdio: "ignore" });
  // Kaspersky
  for (const path of ["C:\\temiz klasör\\a.exe", "C:\\eicar.com"]) { const r = (await inv("kav_scan", { kind: "path", path })).ok; console.log("kav", path, r.verdict, r.detected, r.code, JSON.stringify(r.output), JSON.stringify(r.report)); }
  const t0 = Date.now(), full = inv("kav_scan", { kind: "full", path: "" }); await wait(1500); console.log("ikinci tarama:", (await inv("kav_scan", { kind: "quick", path: "" })).err); await inv("kav_cancel"); console.log("durdur:", (await full).ok.verdict, Date.now() - t0 < 15000);
  // Pencere
  await inv("window_cmd", { cmd: "min" }); run("robloxtest.exe"); await wait(2500); shot("w1-once");
  await inv("frameless_set", { enabled: true, scope: "all", style: "full", reveal: false }); await wait(1500); shot("w2-sonra");
  const st = async () => ((await inv("windows_list")).ok.find(w => w.exe === "robloxtest.exe") || {}).state; console.log("durum", await st());
  // İçerik alanı (ekrana göre): spy.exe pencerenin gerçek Windows konumunu yazar.
  const geo = () => { const m = execSync(S + "/w.sh C:/spy.exe").toString().match(/icerik=(-?\d+),(-?\d+) (\d+)x(\d+)/); return { X: +m[1], Y: +m[2], WIDTH: +m[3], HEIGHT: +m[4] }; };
  let g = geo(); console.log("konum", g.X, g.Y, g.WIDTH, g.HEIGHT);
  const right = () => { g = geo(); return [+g.X + +g.WIDTH, +g.Y]; };
  let [rx, ry] = right();
  x(`mousemove ${rx - 119} ${ry + 12} mousedown 1`); await wait(150); for (let i = 1; i <= 5; i++) { x(`mousemove ${rx - 119 + 24 * i} ${ry + 12 + 16 * i}`); await wait(80); } x("mouseup 1"); await wait(1900);
  const o = g; g = geo(); console.log("sürükleme", g.X - o.X, g.Y - o.Y); shot("w3-suruklendi");
  [rx, ry] = right(); const ow = +g.WIDTH; x(`mousemove ${rx - 5} ${ry + +g.HEIGHT - 5} mousedown 1`); await wait(150); x(`mousemove ${rx + 55} ${ry + +g.HEIGHT + 35}`); await wait(150); x("mouseup 1"); await wait(1900); g = geo(); console.log("boyut", g.WIDTH - ow);
  [rx, ry] = right(); x(`mousemove ${rx - 54} ${ry + 12} click 1`); await wait(1800); shot("w4-buyuk"); g = geo(); console.log("büyüt", g.WIDTH, g.HEIGHT);
  [rx, ry] = right(); x(`mousemove ${rx - 54} ${ry + 12} click 1`); await wait(1800); g = geo(); console.log("geri", g.WIDTH, g.HEIGHT);
  await inv("frameless_rule", { exe: "robloxtest.exe", rule: "never" }); await wait(1200); console.log("dokunma ->", await st()); shot("w5-geri");
  await inv("frameless_rule", { exe: "robloxtest.exe", rule: null }); await wait(1500);
  [rx, ry] = right(); x(`mousemove ${rx - 18} ${ry + 12} click 1`); await wait(1200); console.log("kapat ->", await st());
  await inv("frameless_set", { enabled: false, scope: "all", style: "full", reveal: false });
  // Oyun Modu
  run("robloxtest.exe"); await inv("game_add", { path: "C:\\oyuntest.exe" }); await inv("game_mode", { on: true }); run("oyuntest.exe"); await wait(9000);
  console.log("oturum", JSON.stringify((await inv("live")).ok.session)); kill("oyuntest"); await wait(7000); console.log("bitti", JSON.stringify((await inv("live")).ok.session));
  console.log((await inv("history")).ok.slice(0, 6).map(h => h.title + " | " + h.detail).join("\n"));
  await inv("game_mode", { on: false }); kill("robloxtest"); await b.close();
})().catch(e => { console.error("HATA", e); process.exit(1); });
