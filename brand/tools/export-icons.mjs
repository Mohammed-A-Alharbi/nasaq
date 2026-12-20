// node tools/export-icons.mjs  ->  assets/icons/*.svg + nasaq-icons.sprite.svg (for flutter_svg / React)
import { createRequire } from 'module'; import fs from 'fs'; import path from 'path'; import { fileURLToPath } from 'url';
const here = path.dirname(fileURLToPath(import.meta.url)); const require = createRequire(import.meta.url);
const { ICONS, svg } = require('../js/nasaq.icons.js'); const out = path.join(here, '../assets/icons'); fs.mkdirSync(out, { recursive: true });
let sprite = '<svg xmlns="http://www.w3.org/2000/svg" style="display:none">';
for (const n of Object.keys(ICONS)) { fs.writeFileSync(path.join(out, n + '.svg'), svg(n).replace(' aria-hidden="true"', '') + '\n'); sprite += `<symbol id="n-${n}" viewBox="0 0 24 24">${ICONS[n]}</symbol>`; }
fs.writeFileSync(path.join(out, 'nasaq-icons.sprite.svg'), sprite + '</svg>\n'); console.log(Object.keys(ICONS).length + ' icons');
