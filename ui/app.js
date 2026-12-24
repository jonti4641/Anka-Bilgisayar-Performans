"use strict";
const T = window.__TAURI__;
const api = (cmd, args) => T.core.invoke(cmd, args || {});
const on = (topic, f) => T.event.listen(topic, e => f(e.payload));
const $ = s => document.querySelector(s);

/** DOM kurucu. Dışarıdan gelen her metin textContent ile yazılır, HTML olarak yorumlanmaz. */
function h(tag, props, ...kids) {
  const [name, ...cls] = tag.split(".");
  const el = document.createElement(name || "div");
  if (cls.length) el.className = cls.join(" ");
  for (const [k, v] of Object.entries(props || {})) {
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "html") el.innerHTML = v; // yalnızca sabit simgeler
    else if (v === true) el.setAttribute(k, "");
    else if (v !== false && v != null) el.setAttribute(k, v);
  }
  el.append(...kids.flat(9).filter(x => x != null && x !== false));
  return el;
}
const size = b => b >= 1073741824 ? (b / 1073741824).toLocaleString("tr", { maximumFractionDigits: 1 }) + " GB"
  : b >= 1048576 ? Math.round(b / 1048576).toLocaleString("tr") + " MB" : Math.ceil(b / 1024).toLocaleString("tr") + " KB";
const int = n => Math.round(n).toLocaleString("tr");
const when = t => new Date(t * 1000).toLocaleString("tr", { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
const base = p => p.split("\\").pop();
const wait = text => h("div.empty", {}, h("i.spin"), text);
const sgn = v => (v >= 0 ? "+%" : "−%") + Math.abs(v).toLocaleString("tr", { maximumFractionDigits: 0 });
const errText = e => typeof e === "string" ? e : (e && e.message) || String(e);

function toast(text, bad) {
  const t = h("div.toast" + (bad ? ".bad" : ""), {}, text);
  $("#toasts").append(t);
  setTimeout(() => t.remove(), bad ? 9000 : 4500);
}
/** Düğmeyi iş bitene kadar kilitler, hatayı gösterir. */
async function busy(btn, label, f) {
  const old = [...btn.childNodes];
  btn.disabled = true;
  if (label) btn.replaceChildren(h("i.spin"), label);
  try { return await f(); }
  catch (e) { toast(errText(e), true); }
  finally { btn.disabled = false; if (label) btn.replaceChildren(...old); }
}
function confirmBox(title, text, yes) {
  const d = $("#ask");
  return new Promise(res => {
    const no = h("button.btn", { onclick: () => d.close() }, "Vazgeç");
    d.replaceChildren(h("h3", {}, title), h("p", {}, text), h("div.row", {}, no, h("button.btn.go", { onclick: () => d.close("ok") }, yes)));
    d.returnValue = "";
    d.onclose = () => res(d.returnValue === "ok");
    d.showModal();
    no.focus();
  });
}
function sw(on, label, change) {
  const b = h("button.sw", { role: "switch", "aria-checked": String(!!on), "aria-label": label });
  b.onclick = async () => {
    const next = b.getAttribute("aria-checked") !== "true";
    b.disabled = true;
    try { if (await change(next) !== false) b.setAttribute("aria-checked", String(next)); }
    catch (e) { toast(errText(e), true); }
    b.disabled = false;
  };
  return b;
}
function seg(options, value, change) {
  const el = h("div.seg", { role: "group" });
  const paint = v => el.replaceChildren(...options.map(([k, t]) => h("button", { "aria-pressed": String(k === v), onclick: () => { paint(k); change(k); } }, t)));
  paint(value);
  return el;
}
const head = (title, lead) => [h("h1", {}, title), h("p.lead", {}, lead)];
const item = (t, d, ...right) => h("div.item", {}, h("div.grow", {}, h("div.t", {}, t), d && h("div.d", {}, d)), right);

const ICON = {
  phone: "M6 2h8a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1ZM9 15.5h2", more: "M4 10h.01M10 10h.01M16 10h.01",
  home: "M3 9.5 10 3l7 6.5V17h-5v-4H8v4H3z", scan: "M2 10h4l2-5 4 10 2-5h4", perf: "M3 14a7 7 0 1 1 14 0M10 14l4-5", game: "M6 7h8a4 4 0 0 1 4 4.5c0 4-3 4.5-5 1.5H7c-2 3-5 2.5-5-1.5A4 4 0 0 1 6 7ZM6 9v3M4.5 10.5h3M14 10.5h.01",
  gpu: "M2 5h15v9H2zM5 14v2.5M8 14v2.5M9.5 12a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5ZM2 3v2",
  clean: "M4 6h12M8 6V3h4v3M5.5 6l1 11h7l1-11", apps: "M3 3h6v6H3zM11 3h6v6h-6zM3 11h6v6H3zM11 11h6v6h-6z", security: "M10 2l7 3v5c0 4-3 6.5-7 8-4-1.5-7-4-7-8V5z",
  net: "M2 8a12 12 0 0 1 16 0M5 11a7.5 7.5 0 0 1 10 0M8 14a3 3 0 0 1 4 0M10 16.5h.01",
  windows: "M2 4h16v12H2zM11 4v3h7", history: "M4 10a6 6 0 1 0 2-4.5L4 7M4 3.5V7h3.5M10 7v3.5l2.5 1.5", settings: "M3 6h8M15 6h2M3 14h2M9 14h8M11 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0M5 14a2 2 0 1 0 4 0 2 2 0 1 0-4 0",
};
const PAGES = [["home", "Ana sayfa"], ["scan", "Sorunlar"], ["perf", "Performans"], ["game", "Oyunlar"], ["gpu", "Ekran kartı"], ["clean", "Temizlik"], ["apps", "Uygulamalar"], ["security", "Güvenlik"], ["net", "Bağlantı"], ["windows", "Pencereler"], ["phone", "Telefon"], null, ["history", "Yapılanlar"], ["settings", "Ayarlar"]];
const REMOTE = document.documentElement.dataset.remote === "1";
const S = { page: "", scan: null, log: [], vt: null, live: [] };

function rail() {
  const old = $("#links .ink"), ink = old || h("span.ink", { "aria-hidden": "true" });
  $("#links").replaceChildren(ink, ...PAGES.filter(p => !(REMOTE && p && p[0] === "phone")).map(p => p ? h("button", { "aria-current": S.page === p[0] && "page", onclick: () => go(p[0]) },
    h("span", { html: `<svg viewBox="0 0 20 20"><path d="${ICON[p[0]]}"/></svg>`, style: "display:contents" }), p[1],
    p[0] === "scan" && S.scan && S.scan.findings.length > 0 && h("span.n", {}, String(S.scan.findings.length))) : h("hr")));
  drawTabs();
  const cur = $("#links [aria-current]");
  if (cur) ink.style.transform = `translateY(${cur.offsetTop}px)`;
}
/** Telefonda altta sekme çubuğu; geri kalan sayfalar "Diğer" altında. */
const TABS = ["home", "scan", "game", "gpu"];
function drawTabs() {
  const icon = k => h("span", { html: `<svg viewBox="0 0 20 20"><path d="${ICON[k]}"/></svg>` });
  const sheet = $("#sheet"), close = () => { sheet.hidden = true; };
  $("#tabs").replaceChildren(...TABS.map(k => h("button", { "aria-current": S.page === k && "page", onclick: () => { close(); go(k); } }, icon(k), PAGES.find(p => p && p[0] === k)[1])),
    h("button", { "aria-current": !TABS.includes(S.page) && "page", onclick: () => { sheet.hidden = !sheet.hidden; } }, icon("more"), "Diğer"));
  sheet.replaceChildren(...PAGES.filter(p => p && !TABS.includes(p[0]) && !(REMOTE && p[0] === "phone")).map(p => h("button", { "aria-current": S.page === p[0] && "page", onclick: () => { close(); go(p[0]); } }, icon(p[0]), p[1])));
}
let turn = 0;
async function go(page, focus) {
  const order = PAGES.filter(Boolean).map(p => p[0]);
  $("#page").style.setProperty("--dir", order.indexOf(page) >= order.indexOf(S.page) ? "1" : "-1");
  S.page = page;
  const my = ++turn;
  rail();
  const el = $("#page");
  el.className = "";
  el.scrollTop = 0;
  const body = [];
  /** Sayfa bu arada değiştiyse geç gelen sonucu yazma. */
  let first = true;
  const put = (...x) => {
    if (my !== turn) return;
    el.replaceChildren(...x.flat(9).filter(Boolean));
    // Giriş hareketi sayfa başına bir kez; veri gelince içerik ikinci kez zıplamasın.
    el.classList.toggle("enter", first);
    if (first) setTimeout(() => my === turn && el.classList.remove("enter"), 900);
    first = false;
  };
  try { await VIEW[page](put, () => my === turn); } catch (e) { put(h("div.panel", {}, h("p", {}, errText(e)))); }
  if (focus && my === turn) {
    const t = document.getElementById(focus);
    if (t) { t.scrollIntoView({ block: "center" }); t.classList.add("flash"); }
  } else el.focus({ preventScroll: true });
}

// ---------- Ana sayfa ----------
const flat = s => s.toLocaleLowerCase("tr").normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/ı/g, "i");
let CMDS = [];
async function buildCommands() {
  const goTo = (t, where, words, page, id) => ({ t, where, words: flat(t + " " + words), run: () => go(page, id) });
  CMDS = [
    { ...goTo("Sorunları bul", "Sorunlar", "yavaş kasıyor donuyor tara analiz neden problem", "scan"), run: () => { S.scan = null; go("scan"); } },
    goTo("Önerilen ayarları uygula", "Performans", "hızlandır fps arttır optimize optimizasyon", "perf"),
    goTo("Başlık çubuklarını kaldır", "Pencereler", "roblox çubuk pencere düğme kapatma logo", "windows"),
    goTo("FPS ölç", "Oyunlar", "valorant minecraft roblox kaç fps test karşılaştır", "game", "olc"),
    goTo("Ekran kartı sürücü ayarları", "Ekran kartı", "amd radeon adrenalin nvidia geforce vsync chill anti-lag fps sınırı driver sürücü", "gpu"),
    goTo("Telefona bağla", "Telefon", "mobil telefon android iphone karekod qr ikinci ekran uzaktan", "phone"),
    goTo("Bağlantıyı test et", "Bağlantı", "ping gecikme lag internet modem wifi ışınlanma kayıp jitter", "net"),
    goTo("Güncelleme denetle", "Ayarlar", "yeni sürüm update versiyon", "settings"),
    goTo("Kanıtlı ayar yap", "Oyunlar", "dene ölç otomatik fps arttır optimize", "game", "kanit"),
    goTo("Minecraft'ı hızlandır", "Oyunlar", "sodium fabric mod fps", "game", "mc"),
    goTo("Oyun Modu", "Oyunlar", "oyun arka plan kıs fps", "game"),
    goTo("Gereksiz dosyaları bul", "Temizlik", "temizle sil disk yer aç çöp önbellek cache", "clean"),
    goTo("Büyük dosyaları göster", "Temizlik", "disk dolu yer kaplayan indirilenler", "clean", "buyuk"),
    goTo("Başlangıçta açılanlar", "Uygulamalar", "açılış yavaş startup otomatik", "apps", "baslangic"),
    goTo("Kaspersky ile tara", "Güvenlik", "virüs antivirüs güvenlik tarama", "security"),
    goTo("Dosyayı VirusTotal'da sorgula", "Güvenlik", "virüs total exe zararlı kontrol link adres", "security", "vt"),
    goTo("Yapılanları geri al", "Yapılanlar", "undo eski geçmiş", "history"),
    goTo("Tema değiştir", "Ayarlar", "karanlık koyu açık tema renk dracula nord animasyon", "settings"),
  ];
  try {
    for (const t of await api("tweak_list")) CMDS.push(goTo(t.title, "Performans", t.what, "perf", "t-" + t.id));
  } catch { /* arama kısa listeyle de çalışır */ }
  for (const [n, w] of [["Microsoft Edge", "tarayıcı"], ["OneDrive", "bulut"], ["Kamera", "camera"], ["Copilot", "yapay zeka"], ["Teams", ""], ["Clipchamp", "video"], ["Xbox Game Bar", "kayıt"]])
    CMDS.push(goTo(n + " kaldır", "Uygulamalar", w + " sil", "apps"));
}
function search(q) {
  const ws = flat(q).split(/\s+/).filter(Boolean);
  if (!ws.length) return CMDS.slice(0, 6);
  const score = c => { let s = 0; const t = flat(c.t); for (const w of ws) { if (t.includes(w)) s += 3; else if (c.words.includes(w)) s += 1; else return 0; } return s; };
  return CMDS.map(c => [score(c), c]).filter(x => x[0]).sort((a, b) => b[0] - a[0]).slice(0, 7).map(x => x[1]);
}
function askBox() {
  const input = h("input", { type: "text", placeholder: "Ne yapalım? “Edge kaldır”, “fps”, “disk doldu”…", "aria-label": "Komut ara", role: "combobox", "aria-expanded": "false", autocomplete: "off", spellcheck: "false" });
  const list = h("ul", { role: "listbox", hidden: true });
  let hits = [], cur = 0;
  const draw = () => {
    list.replaceChildren(...(hits.length ? hits.map((c, i) => h("li", { role: "option", "aria-selected": String(i === cur), onmousedown: e => { e.preventDefault(); c.run(); }, onmousemove: () => { if (cur !== i) { cur = i; draw(); } } }, h("span", {}, c.t), h("span", {}, c.where)))
      : [h("li", {}, h("span.dim", {}, "Buna uyan bir şey yok. Daha kısa yazmayı dene."))]));
    list.hidden = false;
    input.setAttribute("aria-expanded", "true");
  };
  const upd = () => { hits = search(input.value); cur = 0; draw(); };
  input.oninput = upd;
  input.onfocus = () => input.value && upd();
  input.onblur = () => { list.hidden = true; };
  input.onkeydown = e => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); if (list.hidden) return upd(); cur = (cur + (e.key === "ArrowDown" ? 1 : hits.length - 1)) % (hits.length || 1); draw(); }
    else if (e.key === "Enter") (hits[cur] || search(input.value)[0])?.run();
    else if (e.key === "Escape") list.hidden = true;
  };
  return h("div.ask", {}, h("span", { html: "" }), input, list);
}
function spark(vals) {
  // Geçmiş dolana kadar sol taraf ilk değerle uzatılır; kenar çizgileri görünmesin diye yol kutunun dışına taşar.
  const v = [...Array(60 - vals.length).fill(vals[0]), ...vals];
  const y = v.map(x => (39 - x * 0.36).toFixed(1));
  return `M-2 44L-2 ${y[0]}L` + y.map((q, i) => `${(100 * i / 59).toFixed(1)} ${q}`).join("L") + `L102 ${y[59]}L102 44Z`;
}
/** Sayıyı eski değerinden yenisine akıtır. */
function count(el, to, fmt) {
  const from = +(el.dataset.v || 0);
  el.dataset.v = to;
  if (document.documentElement.dataset.anim === "off" || document.hidden || Math.abs(to - from) < 1) { el.textContent = fmt(to); return; }
  const t0 = performance.now(), my = el.count = (el.count || 0) + 1;
  requestAnimationFrame(function step(t) {
    if (el.count !== my) return;
    const p = Math.min(1, Math.max(0, (t - t0) / 600)), e = 1 - (1 - p) ** 3;
    el.textContent = fmt(from + (to - from) * e);
    if (p < 1) requestAnimationFrame(step);
  });
}
const meters = {};
function meter(key, name) {
  const b = h("b", {}, "–"), sub = h("span.dim.sm", {}, "");
  const g = h("div", { html: '<svg viewBox="0 0 100 40" preserveAspectRatio="none" aria-hidden="true"><path/></svg>' });
  meters[key] = { b, sub, path: g.querySelector("path") };
  return h("div.meter", {}, h("div.row", {}, h("span.sm.grow", {}, name), sub), b, g);
}
async function tick() {
  if (document.hidden) return;
  let l;
  try { l = await api("live"); } catch { return; }
  S.live.push(l);
  if (S.live.length > 60) S.live.shift();
  const s = $("#session");
  s.hidden = !l.session;
  if (l.session) s.textContent = `${l.session.game} açık. ${l.session.count} arka plan süreci kısıldı.`;
  if (S.page !== "home") return;
  const set = (k, val, sub, f) => { const m = meters[k]; if (!m) return; if (val == null) m.b.textContent = "–"; else count(m.b, val, v => "%" + int(v)); m.sub.textContent = sub; m.path.setAttribute("d", spark(S.live.map(f))); };
  set("cpu", l.cpu, "", x => x.cpu);
  set("gpu", l.gpu, "", x => x.gpu || 0);
  set("ram", 100 * l.ram_used / l.ram_total, `${size(l.ram_used)} / ${size(l.ram_total)}`, x => 100 * x.ram_used / x.ram_total);
}
/** Oyun açıksa anlık FPS. Yalnızca ana sayfa görünürken ölçülür. */
function liveCard(alive) {
  const fps = h("b", {}, "–"), low = h("b", {}, "–"), name = h("span.t"), path = h("div.livegraph", { html: '<svg viewBox="0 0 100 40" preserveAspectRatio="none" aria-hidden="true"><path/></svg>' });
  const card = h("section.live", { hidden: true, "aria-label": "Canlı FPS" }, h("div.row", {}, h("i.pulse"), name), h("div.livenums", {}, h("div", {}, fps, h("span", {}, "FPS")), h("div", {}, low, h("span", {}, "En düşük %1"))), path);
  const hist = [];
  (async function loop() {
    if (!alive()) return;
    if (!document.hidden) {
      const v = await api("live_fps").catch(() => null);
      if (!alive()) return;
      card.hidden = !v;
      if (v) {
        name.textContent = v.fps ? v.game : `${v.game} ölçülüyor…`;
        if (v.fps) {
          count(fps, v.fps, int); count(low, v.low1, int);
          hist.push(v.fps); if (hist.length > 60) hist.shift();
          const max = Math.max(...hist) * 1.05;
          path.querySelector("path").setAttribute("d", spark(hist.map(x => 100 * x / max)));
        }
      } else hist.length = 0;
      setTimeout(loop, v ? 1000 : 5000);
    } else setTimeout(loop, 2000);
  })();
  return card;
}
async function drawTop(alive) {
  const box = h("div.list", {}, wait("Ölçülüyor…"));
  const upd = async () => {
    const t = await api("top_processes");
    box.replaceChildren(...t.slice(0, 5).map(p => h("div.item", {}, h("div.grow.trunc", {}, p.exe, p.count > 1 && h("span.dim", {}, `  ${p.count} süreç`)),
      h("span.dim.num", { style: "width:90px;text-align:right" }, size(p.mem)), h("span.num", { style: "width:60px;text-align:right" }, "%" + int(p.cpu)))));
  };
  await api("top_processes"); // ilk okuma yalnızca başlangıç noktasıdır
  setTimeout(async function loop() { if (!alive()) return; if (!document.hidden) await upd().catch(() => {}); setTimeout(loop, 4000); }, 1200);
  return box;
}

