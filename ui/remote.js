"use strict";
/* Telefonda çalışırken: aynı arayüz, Rust yerine evdeki bilgisayara HTTP ile bağlanır. */
(() => {
  document.documentElement.dataset.remote = "1";
  const store = { get: k => { try { return localStorage.getItem(k); } catch { return null; } }, set: (k, v) => { try { localStorage.setItem(k, v); } catch { /* gizli sekme */ } } };
  let key = location.hash.slice(1) || store.get("anka");
  if (key) store.set("anka", key);
  history.replaceState(null, "", "/"); // anahtar adres çubuğunda ve geçmişte kalmasın
  let down = false;
  const net = ok => {
    if (down === !ok) return;
    down = !ok;
    document.documentElement.dataset.down = down ? "1" : "0";
  };
  const post = async (cmd, args, extra) => {
    let r;
    // Kısa işler 10 saniyede yanıt vermeli; ölçüm ve tarama gibi uzun işler beklenir.
    const quick = /^(events|live|live_fps|settings_get|top_processes)$/.test(cmd), stop = new AbortController(), timer = quick && setTimeout(() => stop.abort(), 10000);
    try { r = await fetch("/api", { signal: stop.signal, method: "POST", headers: { "X-Anka": key || "", "Content-Type": "application/json" }, body: JSON.stringify({ cmd, args, ...extra }) }); if (r.status === 503) throw 0; }
    catch { net(false); throw "Bilgisayara ulaşılamıyor. Anka açık ve telefon aynı Wi-Fi'de olmalı."; }
    finally { clearTimeout(timer); }
    net(true);
    const v = await r.json();
    if ("err" in v) throw v.err;
    return v.ok;
  };
  // Tema ve animasyon telefona özeldir; bilgisayardaki seçimi değiştirmez.
  const mine = () => JSON.parse(store.get("anka-ayar") || "{}");
  const invoke = async (cmd, args) => {
    if (cmd === "settings_set" && ("theme" in args || "animations" in args)) return store.set("anka-ayar", JSON.stringify({ ...mine(), ...args }));
    const v = await post(cmd, args);
    return cmd === "settings_get" ? { ...v, ...mine() } : v;
  };
  const subs = {};
  let last = null;
  const listen = async (t, f) => { (subs[t] ||= new Set()).add(f); return () => subs[t].delete(f); };
  (async function poll() {
    if (!document.hidden && key) {
      try {
        const e = await post("events", null, last == null ? {} : { since: last });
        if (last != null) for (const [t, p] of e.list) (subs[t] || []).forEach(f => f({ payload: p }));
        last = e.last;
      } catch { /* bağlantı şeridi zaten uyarıyor */ }
    }
    setTimeout(poll, 700);
  })();
  window.__TAURI__ = { core: { invoke }, event: { listen } };
})();
