// Generates the original placeholder illustrations served at /img/placeholder/{slug}.svg.
// They are simple geometric drawings made for this project (no third-party images; see ASSETS.md).
// Usage: node scripts/gen-placeholders.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const outDir = join(root, 'public', 'img', 'placeholder');
mkdirSync(outDir, { recursive: true });

const stroke = 'stroke="#134E4A" stroke-width="6" stroke-linejoin="round" stroke-linecap="round"';

// Each icon is drawn inside a 400x300 canvas, centred around (200, 140).
const icons = {
  'ao-thun-nam': `<path d="M150 80 L120 95 L95 135 L125 150 L140 130 L140 215 L260 215 L260 130 L275 150 L305 135 L280 95 L250 80 Q200 110 150 80 Z" fill="#FFFFFF" ${stroke}/>`,
  'ao-so-mi-nam': `<path d="M150 80 L120 95 L95 160 L125 170 L140 130 L140 215 L260 215 L260 130 L275 170 L305 160 L280 95 L250 80 L200 120 Z" fill="#FFFFFF" ${stroke}/><path d="M200 120 L200 215" ${stroke}/><circle cx="200" cy="145" r="4" fill="#134E4A"/><circle cx="200" cy="175" r="4" fill="#134E4A"/>`,
  'quan-nam': `<path d="M150 75 L250 75 L265 225 L215 225 L200 130 L185 225 L135 225 Z" fill="#FFFFFF" ${stroke}/><path d="M150 95 L250 95" ${stroke}/>`,
  'ao-nu': `<path d="M160 80 L130 100 L110 150 L140 158 L150 128 L145 215 L255 215 L250 128 L260 158 L290 150 L270 100 L240 80 Q200 125 160 80 Z" fill="#FFFFFF" ${stroke}/><path d="M185 112 Q200 100 215 112 Q200 124 185 112 Z" fill="#F59E0B" ${stroke}/>`,
  'vay-dam': `<path d="M175 70 L225 70 L230 120 L285 225 L115 225 L170 120 Z" fill="#FFFFFF" ${stroke}/><path d="M170 120 L230 120" ${stroke}/>`,
  'giay-the-thao': `<path d="M95 185 L105 120 L150 125 Q175 160 225 160 L285 170 Q310 175 310 200 L310 210 L95 210 Z" fill="#FFFFFF" ${stroke}/><path d="M95 195 L310 195" ${stroke}/><path d="M160 140 L175 132 M175 150 L190 142" ${stroke}/>`,
  'dep-sandal': `<ellipse cx="200" cy="150" rx="60" ry="95" fill="#FFFFFF" ${stroke}/><path d="M150 120 Q200 165 250 120" fill="none" ${stroke}/><path d="M200 140 L200 95" ${stroke}/>`,
  'tui-xach': `<path d="M120 115 L280 115 L295 225 L105 225 Z" fill="#FFFFFF" ${stroke}/><path d="M160 115 Q160 65 200 65 Q240 65 240 115" fill="none" ${stroke}/>`,
  'mu-non': `<path d="M130 170 Q130 90 200 90 Q270 90 270 170 Z" fill="#FFFFFF" ${stroke}/><path d="M110 170 L320 170 Q320 190 270 190 L130 190 Q110 190 110 170 Z" fill="#FFFFFF" ${stroke}/>`,
  'do-gia-dung': `<path d="M130 120 L270 120 L260 220 L140 220 Z" fill="#FFFFFF" ${stroke}/><path d="M120 120 L280 120" ${stroke}/><path d="M270 140 Q305 150 268 185" fill="none" ${stroke}/><path d="M175 100 Q170 85 180 75 M205 100 Q200 85 210 75" fill="none" ${stroke}/>`,
  'trang-tri': `<path d="M165 225 L155 160 L245 160 L235 225 Z" fill="#FFFFFF" ${stroke}/><path d="M200 160 L200 105" ${stroke}/><ellipse cx="175" cy="105" rx="25" ry="14" fill="#5EEAD4" ${stroke}/><ellipse cx="225" cy="90" rx="25" ry="14" fill="#5EEAD4" ${stroke}/>`,
  default: `<rect x="130" y="85" width="140" height="120" rx="12" fill="#FFFFFF" ${stroke}/><circle cx="170" cy="125" r="14" fill="#F59E0B"/><path d="M135 195 L185 150 L215 175 L240 155 L268 195" fill="none" ${stroke}/>`,
};

const backgrounds = ['#CCFBF1', '#E0F2FE', '#FEF3C7', '#FCE7F3', '#EDE9FE', '#DCFCE7'];

let i = 0;
for (const [slug, icon] of Object.entries(icons)) {
  const bg = backgrounds[i++ % backgrounds.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300" width="400" height="300" role="img" aria-label="${slug}">
<rect width="400" height="300" fill="${bg}"/>
<circle cx="200" cy="150" r="120" fill="#FFFFFF" opacity="0.45"/>
${icon}
</svg>
`;
  writeFileSync(join(outDir, `${slug}.svg`), svg);
}

const favicon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="64" height="64">
<rect width="64" height="64" rx="14" fill="#0F766E"/>
<path d="M32 50 L32 30" stroke="#FFFFFF" stroke-width="5" stroke-linecap="round"/>
<path d="M32 32 Q18 32 16 18 Q30 18 32 32 Z" fill="#FFFFFF"/>
<path d="M32 28 Q44 28 48 14 Q34 14 32 28 Z" fill="#5EEAD4"/>
</svg>
`;
writeFileSync(join(root, 'public', 'favicon.svg'), favicon);
console.log(`wrote ${Object.keys(icons).length} placeholders and favicon.svg`);