const VIEW = {
  async home(put, alive) {
    const hr = new Date().getHours();
    const hi = hr < 5 ? "İyi geceler" : hr < 12 ? "Günaydın" : hr < 18 ? "İyi günler" : "İyi akşamlar";
    const n = S.scan && S.scan.findings.length;
    const lead = !S.scan ? "Bilgisayarını tarayayım, nerede zorlandığını birlikte görelim." : n ? `Son taramada ${n} konu bulundu.` : "Son taramada sorun çıkmadı.";
    $("#page").classList.add("home");
    const box = askBox();
    box.firstChild.replaceWith(h("span", { html: '<svg viewBox="0 0 18 18"><circle cx="8" cy="8" r="5.5"/><path d="M12.200 12.200 16 16"/></svg>', style: "display:contents" }));
    const svg = box.querySelector("svg"); box.prepend(svg);
    put(h("h1", {}, S.me ? `${hi}, ${S.me.name}` : hi), h("p.lead", {}, lead), box,
      h("div.chips", {},
        h("button.btn.go", { onclick: () => { S.scan = null; go("scan"); } }, "Sorunları bul"),
        h("button.btn", { onclick: () => go("perf") }, "Performansı arttır"),
        h("button.btn", { onclick: () => go("clean") }, "Gereksiz dosyalar"),
        h("button.btn", { onclick: () => go("security") }, "Dosya tara")),
      liveCard(alive),
      h("div.meters", {}, meter("cpu", "İşlemci"), meter("gpu", "Ekran kartı"), meter("ram", "Bellek")),
      h("h2", {}, "En çok yoranlar"), await drawTop(alive));
    tick();
  },

  async scan(put) {
    const again = h("button.btn", { onclick: () => { S.scan = null; go("scan"); } }, "Yeniden tara");
    if (!S.scan) {
      put(head("Sorunlar", "Diskler, bellek, ekran, sürücüler ve Windows kayıtları inceleniyor. Yarım dakika sürebilir."), h("div.panel", {}, wait("Bakılıyor…")));
      S.scan = await api("diagnose");
      rail();
      if (S.page !== "scan") return;
    }
    const { info: i, findings: f } = S.scan;
    const act = x => {
      if (!x.action) return null;
      const b = h("button.btn.s", {}, x.action_label);
      b.onclick = () => x.action.startsWith("tweak:") ? busy(b, "", async () => { await api("tweak_set", { id: x.action.slice(6), on: true }); toast("Uygulandı. Yapılanlar sayfasından geri alabilirsin."); b.replaceWith(h("span.tag.ok", {}, "Yapıldı")); })
        : x.action.startsWith("ms-settings") || x.action === "devmgmt" ? api("open_known", { key: x.action }).catch(e => toast(errText(e), true)) : go(x.action);
      return b;
    };
    const cls = { "kritik": "bad", "uyarı": "warn", "öneri": "" };
    const arr = v => Array.isArray(v) ? v : v ? [v] : [];
    const ram = arr(i.ram), hw = [
      ["Windows", i.os && `${i.os} (${i.build})`], ["İşlemci", i.cpu && `${i.cpu}, ${i.cores} çekirdek`],
      ["Ekran kartı", arr(i.gpus).map(g => g.name).join(", ")],
      ["Bellek", ram.length && `${size(ram.reduce((a, r) => a + r.size, 0))}, ${ram.length} modül, ${ram[0].now} MT/s`],
      ["Ekran", arr(i.displays).map(d => `${d.w}×${d.h} ${d.hz} Hz${d.primary && arr(i.displays).length > 1 ? " (ana)" : ""}`).join(", ")],
      ["Diskler", arr(i.disks).map(d => `${d.name} (${d.media})`).join(", ")],
      ["Antivirüs", arr(i.av).map(a => a.name).join(", ")]].filter(x => x[1]);
    put(head("Sorunlar", f.length ? "Önemliden önemsize doğru. Neyin neden sorun olduğunu altında okuyabilirsin." : "Bilgisayarında dikkat çeken bir sorun bulunmadı."),
      !i.probe_ok && h("div.panel", {}, h("p", {}, "Windows bazı bilgileri vermedi, tarama eksik olabilir."), h("p.dim.sm.sel", {}, i.probe_error || "")),
      f.length > 0 && h("div.list", {}, f.map(x => h("div.item.top", {}, h("div.lvl", {}, h("span.tag." + (cls[x.level] || "x"), {}, x.level[0].toLocaleUpperCase("tr") + x.level.slice(1))), h("div.grow", {}, h("div.t", {}, x.title), h("div.d", {}, x.detail)), act(x)))),
      h("div.row", { style: "margin-top:14px" }, again),
      hw.length > 0 && [h("h2", {}, "Bilgisayarın"), h("div.panel", {}, h("dl.kv", { style: "margin:0" }, hw.map(([a, b]) => [h("dt", {}, a), h("dd", {}, b)])))]);
  },

  async perf(put) {
    put(head("Performans", "Yükleniyor…"));
    const list = await api("tweak_list");
    const left = list.filter(t => t.recommended && !t.active);
    const imp = { "yüksek": "Etkisi yüksek", "orta": "Etkisi orta", "düşük": "Etkisi düşük", "yok": "FPS'e etkisi yok" };
    const toggle = t => sw(t.active, t.title, async on => {
      if (on && t.warn && !await confirmBox(t.title, t.warn, "Yine de uygula")) return false;
      await api("tweak_set", { id: t.id, on });
      toast((on ? "Uygulandı." : "Eski hâline döndü.") + (t.reboot ? " Bilgisayarı yeniden başlatınca etkinleşir." : ""));
    });
    const rec = h("button.btn.go", { disabled: !left.length }, left.length ? `Önerilen ${left.length} ayarı uygula` : "Önerilenlerin hepsi açık");
    rec.onclick = () => busy(rec, "Uygulanıyor…", async () => {
      const r = await api("tweak_recommended");
      toast(`${r.applied.length} ayar uygulandı.` + (r.reboot ? " Bilgisayarı yeniden başlat." : ""));
      if (r.errors.length) toast(r.errors.join("\n"), true);
      go("perf");
    });
    const rp = h("button.btn", {}, "Geri yükleme noktası oluştur");
    rp.onclick = () => busy(rp, "Oluşturuluyor…", async () => { await api("restore_point"); toast("Geri yükleme noktası hazır."); });
    put(head("Performans", "Her ayarın ne yaptığı altında yazar. Eski değer saklanır, düğmeyi kapatınca geri gelir. Gerçekten kazandırdı mı? Oyunlar sayfasında ölç."),
      h("div.row", {}, rec, rp),
      [...new Set(list.map(t => t.group))].map(g => [h("h2", {}, g === "FPS" ? "Oyun ve FPS" : g), h("div.list", {}, list.filter(t => t.group === g).map(t =>
        h("div.item.top", { id: "t-" + t.id }, h("div.grow", {}, h("div.row", {}, h("span.t", {}, t.title), t.risk === "riskli" && h("span.tag.bad", {}, "Riskli"), t.reboot && h("span.tag", {}, "Yeniden başlatma ister")),
          h("div.d", {}, t.what), t.warn && h("div.w", {}, t.warn)), h("span.sm.dim", { style: "white-space:nowrap;padding-top:2px" }, imp[t.impact]), toggle(t))))]));
  },

  async game(put, alive) {
    put(head("Oyunlar", "Yükleniyor…"));
    const d = await api("games");
    const label = h("input", { type: "text", value: d.measures.length ? "sonra" : "önce", "aria-label": "Ölçüm adı", style: "width:150px", maxlength: "40" });
    const sel = h("select", { "aria-label": "Oyun" }, d.games.map(g => h("option", { value: g.exe, selected: g.running }, g.name)));
    const mb = h("button.btn.go", {}, "30 saniye ölç");
    mb.onclick = () => busy(mb, "Ölçülüyor, oyuna dön…", async () => {
      const m = await api("fps_measure", { exe: sel.value, label: label.value || "ölçüm", secs: 30 });
      toast(`${int(m.fps)} FPS, en düşük %1: ${int(m.low1)} FPS`);
      if (alive()) go("game", "olc");
    });
    const by = {};
    d.measures.forEach(m => (by[m.game] ||= []).push(m));
    const chart = Object.entries(by).map(([g, ms]) => {
      const v = ms.slice(-6), first = v[0], max = Math.max(...v.map(m => m.fps)), last = v[v.length - 1];
      const lim = {
        gpu: "Sınırı ekran kartı koyuyor. Çözünürlüğü veya gölgeleri düşürmek Windows ayarlarından daha çok kazandırır.",
        cpu: "Sınırı işlemci koyuyor. Arka planı kısmak, RAM'i tam hızında çalıştırmak ve güç planı işe yarar.",
        cap: last.other ? `Oyun ${int(last.hz)} Hz'lik ${last.screen}da ama FPS diğer ekranının hızına (${int(last.cap)}) takılı. Oyunu pencere yerine tam ekran yap. Sürmezse Windows'ta 240 Hz'lik ekranı ana ekran seç ya da oynarken diğer ekranı kapatıp dene.`.replace("240", int(last.hz)) : `FPS ${int(last.cap)} sınırına takılı, ekran kartın boşta bekliyor. Bu sınır kalkmadan hiçbir ayar ortalamayı yükseltemez.`,
      }[last.limit];
      const pct = (a, b, lim) => { const p = 100 * (a / b - 1); return h("span.num.sm" + (Math.abs(p) >= lim ? "" : ".dim"), { style: Math.abs(p) >= lim ? `color:var(--${p > 0 ? "ok" : "bad"})` : "" }, (p >= 0 ? "+%" : "−%") + Math.abs(p).toLocaleString("tr", { maximumFractionDigits: Math.abs(p) < 10 ? 1 : 0 })); };
      return [h("div.row", { style: "margin:20px 0 10px" }, h("span.t", {}, g), last.hz > 0 && h("span.tag", {}, `Ölçülen: ${last.screen}, ${int(last.hz)} Hz`)), h("div.fps", {},
        h("span"), h("span"), h("span.dim.sm", {}, "Ortalama"), h("span.dim.sm", {}, "En düşük %1"),
        v.map((m, i) => [h("div.trunc", { title: when(m.time) }, m.label), h("div.bar", {}, h("i", { style: `width:${100 * m.fps / max}%` }), h("i", { style: `width:${100 * m.low1 / max}%` })),
          h("div.num", {}, h("b", {}, int(m.fps)), " ", i > 0 && pct(m.fps, first.fps, 3)), h("div.num", {}, h("b", {}, int(m.low1)), " ", i > 0 && pct(m.low1, first.low1, 8))])),
      lim && h("p.sm" + (last.limit === "cap" ? "" : ".dim"), { style: "margin-top:12px" }, lim),
      last.limit === "cap" && h("div.row", { style: "margin-top:10px" }, h("button.btn.s", { onclick: () => go("gpu") }, "Sürücü sınırlarını kontrol et"), h("span.dim.sm", {}, /roblox/i.test(g) ? "Roblox'ta da: Esc > Ayarlar > Maksimum kare hızı > 240" : "Oyunun kendi ayarında VSync ve FPS sınırına da bak."))];
    });
    const prove = h("button.btn.go", {}, "Dene ve kanıtla");
    const pout = h("div"), pstop = h("button.btn", { hidden: true, onclick: () => api("prove_cancel") }, "Durdur");
    prove.onclick = () => busy(prove, "Deneniyor…", async () => {
      const un = await on("prove", p => pout.replaceChildren(h("p.sm", { style: "margin-top:12px" }, h("i.spin"), `${p.step} / ${p.total}: ${p.title} ${p.on ? "açık" : "kapalı"} ölçülüyor`)));
      pstop.hidden = false;
      pout.replaceChildren(h("p.sm", { style: "margin-top:12px" }, "Şimdi oyuna dön ve aynı yerde oyna."));
      try {
        const r = await api("prove", { exe: psel.value });
        S.proof = { exe: psel.value, results: r.results };
        if (alive()) go("game", "kanit");
      } catch (e) { pout.replaceChildren(); throw e; }
      finally { un(); pstop.hidden = true; }
    });
    const psel = h("select", { "aria-label": "Denenecek oyun" }, d.games.map(g => h("option", { value: g.exe, selected: S.proof ? S.proof.exe === g.exe : g.running }, g.name)));
    const sg = v => (v >= 0 ? "+%" : "−%") + Math.abs(v).toLocaleString("tr", { maximumFractionDigits: 1 });
    if (S.proof) pout.append(h("div.list", { style: "margin-top:14px" }, S.proof.results.map(r => h("div.item", {}, h("div.grow", {}, h("div.t", {}, r.title), h("div.d", {}, r.skipped ? `Bu bilgisayarda değiştirilemedi: ${r.skipped}` : `Ortalama ${int(r.before)} → ${int(r.after)} FPS (${sg(r.fps)}), en düşük %1 ${sg(r.low1)}. Oyunun kendi oynaması %${r.noise.toLocaleString("tr", { maximumFractionDigits: 1 })}.`)), h("span.tag." + (r.keep ? "ok" : "x"), {}, r.skipped ? "Denenemedi" : r.keep ? "Kazandırdı, bırakıldı" : "Kazandırmadı, geri alındı")))),
      S.proof.results.some(r => r.cap > 0) ? h("p.sm", { style: "margin-top:12px" }, `FPS ${int(Math.max(...S.proof.results.map(r => r.cap || 0)))} sınırına takılıyken ortalama yükselemez. Ekran kartı sayfasındaki önerilenleri uygula, oyunu yeniden başlat ve tekrar dene.`) : "");
    const mc = h("div.panel", { id: "mc" }, h("div.t", {}, "Minecraft Java"), h("p.dim.sm", {}, "Oyunun çizim motorunu Sodium ile değiştirir. FPS'i Windows ayarlarının hiçbirinin yapamayacağı kadar arttırabilir. Dünyaların ve mevcut modların yerinde kalır, başlatıcıya yeni bir profil eklenir."),
      h("div.row", { style: "margin-top:14px" }, h("button.btn", { onclick: async e => { const b = e.target; await busy(b, "Sürümler alınıyor…", async () => {
        const v = await api("mc_versions");
        const s = h("select", { "aria-label": "Minecraft sürümü" }, v.versions.map(x => h("option", { value: x, selected: x === v.versions.find(y => v.installed.includes(y)) }, x)));
        const ib = h("button.btn.go", {}, "Kur");
        const st = h("span.dim.sm", {}, `Oyuna ${v.ram} GB bellek ayrılacak.`);
        ib.onclick = () => busy(ib, "Kuruluyor…", async () => { const un = await on("mc", p => { st.textContent = p.stage + "…"; }); try { const r = await api("mc_install", { version: s.value });
          st.textContent = `Hazır. Başlatıcıda “${r.profile}” profilini seç.` + (r.skipped.length ? ` Bu sürümü henüz desteklemediği için atlanan: ${r.skipped.join(", ")}.` : ""); } finally { un(); } });
        b.parentNode.replaceChildren(s, ib, st); }); } }, "Sürümü seç ve hızlandır")));
    put(head("Oyunlar", "Anka kaç FPS kazandıracağını önceden söyleyemez; bu, bilgisayarına bağlıdır. Onun yerine gerçek değeri ölçer, önceyi ve sonrayı yan yana koyar."),
      h("div.list", {}, h("div.item", {}, h("div.grow", {}, h("div.t", {}, "Oyun Modu"), h("div.d", {}, "Listedeki bir oyun açılınca arka plandaki uygulamaları kısar, güç planını yükseltir. Oyun kapanınca hepsini geri alır. Discord, Spotify, OBS ve Kaspersky kısılmaz.")),
        sw(d.mode, "Oyun Modu", async v => { await api("game_mode", { on: v }); toast(v ? "Açık. Pencereyi kapatsan da saat yanındaki simgede çalışır." : "Kapatıldı."); }))),
      h("h2", { id: "kanit" }, "Kanıtlı ayar", h("small", {}, "2-3 dakika")), h("div.panel", {}, h("p.dim.sm", {}, "Anka ayarları sen oynarken tek tek açıp kapatır, her seferinde gerçek FPS'i ölçer. Yalnızca ölçülebilir kazanç vereni bırakır, vermeyeni geri alır. Oyunda sakin bir yerde ol ve süre boyunca aynı şeyi yap."),
        h("div.row", { style: "margin-top:14px" }, psel, prove, pstop), pout),
      h("h2", {}, "Nöbetçi"), h("div.list", {}, h("div.item", {}, h("div.grow", {}, h("div.t", {}, "Oyunlarımı izle"), h("div.d", {}, "Oyun Modu açıkken her oyunun ortasında 20 saniye sessizce ölçer. Oyun kendi normalinin altına düşerse haber verir ve o arada bilgisayarda neyin değiştiğini söyler: sürücü, Windows güncellemesi, yeni başlangıç programı.")), sw(d.guard, "Nöbetçi", v => api("settings_set", { guard: v }))),
        d.watch.map(w => h("div.item.top", {}, h("div.grow", {}, h("div.row", {}, h("span.t", {}, w.game), w.alert ? h("span.tag.bad", {}, "Normalden yavaş") : h("span.tag" + (w.count > 3 ? ".ok" : ".x"), {}, w.count > 3 ? "Normal" : `Öğreniyor, ${w.count} / 3`)),
          h("div.d", {}, w.alert ? `Alıştığın ${int(w.alert.usual)} FPS, son oyunda ${int(w.fps)} (${sgn(w.alert.fps)}), takılma ölçüsü ${sgn(w.alert.low1)}.` : `Son oyunda ${int(w.fps)} FPS, en düşük %1 ${int(w.low1)}.`),
          w.alert && h("div.w", {}, w.alert.changes.length ? "Bu arada değişenler: " + w.alert.changes.join("; ") + "." : "Sürücü, Windows ve başlangıç programlarında değişiklik yok. Oyunun kendi güncellemesi, ısınma ya da arka planda çalışan bir program olabilir.")),
          w.alert && h("button.btn.s", { title: "Bu değeri yeni normal say", onclick: async () => { await api("guard_accept", { game: w.game }); go("game"); } }, "Sıfırla")))),
      h("h2", { id: "olc" }, "Elle FPS ölçümü"), h("div.panel", {}, h("p.dim.sm", {}, "Oyunda aynı yere geç, “önce” diye ölç. Ayarları uygula, aynı yerde “sonra” diye bir daha ölç. Ortalamada %3'ten, en düşük %1'de %8'den küçük farklar ölçüm oynamasıdır."),
        h("div.row", { style: "margin-top:14px" }, sel, label, mb), chart,
        chart.length > 0 && h("div.key", {}, h("span", {}, h("i.l"), "Ortalama"), h("span", {}, h("i"), "En düşük %1 (takılma hissi)"))),
      h("h2", {}, "Oyuna özel"), mc,
      h("div.panel", {}, h("div.t", {}, "Valorant"), h("p.dim.sm", {}, "Oyun içi Video ayarlarında: Çoklu iş parçacıklı işleme açık, Malzeme / Doku / Ayrıntı kalitesi Düşük, VSync kapalı. NVIDIA kartın varsa Reflex açık. Vanguard oyunun sürecini koruduğu için Anka Valorant'a hiç dokunmaz, yalnızca etrafını boşaltır.")),
      h("h2", {}, "Oyun listesi"), h("div.list", {}, d.games.map(g => h("div.item", {}, h("div.grow", {}, h("div.row", {}, h("span.t", {}, g.name), g.running && h("span.tag.ok", {}, "Açık")), h("div.d.trunc", {}, g.exe)),
        g.path && h("label.row.sm.dim", { title: "İki ekran kartlı dizüstülerde oyunu güçlü karta zorlar" }, "Güçlü ekran kartı", sw(g.gpu, g.name + " güçlü ekran kartı", v => api("game_gpu", { exe: g.exe, on: v }))),
        h("button.btn.s.plain", { onclick: async () => { await api("game_drop", { exe: g.exe }); go("game"); } }, "Çıkar")))),
      h("div.row", { style: "margin-top:14px" }, h("button.btn", { onclick: async () => { const p = await api("pick", { folder: false, exe: true }); if (p) { await api("game_add", { path: p }).catch(e => toast(errText(e), true)); go("game"); } } }, "Oyun ekle")));
  },

  async gpu(put) {
    put(head("Ekran kartı", "Sürücü ayarları okunuyor…"));
    const d = await api("gpu_list");
    if (!d.cards.length) return put(head("Ekran kartı", "Sürücüye ulaşılamadı."), h("div.panel", {}, h("p", {}, "AMD kartın varsa AMD Software: Adrenalin Edition'ın tam sürümü, NVIDIA kartın varsa güncel sürücü kurulu olmalı."), h("p.dim.sm", { style: "margin-top:6px" }, "Windows Update'in kurduğu temel sürücü bu ayarları sunmaz. Kurduktan sonra bu sayfayı yeniden aç.")));
    const cap = d.items.filter(x => x.capping), left = d.items.filter(x => !x.best);
    const rec = h("button.btn.go", { disabled: !left.length }, left.length ? `Önerilen ${left.length} ayarı uygula` : "Önerilenlerin hepsi uygulanmış");
    rec.onclick = () => busy(rec, "Uygulanıyor…", async () => {
      const r = await api("gpu_recommended");
      toast(`${r.applied.length} sürücü ayarı uygulandı. Açık oyunu yeniden başlat.`);
      if (r.errors.length) toast(r.errors.join("\n"), true);
      go("gpu");
    });
    const un = d.undo && h("button.btn", {}, "Hepsini geri al");
    if (un) un.onclick = () => busy(un, "Geri alınıyor…", async () => { await api("tweak_set", { id: "gpu", on: false }); toast("Sürücü ayarları eski hâline döndü."); go("gpu"); });
    put(head("Ekran kartı", "Ayarlar doğrudan " + [...new Set(d.cards.map(c => c.vendor))].join(" ve ") + " sürücüsüne yazılır, sürücünün kendi uygulamasında da görünür. Bütün oyunları etkiler."),
      cap.length > 0 && h("div.panel", { style: "margin-bottom:14px" }, h("div.row", {}, h("span.tag.warn", {}, "FPS sınırlı"), h("span.t", {}, "Sürücün FPS'ini tutuyor")), h("p.sm", { style: "margin-top:6px" }, cap.map(x => x.title + (x.detail ? ` (${x.detail})` : "")).join(", ") + " açık. Önerilenleri uygulayınca kalkar.")),
      h("div.row", {}, rec, un),
      d.cards.map(c => { const mine = d.items.filter(x => x.card === c.name); return [h("h2", {}, c.name), h("div.list", {}, mine.map(x => h("div.item.top", {}, h("div.grow", {}, h("div.row", {}, h("span.t", {}, x.title), x.capping && h("span.tag.warn", {}, x.detail || "Sınırlıyor")), h("div.d", {}, x.what)),
        h("span.sm.dim", { style: "white-space:nowrap;padding-top:2px" }, x.rec == null ? "Sana kalmış" : `Önerilen: ${x.rec ? "açık" : "kapalı"}`),
        (() => { const b = sw(x.on, x.title, async v => { await api("gpu_set", { id: x.id, on: v }); toast("Uygulandı. Açık oyunu yeniden başlat."); setTimeout(() => S.page === "gpu" && go("gpu"), 400); }); b.disabled = x.locked; return b; })())))]; }));
  },

  async clean(put, alive) {
    const big = h("div", { id: "buyuk" });
    const drawBig = async () => {
      big.replaceChildren(h("h2", {}, "Büyük dosyaların", h("small", {}, "yalnızca öneri, seçim senin")), h("div.panel", {}, wait("İndirilenler, Masaüstü, Belgeler ve Videolar'a bakılıyor…")));
      const f = await api("big_files");
      big.lastChild.replaceWith(f.length ? h("div.list", {}, f.map(x => {
        const row = h("div.item", {}, h("div.grow", {}, h("div.t.trunc", { title: x.path }, x.name), h("div.d", {}, `${x.hint}${x.days > 30 ? ` ${int(x.days / 30)} aydır değişmedi.` : ""}`)), h("span.num", {}, size(x.bytes)),
          h("button.btn.s.plain", { onclick: () => api("reveal", { path: x.path }).catch(e => toast(errText(e), true)) }, "Göster"),
          h("button.btn.s", { onclick: e => busy(e.target, "", async () => { await api("trash", { path: x.path }); row.classList.add("gone"); setTimeout(() => row.remove(), 230); toast("Geri Dönüşüm Kutusu'na taşındı."); }) }, "Çöpe taşı"));
        return row;
      })) : h("div.panel.empty", {}, "100 MB'tan büyük dosya yok."));
    };
    const top = head("Temizlik", "Bulunanlar ve neden gereksiz oldukları. Sen onaylamadan hiçbir şey silinmez.");
    put(top, h("div.panel", {}, wait("Gereksiz dosyalar aranıyor…")));
    const list = await api("clean_scan");
    const pick = new Set(list.filter(x => x.pick && !x.busy).map(x => x.id));
    const btn = h("button.btn.go");
    const upd = () => { const b = list.filter(x => pick.has(x.id)).reduce((a, x) => a + x.bytes, 0); btn.textContent = pick.size ? `${size(b)} temizle` : "Seçim yok"; btn.disabled = !pick.size; };
    upd();
    btn.onclick = async () => {
      if (!await confirmBox("Seçilenler silinsin mi?", list.filter(x => pick.has(x.id)).map(x => x.title).join(", ") + "\n\nBu dosyalar kalıcı olarak silinir.", "Sil")) return;
      await busy(btn, "Temizleniyor…", async () => {
        const r = await api("clean_run", { ids: [...pick] });
        toast(`${size(r.bytes)} yer açıldı.` + (r.failed ? ` ${int(r.failed)} dosya kullanımda olduğu için kaldı.` : ""));
        if (r.notes.length) toast(r.notes.join("\n"), true);
        go("clean");
      });
    };
    put(top, list.length ? [h("div.list", {}, list.map(x => {
      const c = h("input", { type: "checkbox", checked: pick.has(x.id), disabled: x.busy, "aria-label": x.title });
      c.onchange = () => { c.checked ? pick.add(x.id) : pick.delete(x.id); upd(); };
      return h("label.item", {}, c, h("div.grow", {}, h("div.t", {}, x.title), h("div.d", {}, x.why), x.busy && h("div.w", {}, "Program şu an açık. Kapatıp sayfayı yenile.")), h("span.num", {}, size(x.bytes)));
    })), h("div.row", { style: "margin-top:14px" }, btn)] : h("div.panel.empty", {}, "Temizlenecek bir şey yok."), big);
    if (alive()) await drawBig().catch(e => toast(errText(e), true));
  },

  async apps(put) {
    const top = head("Uygulamalar", "Windows ile gelip kaldırılamayan uygulamaları buradan kaldırabilirsin. Çoğu tek tıkla geri kurulur, kurulamayanlar kaldırmadan önce söylenir.");
    put(top, h("div.panel", {}, wait("Uygulamalar listeleniyor…")));
    const [st, res] = await Promise.all([api("startup_list"), api("app_list").catch(e => ({ err: errText(e) }))]);
    const en = st.filter(x => x.enabled).length;
    const boot = [h("h2", { id: "baslangic" }, "Windows ile açılanlar", h("small", {}, `${en} açık`)), st.length ? h("div.list", {}, st.map(x => h("div.item", {}, h("div.grow", {}, h("div.t", {}, x.name), h("div.d.trunc", { title: x.command }, x.path)),
      sw(x.enabled, x.name, async v => {
        if (!v && /kaspersky|avp/i.test(x.command) && !await confirmBox("Kaspersky kapatılsın mı?", "Antivirüsün başlangıçta açılması korumanın parçasıdır.", "Yine de kapat")) return false;
        await api("startup_set", { id: x.id, on: v });
      })))) : h("div.panel.empty", {}, "Kayıt yok.")];
    if (res.err) return put(top, h("div.panel", {}, h("p", {}, "Uygulama listesi alınamadı."), h("p.dim.sm.sel", {}, res.err)), boot);
    const can = a => a.store || a.id === "edge" || a.id === "onedrive";
    const row = a => {
      const b = h("button.btn.s", {}, "Kaldır"), r = h("button.btn.s", {}, "Geri kur");
      b.onclick = async () => {
        if (!await confirmBox(`${a.title} kaldırılsın mı?`, [a.warn, can(a) ? "İstediğinde bu sayfadan geri kurabilirsin." : "Microsoft bunu artık dağıtmıyor, geri kuramazsın."].filter(Boolean).join("\n\n"), "Kaldır")) return;
        await busy(b, "Kaldırılıyor…", async () => { await api("app_remove", { id: a.id }); toast(`${a.title} kaldırıldı.`); can(a) ? b.replaceWith(r) : b.remove(); });
      };
      r.onclick = () => busy(r, "Kuruluyor…", async () => { toast(await api("app_restore", { id: a.id })); });
      return h("div.item", { id: "a-" + a.id }, h("div.grow", {}, h("div.row", {}, h("span.t", {}, a.title), a.installed && a.advice === "kaldır" && h("span.tag", {}, "Gereksiz")), h("div.d", {}, a.what), a.installed && a.warn && h("div.w", {}, a.warn)), a.installed ? b : can(a) && r);
    };
    const inst = res.filter(a => a.installed), gone = res.filter(a => !a.installed && can(a));
    const junk = inst.filter(a => a.advice === "kaldır");
    const all = h("button.btn.go", {}, `Gereksiz ${junk.length} uygulamayı kaldır`);
    all.onclick = async () => {
      if (!await confirmBox("Hepsi kaldırılsın mı?", junk.map(a => a.title).join(", ") + "\n\nGeri kurulamayacak olanlar: " + (junk.filter(a => !can(a)).map(a => a.title).join(", ") || "yok"), "Kaldır")) return;
      await busy(all, "Kaldırılıyor…", async () => {
        const bad = [];
        for (const a of junk) { all.lastChild.textContent = `${a.title} kaldırılıyor…`; try { await api("app_remove", { id: a.id }); } catch (e) { bad.push(`${a.title}: ${errText(e)}`); } }
        toast(`${junk.length - bad.length} uygulama kaldırıldı.`);
        if (bad.length) toast(bad.join("\n"), true);
        go("apps");
      });
    };
    put(top, junk.length > 1 && h("div.row", { style: "margin-bottom:14px" }, all), h("div.list", {}, inst.sort((a, b) => (b.advice === "kaldır") - (a.advice === "kaldır")).map(row)), boot,
      gone.length > 0 && [h("h2", {}, "Kurulu olmayanlar"), h("div.list", {}, gone.map(row))]);
  },

  async security(put, alive) {
    put(head("Güvenlik", "Yükleniyor…"));
    const [set, st] = await Promise.all([api("settings_get"), api("kav_status")]);
    // --- Kaspersky
    const log = h("div.log", { hidden: true });
    const out = h("p", { style: "margin-top:12px" });
    const stop = h("button.btn.s", { hidden: true, onclick: () => api("kav_cancel") }, "Durdur");
    const kbtns = [];
    const kav = async (cmd, args, what) => {
      const un = await on("kav", p => { S.log.push(p.line); if (S.log.length > 400) S.log.shift(); log.textContent = S.log.slice(-60).join("\n"); log.scrollTop = log.scrollHeight; });
      S.log = []; log.textContent = ""; log.hidden = stop.hidden = false; kbtns.forEach(b => { b.disabled = true; });
      out.replaceChildren(h("i.spin"), what);
      try {
        const r = await api(cmd, args);
        const m = { temiz: ["ok", "Tehdit bulunmadı."], tehdit: ["bad", `Kaspersky ${r.detected || ""} tehdit buldu. Kaspersky penceresinden ya da aşağıdaki kayıttan bakabilirsin.`], bitti: ["warn", "Tarama bitti ama özet okunamadı. Sonucu aşağıdaki kayıttan ya da Kaspersky'nin Raporlar ekranından doğrula."], belirsiz: ["warn", `Tarama tamamlanamadı veya sonuç okunamadı (kod ${r.code}). Temiz sayma, kayda bak.`] }[r.verdict] || (r.code === 0 ? ["ok", "Veritabanı güncellendi."] : ["warn", `Bitmedi (kod ${r.code}).`]);
        out.replaceChildren(h("span.tag." + m[0], {}, { ok: "Tamam", bad: "Tehdit", warn: "Belirsiz" }[m[0]]), "  " + m[1]);
        if (r.output || r.report) log.textContent = [r.output, r.report].filter(Boolean).join("\n");
        return r;
      } catch (e) { out.textContent = errText(e); }
      finally { un(); stop.hidden = true; kbtns.forEach(b => { b.disabled = false; }); }
    };
    if (st.running) { stop.hidden = false; out.textContent = "Başlattığın tarama sürüyor. Bitince sonucu Yapılanlar sayfasında görünür."; }
    const kb = (t, f) => { const b = h("button.btn", { onclick: f }, t); kbtns.push(b); return b; };
    const pick = async folder => api("pick", { folder, exe: false });
    const kpanel = st.installed ? h("div.panel", {},
      h("div.row", {}, h("span.t.grow", {}, st.product || "Kaspersky"), st.active != null && h("span.tag." + (st.active ? "ok" : "bad"), {}, st.active ? "Koruma açık" : "Koruma kapalı"), st.updated != null && h("span.tag." + (st.updated ? "ok" : "warn"), {}, st.updated ? "Güncel" : "Güncelleme gerekli")),
      st.cli ? [h("div.row", { style: "margin-top:14px" }, kb("Hızlı tarama", () => kav("kav_scan", { kind: "quick", path: "" }, "Bellek ve başlangıç taranıyor…")), kb("Tam tarama", () => kav("kav_scan", { kind: "full", path: "" }, "Bütün bilgisayar taranıyor, saatler sürebilir…")),
        kb("Klasör seç", async () => { const p = await pick(true); if (p) kav("kav_scan", { kind: "path", path: p }, `${p} taranıyor…`); }), kb("Veritabanını güncelle", () => kav("kav_update", {}, "Güncelleniyor…")), stop),
        h("div.row.sm", { style: "margin-top:14px" }, h("span.dim", {}, "Tehdit bulunursa"), seg([["report", "Yalnızca bildir"], ["treat", "Temizlemeyi dene"]], set.kav_action, v => api("settings_set", { kavAction: v }))), out, log]
        : h("p.dim.sm", { style: "margin-top:8px" }, "Kaspersky kurulu ama komut satırı aracı (avp.com) bulunamadı. Taramayı Kaspersky'nin kendi penceresinden başlatman gerekir."))
      : h("div.panel", {}, h("p", {}, "Kaspersky bu bilgisayarda bulunamadı."), h("p.dim.sm", {}, "Kurulu ise güncel sürümde olduğundan emin ol, sonra bu sayfayı yenile."));
    // --- VirusTotal
    const res = h("div");
    const vout = h("span.dim.sm");
    const vt = async (btn, cmd, args) => {
      const un = await on("vt", p => { vout.textContent = p.stage || `Ücretsiz sınır: ${p.wait} saniye bekleniyor…`; });
      await busy(btn, "Sorgulanıyor…", async () => { S.vt = await api(cmd, args); show(); }).finally(() => { un(); vout.textContent = ""; });
    };
    const show = () => res.replaceChildren(...(S.vt ? [vtCard(S.vt, vt)] : []));
    const both = h("button.btn.go", {}, "Dosya seç ve ikisiyle tara");
    both.onclick = async () => {
      const p = await pick(false);
      if (!p) return;
      const jobs = [];
      if (st.cli) jobs.push(kav("kav_scan", { kind: "path", path: p }, `${base(p)} taranıyor…`));
      if (set.vt) jobs.push(vt(both, "vt_file", { path: p }));
      if (!jobs.length) toast("Önce VirusTotal anahtarını gir ya da Kaspersky'yi kur.", true);
      await Promise.all(jobs);
    };
    const url = h("input.grow", { type: "text", placeholder: "Web adresi yapıştır", "aria-label": "Web adresi", spellcheck: "false" });
    const ub = h("button.btn", {}, "Adresi sorgula");
    ub.onclick = () => url.value.trim() && vt(ub, "vt_url", { url: url.value });
    url.onkeydown = e => e.key === "Enter" && ub.click();
    const batch = h("button.btn", {}, "Başlangıç programlarını sorgula");
    batch.onclick = () => busy(batch, "Sorgulanıyor…", async () => {
      const paths = [...new Set((await api("startup_list")).map(x => x.path).filter(p => /\.exe$/i.test(p)))];
      const rows = h("div.list"); res.replaceChildren(h("p.dim.sm", { style: "margin:12px 0" }, `${paths.length} program. Ücretsiz hesap dakikada 4 sorguya izin verdiği için sırayla gider.`), rows);
      for (const p of paths) {
        if (!alive()) return;
        const r = item(base(p), p, h("i.spin")); rows.append(r);
        const right = await api("vt_file", { path: p }).then(v => h("span.tag." + vcls(v.verdict), {}, v.found ? `${v.malicious}/${v.total} ${v.verdict}` : "Kayıt yok"), e => h("span.tag.warn", {}, errText(e)));
        r.lastChild.replaceWith(right);
      }
    });
    const key = keyForm(() => go("security", "vt"));
    put(head("Güvenlik", "Kaspersky bilgisayarında tarar, VirusTotal aynı dosyayı yetmişten fazla antivirüse sorar. İkisinin sonucu burada birleşir."),
      h("div.row", { style: "margin-bottom:14px" }, both),
      h("h2", {}, "Kaspersky"), kpanel,
      h("h2", { id: "vt" }, "VirusTotal"), set.vt ? h("div.panel", {}, h("div.row", {}, url, ub), h("div.row", { style: "margin-top:10px" }, batch, vout), h("p.dim.sm", { style: "margin-top:12px" }, "Dosyanın kendisi gönderilmez, yalnızca parmak izi (SHA-256) sorulur.")) : key, res);
    show();
  },

  async windows(put, alive) {
    put(head("Pencereler", "Yükleniyor…"));
    let f = (await api("settings_get")).frameless;
    const set = async p => { f = { ...f, ...p }; await api("frameless_set", { enabled: f.enabled, scope: f.scope, style: f.style, reveal: !!f.reveal }); setTimeout(() => alive() && draw(), 700); };
    const list = h("div.list"), box = h("textarea.log", { hidden: true, readonly: true, rows: "8", "aria-label": "Tanı bilgisi", style: "width:100%;white-space:pre" });
    const cls = { on: "ok", resist: "warn" };
    const names = { on: "Kaldırıldı", ready: "Klasik çubuk", own: "Kendi tasarımı", blocked: "Dokunulmaz", resist: "Direniyor" };
    const draw = async () => {
      const w = await api("windows_list");
      if (!alive()) return;
      list.replaceChildren(...(w.length ? w.map(x => { const num = h("span.num", { style: "min-width:22px;text-align:center" }, (x.trim > 0 ? "+" : "") + (x.trim || 0)); x.trim ||= 0; return h("div.item", {}, h("div.grow", {}, h("div.t.trunc", {}, x.exe.replace(/\.exe$/i, "")), h("div.d.trunc", {}, x.title)), h("span.tag." + (cls[x.state] || "x"), { title: x.why }, names[x.state]),
        x.state === "on" && f.style === "full" && h("span.row.sm.dim", { style: "gap:4px;flex-wrap:nowrap", title: "Çubuk tam gitmiyorsa artır, uygulamanın kendisi kesiliyorsa azalt" }, "Kesme",
          [-2, 2].map(d => h("button.btn.s", { style: "padding:0 9px", "aria-label": x.exe + (d < 0 ? " daha az kes" : " daha çok kes"), onclick: async () => { x.trim += d; await api("frameless_trim", { exe: x.exe, px: x.trim }); num.textContent = (x.trim > 0 ? "+" : "") + x.trim; } }, d < 0 ? "−" : "+")).flatMap((b, i) => i ? [num, b] : [b])),
        ["on", "ready", "resist", "own"].includes(x.state) && h("select", { "aria-label": x.exe + " kuralı", onchange: async e => { await api("frameless_rule", { exe: x.exe, rule: e.target.value || null }); setTimeout(draw, 700); } },
          [["", "Otomatik"], ["always", "Hep kaldır"], ["never", "Dokunma"]].map(([v, t]) => h("option", { value: v, selected: (x.rule || "") === v }, t)))); }) : [h("div.empty", {}, "Açık pencere yok.")]));
    };
    const btns = '<svg viewBox="0 0 10 10"><path d="M0 5h10"/></svg><svg viewBox="0 0 10 10"><rect x="1" y="1" width="8" height="8"/></svg><svg viewBox="0 0 10 10"><path d="M1 1l8 8M9 1L1 9"/></svg>';
    put(head("Pencereler", "Roblox gibi eski tip başlık çubuğu olan uygulamalarda simgeyi, yazıyı ve boş şeridi kaldırır. Sağ üstte yalnızca küçült, büyüt ve kapat kalır."),
      h("div.ba", {}, h("figure", {}, h("div.win", {}, h("div.cap", {}, h("i"), "Roblox"), h("div.b", { html: btns })), h("figcaption", {}, "Şimdi")),
        h("figure", {}, h("div.win.after", {}, h("div.b", { html: btns })), h("figcaption", {}, "Anka ile"))),
      h("div.list", { style: "margin-top:22px" },
        h("div.item", {}, h("div.grow", {}, h("div.t", {}, "Bütünleşik pencere"), h("div.d", {}, "Spotify, Discord, Steam, Opera gibi kendi tasarımı olanlar otomatik algılanır ve atlanır.")), sw(f.enabled, "Bütünleşik pencere", async v => { await set({ enabled: v }); if (v) toast("Açık. Anka'dan çıkarsan pencereler eski hâline döner."); })),
        h("div.item", {}, h("div.grow", {}, h("div.t", {}, "Hangi uygulamalar")), seg([["all", "Hepsi"], ["selected", "Yalnızca seçtiklerim"]], f.scope, v => set({ scope: v }))),
        h("div.item", {}, h("div.grow", {}, h("div.t", {}, "Düğmeler"), h("div.d", {}, "Altlarında uygulamanın kendi düğmesi kalıyorsa ikinciyi seç: imleci sağ üst köşeye götürünce çıkarlar.")), seg([["always", "Hep görünsün"], ["hover", "Köşeye gidince"]], f.reveal ? "hover" : "always", v => set({ reveal: v === "hover" }))),
        h("div.item", {}, h("div.grow", {}, h("div.t", {}, "Yöntem"), h("div.d", {}, "Boya, çubuğu bırakır ama uygulamanın rengine boyar. Roblox gibi çubuğunu kendi çizenlerde işe yaramaz.")), seg([["full", "Kaldır"], ["soft", "Boya"]], f.style, v => set({ style: v })))),
      h("p.dim.sm", { style: "margin-top:12px" }, "Düğmelerin solundaki noktalı alandan pencereyi sürükle, sağ alt köşeden boyutlandır. Valorant, CS2 ve Fortnite gibi hile korumalı oyunlara dokunulmaz."),
      h("h2", {}, "Açık pencereler", h("button.btn.s.plain", { onclick: draw }, "Yenile")), list,
      !REMOTE && h("div.row", { style: "margin-top:14px" }, h("button.btn.s", { onclick: async () => { const t = await api("frameless_report"); box.hidden = false; box.value = t; box.select(); try { await navigator.clipboard.writeText(t); toast("Tanı bilgisi kopyalandı."); } catch { toast("Kutudaki yazıyı Ctrl+C ile kopyala."); } } }, "Tanı bilgisini kopyala"), h("span.dim.sm", {}, "Çalışmayan bir uygulama varsa o açıkken bas. Pencere başlıkları eklenmez.")), box);
    await draw();
  },

  async history(put) {
    const [log, tw, set] = await Promise.all([api("history"), api("tweak_list"), api("settings_get")]);
    const live = new Set(tw.filter(t => t.by_anka).map(t => t.id)), seen = new Set();
    if (set.gpu_undo) live.add("gpu");
    put(head("Yapılanlar", "Anka'nın bilgisayarında yaptığı her şey. Ayar değişiklikleri buradan geri alınabilir."),
      log.length ? h("div.list", {}, log.map(e => {
        const can = e.undo && live.has(e.undo) && !seen.has(e.undo);
        if (can) seen.add(e.undo);
        const b = can && h("button.btn.s", {}, "Geri al");
        if (b) b.onclick = () => busy(b, "", async () => { await api("tweak_set", { id: e.undo, on: false }); toast("Eski hâline döndü."); go("history"); });
        return h("div.item.top", {}, h("div.grow", {}, h("div.t", {}, e.title), e.detail && h("div.d.sel", { style: "overflow-wrap:anywhere" }, e.detail)), h("span.dim.sm", { style: "white-space:nowrap" }, when(e.time)), b);
      })) : h("div.panel.empty", {}, "Henüz bir şey yapılmadı."));
  },

  async settings(put, alive) {
    const s = await api("settings_get");
    let now = s.theme;
    const cards = [["system", "Windows gibi", ""], ...THEMES.map(t => [t.id, t.name, t.group])];
    const grid = g => h("div.themes", {}, cards.filter(c => c[2] === g || (g === "Anka" && c[0] === "system")).map(([id, name]) => {
      const t = THEMES.find(x => x.id === (id === "system" ? (mq.matches ? "dark" : "light") : id)), c = t.c;
      return h("button.theme", { "data-id": id, "aria-pressed": String(id === now), onclick: e => { now = id; theme(id, e); api("settings_set", { theme: id }); document.querySelectorAll(".theme").forEach(b => b.setAttribute("aria-pressed", String(b.dataset.id === id))); } },
        h("div.p", { style: `background:${c[0]}` }, h("i", { style: `background:${c[1]}` }), h("div", {}, h("b", { style: `background:${c[5]};width:62%` }), h("b", { style: `background:${c[6]};width:88%` }), h("b", { style: `background:${c[7]};width:38%;height:12px;margin-top:5px` }))), h("span", {}, name));
    }));
    const chk = h("button.btn.s", {}, "Şimdi denetle");
    chk.onclick = () => busy(chk, "Bakılıyor…", async () => { if (!await checkUpdate(true)) toast(`En güncel sürümü kullanıyorsun (${s.version}).`); });
    const rm = h("button.btn.s", {}, "Kaldır");
    rm.onclick = async () => {
      const box = h("input", { type: "checkbox", checked: true });
      const p = confirmBox("Anka tamamen kaldırılsın mı?", "Program, geçmiş, ölçümler, yedekler ve kayıtlı VirusTotal anahtarı silinir. Kaldırdığın Windows uygulamaları geri gelmez.", "Kaldır");
      $("#ask p").after(h("label.row", { style: "margin-top:16px;flex-wrap:nowrap" }, box, h("span", {}, "Anka'nın değiştirdiği Windows ve sürücü ayarlarını da eski hâline getir")));
      if (await p) await busy(rm, "Kaldırılıyor…", () => api("uninstall", { undo: box.checked }));
    };
    put(head("Ayarlar", `Anka ${s.version}`),
      h("h2", { style: "margin-top:0" }, "Temalar", h("small", {}, `${THEMES.length} tema`)), grid("Anka"), h("h2", {}, "GitHub'ın sevilen temaları"), grid("GitHub"),
      !REMOTE && [h("h2", {}, "Güncellemeler"), h("div.list", {},
        item("Yeni sürüm çıkınca haber ver", "Anka açılırken GitHub'a bakar. İndirilen dosya kurulmadan önce doğrulanır.", sw(s.update_auto, "Yeni sürüm çıkınca haber ver", v => api("settings_set", { updateAuto: v }))),
        item("Güncellemeleri denetle", s.update_rejected ? `Reddettiğin sürüm: ${s.update_rejected}. Denetleyince yine kurabilirsin.` : "Elle bakmak için.", chk, h("button.btn.s.plain", { onclick: () => api("open_known", { key: "releases" }) }, "Sürüm notları")))],
      h("h2", {}, "Genel"), h("div.list", {}, discordItem(),
        item("Animasyonlar", "Sayfa geçişleri ve küçük hareketler. Oyuna etkisi yoktur.", sw(s.animations, "Animasyonlar", async v => { await api("settings_set", { animations: v }); document.documentElement.dataset.anim = v ? "on" : "off"; })),
        !REMOTE && item("Windows ile açıl", "Oyun Modu ve bütünleşik pencere bilgisayar açılınca hazır olur.", sw(s.autostart, "Windows ile açıl", v => api("autostart", { on: v }))),
        !REMOTE && item("VirusTotal anahtarı", s.vt ? "Kayıtlı. Windows hesabına özel şifrelenir." : "Girilmedi.", s.vt ? h("button.btn.s", { onclick: async () => { await api("vt_key", { key: "" }); go("settings"); } }, "Anahtarı sil") : h("button.btn.s", { onclick: () => go("security", "vt") }, "Gir")),
        !REMOTE && item("Veri klasörü", "Yedekler, geçmiş ve ölçümler yalnızca bu bilgisayarda durur.", h("button.btn.s", { onclick: () => api("open_known", { key: "data" }) }, "Aç")),
        !REMOTE && item("Anka'dan çık", "Oyun Modu durur, pencereler eski hâline döner. Uyguladığın ayarlar kalır.", h("button.btn.s", { onclick: () => api("window_cmd", { cmd: "quit" }) }, "Çık")),
        !REMOTE && item("Anka'yı tamamen kaldır", "Programı ve bu bilgisayardaki bütün izlerini siler.", rm)),
      h("p.dim.sm", { style: "margin-top:18px" }, "FPS ölçümü Intel PresentMon (MIT lisansı) ile yapılır. Anka; Kaspersky, VirusTotal, AMD, NVIDIA, Microsoft veya oyun yapımcılarıyla bağlantılı değildir."));
  },

  async phone(put, alive) {
    put(head("Telefon", "Yükleniyor…"));
    const draw = r => {
      const seen = r.on && r.seen != null && r.seen < 15;
      put(head("Telefon", "Anka'yı telefonundan kullan. Oyun oynarken telefon ikinci ekranın olur: canlı FPS, işlemci, ekran kartı ve bütün sayfalar."),
        h("div.list", {}, item("Telefon bağlantısı", "Yalnızca aynı ev ağındaki, karekodu okutan telefon bağlanabilir. iPhone ve Android'de çalışır, uygulama kurulmaz.", sw(r.on, "Telefon bağlantısı", async v => { draw(await api("remote_set", { on: v })); }))),
        r.on && h("div.panel.pair", { style: "margin-top:14px" }, h("div.qr", { html: r.qr, role: "img", "aria-label": "Eşleştirme karekodu" }),
          h("div", {}, h("div.row", {}, h("span.t", {}, seen ? "Telefon bağlı" : "Karekodu telefonunla okut"), seen && h("span.tag.ok", {}, "Bağlı")),
            h("ol", {}, h("li", {}, "Telefonun, bilgisayarla aynı Wi-Fi ya da modemde olsun."), h("li", {}, "Telefonun kamerasıyla karekodu okut, çıkan bağlantıyı aç."), h("li", {}, "Tarayıcı menüsünden “Ana ekrana ekle” seç: uygulama gibi açılır.")),
            h("p.dim.sm", {}, "Bağlanmıyorsa Kaspersky'de bu ağı “Güvenilir ağ” yap. Karekodu kimseyle paylaşma; paylaştıysan yenile."),
            h("div.row", { style: "margin-top:14px" }, h("button.btn.s", { onclick: async () => { draw(await api("remote_renew")); toast("Eski karekod geçersiz oldu, telefonu yeniden eşleştir."); } }, "Karekodu yenile"), h("span.dim.sm.sel", {}, r.address)))),
        h("p.dim.sm", { style: "margin-top:16px" }, "Dosya silme, uygulama kaldırma, güncelleme ve riskli ayarlar güvenlik için telefondan yapılamaz. Bağlantı şifrelenmediğinden yalnızca kendi ev ağında aç, kafe ve okul ağlarında açma."));
    };
    draw(await api("remote_status"));
    (async function loop() { await new Promise(r => setTimeout(r, 4000)); if (!alive()) return; const r = await api("remote_status").catch(() => null); if (r && alive() && r.on) { const t = $(".pair .t"), ok = r.seen != null && r.seen < 15; if (t) t.textContent = ok ? "Telefon bağlı" : "Karekodu telefonunla okut"; } loop(); })();
  },

  async net(put, alive) {
    const out = h("div"), bar = h("div.progress", { hidden: true }, h("i")), go_ = h("button.btn.go", {}, "Bağlantıyı test et");
    const draw = r => {
      const cls = { iyi: "ok", orta: "warn", "kötü": "bad" }[r.level], f = v => v.toLocaleString("tr", { maximumFractionDigits: v < 10 ? 1 : 0 });
      const max = Math.max(20, ...r.net_ms.filter(x => x != null), ...(r.home_ms || []).filter(x => x != null));
      const side = (t, s, ms, none) => h("div.panel", { style: "margin:0" }, h("div.t", {}, t), !s || s.loss >= 100 ? h("p.dim.sm", { style: "margin-top:6px" }, none) : [
        h("div.pings", { style: "margin:14px 0" }, ms.map((v, i) => h(v == null ? "i.x" : "i", { style: `height:${v == null ? 100 : Math.max(4, 100 * v / max)}%;animation-delay:${i * 8}ms` }))),
        h("dl.kv", { style: "margin:0" }, [["Gecikme", `${f(s.avg)} ms`], ["Dalgalanma", `${f(s.jitter)} ms`], ["En kötü", `${f(s.worst)} ms`], ["Kayıp", `%${f(s.loss)}`]].map(([a, b]) => [h("dt", {}, a), h("dd.num", {}, b)]))]);
      out.replaceChildren(h("div.panel", { style: "margin:14px 0 12px" }, h("div.row", {}, h("span.tag." + cls, {}, { ok: "İyi", warn: "Dikkat", bad: "Sorunlu" }[cls]), h("span.t", {}, r.title)), h("p.dim", { style: "margin-top:6px" }, r.detail)),
        h("div.two", {}, side("Bilgisayarın → modem" + (r.wifi ? " (Wi-Fi)" : " (kablo)"), r.home, r.home_ms, "Modem ping'e yanıt vermiyor; bu çoğu modemde normaldir."), side("Bilgisayarın → internet", r.net, r.net_ms, "Yanıt gelmedi.")));
    };
    go_.onclick = () => busy(go_, "Ölçülüyor…", async () => {
      bar.hidden = false;
      const un = await on("net", p => { bar.firstChild.style.transform = `scaleX(${p.percent / 100})`; });
      try { S.net = await api("net_test"); if (alive()) draw(S.net); } finally { un(); bar.hidden = true; bar.firstChild.style.transform = ""; }
    });
    put(head("Bağlantı", "Oyunda ışınlanma ya da gecikme varsa sorunun evde mi, internet hattında mı olduğunu bulur. Yaklaşık 15 saniye sürer."), h("div.row", {}, go_), bar, out);
    if (S.net) draw(S.net);
  },
};

