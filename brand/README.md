# NASAQ brand system 1.0

Open `index.html` in a browser. It is the live brand guide: switch Arabic/English and Night/Day at the top. It opens in Arabic and Night, the product defaults.

| Path | What it is |
| --- | --- |
| `index.html` | Live brand guide and component gallery |
| `DESIGN-GUIDE.md` | The rules, including how to design a new component |
| `css/nasaq.tokens.css` | Design tokens: colour roles (Night and Day), type, space, radius, motion, `@font-face` |
| `css/nasaq.css` | Components (`.n-btn`, `.n-card`, `.n-sidebar`, `.n-toast`, `.n-steps`, `.n-approval`, `.n-diff`, `.n-terminal`, …) |
| `js/nasaq.icons.js` | 66 custom icons; `<i class="n-icon" data-icon="terminal"></i>` |
| `js/nasaq.js` | `Nasaq.setLang`, `Nasaq.setTheme`, `Nasaq.notify`, `Nasaq.ring` |
| `tokens.json` | The same tokens for any other toolchain |
| `flutter/` | `nasaq_theme.dart` and setup notes |
| `assets/logo/` | Mark, app icon and AR/EN lockups as SVG |
| `assets/icons/` | Each icon as SVG plus a sprite |
| `assets/app-icons/` | Windows, macOS, Linux, iOS, Android and web icon sizes |
| `assets/headers/` | Social, GitHub and store banners in Arabic and English |
| `fonts/` | IBM Plex Sans Arabic and IBM Plex Mono as WOFF2, with the OFL licence |
| `sounds/` | 16 interface sounds (WAV) and when each plays |

## Use on a web page

```html
<html lang="ar" dir="rtl" data-theme="dark">
<link rel="stylesheet" href="css/nasaq.tokens.css">
<link rel="stylesheet" href="css/nasaq.css">
<script src="js/nasaq.icons.js"></script>
<script src="js/nasaq.js"></script>

<button class="n-btn n-btn--primary"><i class="n-icon" data-icon="play"></i><span data-ar="بدء التشغيل">Start run</span></button>
<script>Nasaq.notify.success('Run finished', '42 tests passed in 38 s.');</script>
```
