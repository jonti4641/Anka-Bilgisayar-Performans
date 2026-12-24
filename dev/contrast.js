// node dev/contrast.js : her temada yazıların okunabilirliğini (WCAG) denetler.
const fs = require("fs"), path = require("path");
const THEMES = new Function(fs.readFileSync(path.join(__dirname, "../ui/themes.js"), "utf8").replace('"use strict";', "") + ";return THEMES")();
const rgb = h => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16));
const lum = c => { const [r, g, b] = c.map(v => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const cr = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const mix = (a, b, p) => a.map((v, i) => v * p + b[i] * (1 - p));
let bad = 0; const ids = new Set();
for (const t of THEMES) {
  if (t.c.length !== 12 || t.c.some(x => !/^#[0-9a-f]{6}$/.test(x)) || ids.has(t.id)) { console.log("BOZUK", t.id); bad++; }
  ids.add(t.id);
  const [bg, rail, card, raise, line, text, dim, acc, ink, ok, warn, no] = t.c.map(rgb), soft = c => mix(c, card, t.dark ? 0.14 : 0.1);
  const need = (n, r, min) => { if (r < min) { console.log(`${t.id.padEnd(11)} ${n.padEnd(14)} ${r.toFixed(2)} < ${min}`); bad++; } };
  for (const [n, s] of [["zemin", bg], ["kart", card], ["vurgulu", raise], ["şerit", rail]]) { need("yazı/" + n, cr(text, s), 7 * 0.75); need("soluk/" + n, cr(dim, s), 4.5); }
  need("düğme", cr(ink, acc), 4.5); need("ana/kart", cr(acc, card), 3); need("ana/yumuşak", cr(acc, soft(acc)), 3);
  need("iyi", cr(ok, soft(ok)), 4.5); need("uyarı", cr(warn, soft(warn)), 4.5); need("kötü", cr(no, soft(no)), 4.5); need("uyarı/kart", cr(warn, card), 4.5);
}
console.log(THEMES.length, "tema,", bad, "sorun"); process.exit(bad ? 1 : 0);