function keyForm(done) {
  const k = h("input.grow", { type: "password", placeholder: "64 karakterlik API anahtarı", "aria-label": "VirusTotal API anahtarı", autocomplete: "off" });
  const b = h("button.btn.go", {}, "Kaydet");
  b.onclick = () => busy(b, "", async () => { await api("vt_key", { key: k.value }); toast("Anahtar kaydedildi."); done(); });
  return h("div.panel", {}, h("p", {}, "VirusTotal'dan veri almak için ücretsiz bir API anahtarı gerekir."), h("p.dim.sm", {}, "virustotal.com'da hesap aç, profil menüsünden “API key” bölümündeki anahtarı kopyala. Bir kez girmen yeterli."),
    h("div.row", { style: "margin-top:14px" }, k, b, h("button.btn", { onclick: () => api("open_known", { key: "vt-key" }) }, "Anahtar sayfasını aç")));
}
const vcls = v => ({ temiz: "ok", "şüpheli": "warn", "zararlı": "bad" }[v] || "x");
function vtCard(v, vt) {
  const title = v.url || (v.path && base(v.path)) || v.name || "Dosya";
  if (!v.found) {
    const b = h("button.btn.go", {}, "Dosyayı yükle ve inceletip sonucu getir");
    b.onclick = async () => { if (await confirmBox("Dosya VirusTotal'a yüklensin mi?", "Yüklenen dosyayı VirusTotal'ın güvenlik ortakları indirebilir. Kişisel belge, fotoğraf ya da şifre içeren dosyaları yükleme.", "Yükle")) vt(b, "vt_upload", { path: v.path }); };
    return h("div.panel", { style: "margin-top:12px" }, h("div.t", {}, title), h("p.dim.sm", { style: "margin:4px 0 14px" }, "VirusTotal bu dosyayı daha önce görmemiş. Bu tek başına kötü bir işaret değildir, ama temiz olduğu anlamına da gelmez."), b);
  }
  const eng = v.engines.filter(e => ["malicious", "suspicious", "undetected", "harmless"].includes(e.category));
  const n = Math.max(eng.length, 1);
  const ticks = eng.map((e, i) => { const a = (i / n) * 2 * Math.PI - Math.PI / 2, r = e.category === "malicious" ? 66 : 74; return `<line style="animation-delay:${i * 9}ms" class="${["malicious", "suspicious"].includes(e.category) ? e.category : ""}" x1="${(100 + r * Math.cos(a)).toFixed(1)}" y1="${(100 + r * Math.sin(a)).toFixed(1)}" x2="${(100 + 92 * Math.cos(a)).toFixed(1)}" y2="${(100 + 92 * Math.sin(a)).toFixed(1)}"/>`; }).join("");
  const say = { temiz: "Hiçbir motor sorun görmedi.", "şüpheli": "Az sayıda motor işaretledi. Yanlış alarm olabilir; kaynağından emin değilsen açma.", "zararlı": "Birçok motor zararlı diyor. Açma, sil.", bilinmiyor: "Henüz sonuç yok." }[v.verdict];
  const kv = [["Tür", v.type], ["Tehdit adı", v.label], ["İmza", v.signer], ["Boyut", v.size && size(v.size)], ["Son inceleme", v.date && when(v.date)], ["SHA-256", v.sha256]].filter(x => x[1]);
  return h("div.panel", { style: "margin-top:12px" }, h("div.vt", {},
    h("div.dial", { role: "img", "aria-label": `${v.total} motordan ${v.malicious} tanesi zararlı dedi` }, h("div", { html: `<svg viewBox="0 0 200 200">${ticks}</svg>`, style: "position:static;display:block" }), h("div", {}, h("b", {}, String(v.malicious)), `${v.total} motordan`)),
    h("div", {}, h("div.row", {}, h("span.t.trunc", { style: "max-width:100%" }, title), h("span.tag." + vcls(v.verdict), {}, v.verdict[0].toLocaleUpperCase("tr") + v.verdict.slice(1))), h("p.sm", { style: "margin-top:4px" }, say), h("dl.kv", {}, kv.map(([a, b]) => [h("dt", {}, a), h("dd", {}, String(b))])))),
    h("div.eng", {}, eng.map(e => h("div." + e.category, {}, e.engine, h("span", {}, e.result || (e.category === "malicious" ? "zararlı" : e.category === "suspicious" ? "şüpheli" : "temiz"))))));
}

