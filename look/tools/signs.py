"""The sign, the wordmark and the app icons. Run: python3 look/tools/signs.py"""
from kit import INK, LOOK, PAPER, VEST, document, measure, sign, tile, wordmark, write

OUT = LOOK / 'sign'

write(OUT / 'sign.svg', document(100, 100, sign(0, 0, 100, 'currentColor')))
write(OUT / 'icon.svg', document(512, 512, tile(0, 0, 512, radius=0)))
write(OUT / 'favicon.svg', document(64, 64, tile(0, 0, 64)))
for size in (64, 180, 192, 512):
    write(OUT / f'icon-{size}.svg', document(size, size, tile(0, 0, size, radius=0)), png=size)
    (OUT / f'icon-{size}.svg').unlink()
# Android masks up to a fifth on every side: the sign sits inside the safe circle.
write(OUT / 'icon-maskable-512.svg', document(512, 512, sign(72, 72, 368), VEST), png=512)
(OUT / 'icon-maskable-512.svg').unlink()

width = measure('Everybody Paid', 100, 820, 112, -0.022)
for suffix, ink in (('', INK), ('-on-dark', PAPER)):
    write(OUT / f'wordmark{suffix}.svg', document(int(width) + 2, 104, wordmark(0, 78, 100, ink)))
    write(OUT / f'lockup{suffix}.svg', document(int(width) + 132, 104, tile(0, 2, 100) + wordmark(128, 80, 100, ink)))
