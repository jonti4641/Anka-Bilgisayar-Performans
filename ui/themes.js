"use strict";
/* Temalar. Sıra: zemin, kenar şeridi, kart, vurgulu kart, çizgi, yazı, soluk yazı, ana renk, ana renk üstü yazı, iyi, uyarı, kötü.
   "GitHub" grubundakiler, adları yazılı açık kaynak projelerin renk paletlerinden uyarlandı (bkz. README). */
const THEMES = [
  ["dark", "Anka Koyu", "Anka", 1, "19161c 141216 221e26 2b2630 39323f f0ebf1 a99fae f5643c 1d0b05 63cda5 f3b651 ff7b7f"],
  ["light", "Anka Açık", "Anka", 0, "f4f1f4 ebe6eb ffffff f7f4f7 ddd5dd 241f28 6b6270 c93d1a ffffff 1b7a58 8f5b00 c02b38"],
  ["gece", "Gece Yarısı", "Anka", 1, "000000 000000 0d0d0f 18181b 26262b f2f2f4 9b9ba3 ff6a3d 1a0700 5fd3a4 f5b84a ff7a80"],
  ["devre", "Devre Kartı", "Anka", 1, "062b30 04222a 0b3a40 124a50 1c5f64 e6f4ef 9cc4bf e3b341 231800 6fe0b0 f0c65a ff948d", "devre"],
  ["maker", "Maker Açık", "Anka", 0, "eef4f3 dfeae9 ffffff f3f8f7 c7dad8 12302f 4a6664 007a7e ffffff 1d7a4d 8a5a00 b8322f"],
  ["kor", "Kor", "Anka", 1, "1c0f0e 150a09 281614 351d1a 4a2a26 fbece6 c4a096 ff5733 200600 86cf9a f5b64c ff8a8a", "kor"],
  ["okyanus", "Okyanus", "Anka", 1, "0b1a2b 081422 12263c 1a324d 27435f e8f1fa 98b0c8 4cb8ff 00182a 63d8b5 f2c063 ff8a8f"],
  ["orman", "Orman", "Anka", 1, "121b14 0d150f 1a261c 243427 34493a e9f2e8 a0b5a2 86d072 0b1f06 7ddba4 e9c25f ff8f86"],
  ["lavanta", "Lavanta", "Anka", 0, "f3f0fa e8e3f5 ffffff f6f3fc d7cfea 2a2340 665d80 6b46c8 ffffff 1f7a58 86590a b92d4c"],
  ["kiraz", "Kiraz Çiçeği", "Anka", 0, "fdf1f3 f8e3e8 ffffff fdf5f7 ecccd4 3a1d27 7d5562 c2335f ffffff 237a52 875a05 b3261e"],
  ["col", "Çöl", "Anka", 0, "f7f0e4 efe4d1 fffaf1 f9f1e2 dfd0b5 37291a 735f47 b04a12 ffffff 3c752a 845700 b0312a"],
  ["fosfor", "Fosfor Ekran", "Anka", 1, "050a06 030704 0a130c 101d13 1c3322 b9f7c4 74ab80 4dff7c 00210a 4dff7c ffd95e ff8d7a", "fosfor"],

  ["dracula", "Dracula", "GitHub", 1, "282a36 21222c 343746 3f4256 4d5169 f8f8f2 b3b8d4 bd93f9 1d1430 50fa7b f1fa8c ffa0a0"],
  ["nord", "Nord", "GitHub", 1, "2e3440 272c36 3b4252 434c5e 4c566a eceff4 b6c0d2 88c0d0 14272e bfd2af ebcb8b f5bdc2"],
  ["mocha", "Catppuccin Mocha", "GitHub", 1, "1e1e2e 181825 282839 313244 45475a cdd6f4 a6adc8 cba6f7 1e1033 a6e3a1 f9e2af f38ba8"],
  ["latte", "Catppuccin Latte", "GitHub", 0, "eff1f5 e6e9ef ffffff f4f6f9 ccd0da 4c4f69 5f6279 8839ef ffffff 2c7a1d 8f5700 ca0e37"],
  ["gruvbox", "Gruvbox", "GitHub", 1, "282828 1d2021 32302f 3c3836 504945 ebdbb2 bdae93 fe8019 241000 b8bb26 fabd2f ff9383"],
  ["tokyo", "Tokyo Gecesi", "GitHub", 1, "1a1b26 16161e 212331 292c3d 3a3f58 c0caf5 9099bd 7aa2f7 0c1530 73daca e0af68 f7899c"],
  ["onedark", "One Dark", "GitHub", 1, "282c34 21252b 2f343e 3a404b 474e5b d7dae0 a7aebb 61afef 0a1c2b 98c379 e5c07b f29da5"],
  ["solarized", "Solarized Açık", "GitHub", 0, "fdf6e3 eee8d5 fffbf0 f7f0dc ddd6c1 073642 546a70 1f6fa8 ffffff 5a6b00 846100 c02a27"],
  ["rosepine", "Rosé Pine", "GitHub", 1, "191724 14121e 1f1d2e 26233a 3a3654 e0def4 a5a1bd ebbcba 2b1615 9ccfd8 f6c177 f08ba9"],
  ["everforest", "Everforest", "GitHub", 1, "2d353b 272e33 343f44 3d484d 4f585e d3c6aa b1b9ad a7c080 18210f b7cc97 dec189 f4b3b4"],
  ["kanagawa", "Kanagawa", "GitHub", 1, "1f1f28 16161d 2a2a37 363646 4a4a60 dcd7ba a8a58f 7e9cd8 0d1730 98bb6c e6c384 ff8590"],
  ["nightowl", "Night Owl", "GitHub", 1, "011627 010f1c 0b253a 12314a 1f4562 d6deeb 8fabc4 c792ea 220f30 5fe39a ecc48d ff8783"],
  ["synthwave", "Synthwave '84", "GitHub", 1, "262335 1e1829 30294a 3b3259 504575 ffffff bfb3d6 ff7edb 330a28 72f1b8 fede5d ff8f97", "synth"],
].map(([id, name, group, dark, c, fx]) => ({ id, name, group, dark: !!dark, fx: fx || "", c: c.split(" ").map(x => "#" + x) }));
const THEME_VARS = ["--bg", "--rail", "--card", "--raise", "--line", "--text", "--dim", "--ember", "--ember-ink", "--ok", "--warn", "--bad"];
