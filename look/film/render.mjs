// node look/film/render.mjs            storyboard.png: eight key frames with their times
// node look/film/render.mjs video      first-ten.mp4, 30 frames a second, no sound. No browser needed.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { filmFrame, LENGTH } from './film.js';

const here = fileURLToPath(new URL('.', import.meta.url));
const work = mkdtempSync(join(tmpdir(), 'film-'));
const fonts = join(work, 'fonts.conf');
writeFileSync(fonts, `<?xml version="1.0"?><fontconfig><dir>${join(here, '..', 'fonts')}</dir><cachedir>${join(work, 'cache')}</cachedir></fontconfig>`);
const env = { ...process.env, PANGOCAIRO_BACKEND: 'fontconfig', FONTCONFIG_FILE: fonts };
const draw = (svg, png, width) => execFileSync('rsvg-convert', ['-w', String(width), '-o', png], { input: svg, env });

try {
  if (process.argv[2] === 'video') {
    for (let i = 0; i < LENGTH * 30; i += 1) draw(filmFrame(i / 30), join(work, `${String(i).padStart(4, '0')}.png`), 1920);
    execFileSync('ffmpeg', ['-y', '-loglevel', 'error', '-framerate', '30', '-i', join(work, '%04d.png'), '-c:v', 'libx264', '-crf', '18', '-pix_fmt', 'yuv420p', join(here, 'first-ten.mp4')]);
  } else {
    const times = [0, 1.75, 2.3, 3.0, 3.6, 5.0, 7.0, 9.5];
    const stills = times.map((t) => {
      const png = join(work, `at-${t}.png`);
      draw(filmFrame(t).replace(/<\/svg>$/, `<rect x="1660" y="24" width="236" height="92" rx="18" fill="#fff"/><text x="1778" y="88" font-family="Archivo" font-weight="800" font-size="56" text-anchor="middle" fill="#0d0f0a">${t.toFixed(2)} s</text></svg>`), png, 640);
      return png;
    });
    execFileSync('montage', ['-font', join(here, '..', 'fonts', 'Archivo-Variable.ttf'), ...stills, '-tile', '2x', '-geometry', '+8+8', '-background', '#8a8f7e', join(here, 'storyboard.png')], { stdio: 'ignore' });
  }
} finally {
  rmSync(work, { recursive: true, force: true });
}