const mq = matchMedia("(prefers-color-scheme: dark)");
let themePref = "system";
/** at: tıklanan yer; yeni tema oradan yayılarak açılır. */
function theme(v, at) {
  themePref = v;
  const t = THEMES.find(x => x.id === (v === "system" ? (mq.matches ? "dark" : "light") : v)) || THEMES[0], r = document.documentElement;
  const set = () => { r.dataset.dark = t.dark ? "1" : "0"; r.dataset.fx = t.fx; THEME_VARS.forEach((k, i) => r.style.setProperty(k, t.c[i])); };
  if (!at || !document.startViewTransition || r.dataset.anim === "off" || matchMedia("(prefers-reduced-motion: reduce)").matches) return set();
  r.style.setProperty("--rx", at.clientX + "px");
  r.style.setProperty("--ry", at.clientY + "px");
  document.startViewTransition(set);
}
mq.onchange = () => theme(themePref);

// ---------- Discord girişi (isteğe bağlı) ----------
function face(me) {
  return me.avatar && me.avatar.startsWith("data:image/png;base64,") ? h("img.face", { src: me.avatar, alt: "" }) : h("span.face", { "aria-hidden": "true" }, [...me.name][0].toLocaleUpperCase("tr"));
}
async function loadMe() {
  const d = await api("discord_status").catch(() => null);
  S.discord = !!(d && d.ready);
  S.me = d && d.profile && d.profile.name ? d.profile : null;
  const box = $("#me");
  box.hidden = !S.me;
  if (S.me) box.replaceChildren(face(S.me), h("span.trunc", {}, S.me.name));
}
function discordItem() {
  if (S.me) return h("div.item", {}, face(S.me), h("div.grow", {}, h("div.t", {}, S.me.name), h("div.d", {}, "@" + S.me.user)), !REMOTE && h("button.btn.s", { onclick: async () => { await api("discord_logout"); await loadMe(); toast("Çıkış yapıldı, profil bu bilgisayardan silindi."); go("settings"); } }, "Çıkış yap"));
  if (REMOTE || !S.discord) return null;
  const b = h("button.btn.s.go", {}, "Discord ile giriş yap"), no = h("button.btn.s", { hidden: true, onclick: () => api("discord_cancel") }, "İptal");
  b.onclick = () => busy(b, "Tarayıcıda onayla…", async () => { no.hidden = false; try { const me = await api("discord_login"); await loadMe(); toast(`Hoş geldin, ${me.name}.`); go("settings"); } finally { no.hidden = true; } });
  return h("div.item", {}, h("div.grow", {}, h("div.t", {}, "Discord hesabı"), h("div.d", {}, "İsteğe bağlı. Yalnızca adın ve resmin alınır, bu bilgisayarda kalır. Giriş yapmadan da her şey çalışır.")), no, b);
}

// ---------- Güncelleme ----------
async function checkUpdate(manual) {
  const u = await api("update_check", { manual: !!manual });
  if (!u) return false;
  S.update = u;
  showUpdate();
  return true;
}
function showUpdate() {
  const u = S.update, box = $("#update"), note = $("#upnote");
  const close = () => { box.hidden = true; };
  const later = h("button.btn", { onclick: () => { close(); note.hidden = false; note.textContent = `Anka ${u.version} hazır`; } }, "Sonra");
  const no = h("button.btn.plain", { onclick: async () => { await api("update_reject", { version: u.version }); close(); note.hidden = true; toast("Bu sürüm bir daha sorulmayacak. Ayarlar > Güncellemeler'den yine kurabilirsin."); } }, "Reddet");
  const yes = h("button.btn.go", {}, "Güncelle");
  const bar = h("div.progress", { hidden: true }, h("i"));
  const info = h("p.sm.dim", {}, `Şu an ${S.version} kullanıyorsun. ${size(u.size)} indirilecek.`);
  yes.onclick = async () => {
    [yes, later, no].forEach(b => { b.disabled = true; });
    bar.hidden = false;
    const un = await on("update", p => { bar.firstChild.style.transform = `scaleX(${p.percent / 100})`; info.textContent = p.percent < 100 ? `İndiriliyor, %${p.percent}` : "Doğrulanıyor…"; });
    try { await api("update_install", { version: u.version }); info.textContent = "Kuruluyor. Anka kapanıp yeni sürümle açılacak."; }
    catch (e) { toast(errText(e), true); bar.hidden = true; [yes, later, no].forEach(b => { b.disabled = false; }); info.textContent = "Kurulamadı, tekrar deneyebilirsin."; }
    finally { un(); }
  };
  // Notlar düz metin gösterilir; başlık ve kalın işaretleri ayıklanır.
  const notes = (u.notes || "").replace(/\r/g, "").split(/\n+SHA-256/)[0].replace(/[*`#]/g, "").trim();
  box.replaceChildren(h("h3", {}, `Anka ${u.version} hazır`), info, notes && h("div.notes", {}, notes), bar, h("div.row", {}, yes, later, no));
  box.hidden = false;
  note.hidden = true;
  note.onclick = showUpdate;
}

document.querySelectorAll("[data-win]").forEach(b => { b.onclick = () => api("window_cmd", { cmd: b.dataset.win }); });
document.addEventListener("contextmenu", e => { if (!e.target.closest("input,.sel,.log,dd")) e.preventDefault(); });

(async () => {
  theme("system");
  try { const v = await api("settings_get"); S.version = v.version; document.documentElement.dataset.anim = v.animations ? "on" : "off"; theme(v.theme); } catch { /* varsayılan */ }
  on("guard", g => toast(`${g.game} normalden yavaş (${sgn(g.alert.fps)}). Oyunlar sayfasındaki Nöbetçi'de sebebi yazıyor.`, true));
  setTimeout(() => checkUpdate(false).catch(() => {}), 2500); // internet yoksa sessizce geç
  await loadMe();
  buildCommands();
  go("home");
  if (REMOTE) document.title = "Anka Mobil";
  setTimeout(() => $("#splash")?.remove(), document.documentElement.dataset.anim === "off" ? 0 : 1100);
  setInterval(tick, 1500);
})();
