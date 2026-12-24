"""Three covers, one idea each, in three shapes. No amount is drawn: none is invented.

    python3 look/tools/covers.py               writes look/covers/<idea>-<shape>.svg and .png
    python3 look/tools/covers.py screen.png    writes product-<shape>: the chosen poster with a real phone screen
"""
import base64
import struct
import sys
from pathlib import Path

from kit import (INK, LOOK, NIGHT, PAPER, STONE, VEST, WHITE, document, measure, sign, text, tile, write)

SHAPES = {'16x9': (1920, 1080), '1x1': (1080, 1080), '1200x630': (1200, 630)}
TRADES = ('Builder', 'Electrician', 'Painter')
BIG = {'wght': 860, 'wdth': 112, 'track': -0.035}


def fit(string, width, **style):
    """The size at which a line is exactly `width` wide."""
    return 100 * width / measure(string, 100, **{'wght': 600, 'wdth': 100, **style})


def check(cx, cy, r, stroke):
    return (f'<path d="M{cx - r * .46} {cy + r * .02}l{r * .32} {r * .34}l{r * .62} {-r * .66}" fill="none" '
            f'stroke="{stroke}" stroke-width="{r * .24}" stroke-linecap="round" stroke-linejoin="round"/>')


def poster(w, h):
    """The words are the picture: two lines as wide as the cover, on the colour of a site vest."""
    m = w * 0.06
    size = min(fit('Everybody', w - 2 * m, **BIG), h * (0.34 if w > h else 0.24))
    top = h * 0.07 if w > h else (h - size * 2.45) / 2
    body = text('Everybody', m - size * .03, top + size * .76, size, INK, **BIG)
    body += text('Paid.', m - size * .03, top + size * 1.66, size, INK, **BIG)
    # Beside the second word: the sign, the size of the capitals.
    mark = size * .98
    body += sign(w - m - mark * .87, top + size * .84, mark)
    line = 'One payment. The whole site.'
    body += text(line, m, h - m * .9 if w > h else top + size * 2.36, fit(line, w - 2 * m, wght=700), INK, wght=700)
    return document(w, h, body, VEST)


def streams(x, y, w, h, names, ink=PAPER):
    """One block above, three streams, one level line where all of them arrive."""
    centres = [x + w * f for f in (1 / 6, 1 / 2, 5 / 6)]
    widths = [w * f for f in (0.19, 0.135, 0.085)]
    bar_y, bar_h = y + h * 0.17, h * 0.11
    foot = y + h * (0.73 if names else 0.86)
    r = w * (0.135 if names else 0.14)
    out = f'<rect x="{x + w * .3}" y="{y}" width="{w * .4}" height="{h * .11}" rx="{h * .025}" fill="{ink}"/>'
    out += f'<rect x="{x + w * .5 - w * .08}" y="{y + h * .1}" width="{w * .16}" height="{bar_y - y - h * .1 + 2}" fill="{VEST}"/>'
    left, right = centres[0] - widths[0] / 2, centres[2] + widths[2] / 2
    out += f'<rect x="{left}" y="{bar_y}" width="{right - left}" height="{bar_h}" rx="{bar_h * .2}" fill="{VEST}"/>'
    for cx, width, name in zip(centres, widths, names or TRADES):
        out += f'<rect x="{cx - width / 2}" y="{bar_y + bar_h / 2}" width="{width}" height="{foot - bar_y - bar_h / 2}" fill="{VEST}"/>'
        out += f'<circle cx="{cx}" cy="{foot}" r="{r}" fill="{VEST}"/>' + check(cx, foot, r, INK)
        if names:
            out += text(name, cx, y + h, min(w * .066, h * .08), ink, wght=700, anchor='middle')
    return out


def same_second(w, h):
    """The chain at the moment of arrival: three drops reach one line together."""
    if w == h:
        m = w * .07
        size = fit('Everybody Paid', w - 2 * m, **BIG)
        body = text('Everybody Paid', w / 2, m + size * .75, size, PAPER, anchor='middle', **BIG)
        body += text('All in the same second.', w / 2, m + size * 1.75, size * .62, VEST, wght=700, anchor='middle')
        body += streams(w * .1, h * .34, w * .8, h * .58, TRADES)
        return document(w, h, body, NIGHT)
    m = w * .05
    size = fit('Everybody', w * .43, **BIG)
    body = text('Everybody', m, h * .36, size, PAPER, **BIG) + text('Paid.', m, h * .36 + size * .93, size, PAPER, **BIG)
    for i, line in enumerate(('All in the', 'same second.')):
        body += text(line, m, h * .72 + i * size * .46, size * .42, VEST, wght=720, wdth=108)
    body += streams(w * .53, h * .09, w * .43, h * .82, TRADES)
    return document(w, h, body, NIGHT)


def note(x, y, w, h, name):
    """A notification: who, "Paid", now."""
    pad = h * .2
    out = f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{h * .28}" fill="{WHITE}"/>'
    out += tile(x + pad, y + pad, h - 2 * pad)
    left = x + h + pad * .4
    out += text(name, left, y + h * .43, h * .25, STONE, wght=640)
    out += text('Paid', left, y + h * .79, h * .36, INK, wght=860, wdth=112)
    out += text('now', x + w - pad * 1.4, y + h * .43, h * .2, STONE, wght=560, anchor='end')
    out += f'<circle cx="{x + w - pad * 2}" cy="{y + h * .68}" r="{h * .15}" fill="{VEST}"/>'
    return out + check(x + w - pad * 2, y + h * .68, h * .15, INK)


def three_phones(w, h):
    """What lands on three phones at once: the moment, as anyone knows it from their own lock screen."""
    wide = w > h
    m = w * .055
    if wide:
        size = fit('Everybody', w * .40, **BIG)
        body = text('Everybody', m, h * .47, size, PAPER, **BIG) + text('Paid.', m, h * .47 + size * .93, size, VEST, **BIG)
        cw, ch = w * .43, h * .235
        x, y = w - m - cw, h * .09
    else:
        size = fit('Everybody Paid', w - 2 * m, **BIG)
        body = text('Everybody Paid', w / 2, m + size, size, PAPER, anchor='middle', **BIG)
        cw, ch = w - 2 * m, h * .205
        x, y = m, h * .24
    for i, name in enumerate(TRADES):
        body += note(x, y + i * ch * 1.2, cw, ch, name)
    return document(w, h, body, INK)


def with_screen(w, h, picture):
    """The chosen poster with the running product in it: `picture` is a PNG of a real phone screen."""
    data = picture.read_bytes()
    pw, ph = struct.unpack('>II', data[16:24])
    wide = w > h
    height = h * (1.02 if wide else .62)
    width = height * pw / ph
    if width > w * (.34 if wide else .6):
        width = w * (.34 if wide else .6)
        height = width * ph / pw
    x = w - width - w * .06 if wide else (w - width) / 2
    y = h * .09 if wide else h - height + h * .06
    frame, round_ = width * .035, width * .11
    href = 'data:image/png;base64,' + base64.b64encode(data).decode()
    m = w * .055
    size = fit('Everybody', (x - m * 1.8) if wide else w - 2 * m, **BIG)
    top = h * (.13 if wide else .05)
    body = text('Everybody', m, top + size * .76, size, INK, **BIG) + text('Paid.', m, top + size * 1.66, size, INK, **BIG)
    if wide:
        for i, line in enumerate(('One payment.', 'The whole site.')):
            body += text(line, m, h - m * 2.1 + i * size * .36, size * .31, INK, wght=700)
    body += (f'<defs><clipPath id="screen"><rect x="{x}" y="{y}" width="{width}" height="{height}" rx="{round_}"/></clipPath></defs>'
             f'<rect x="{x - frame}" y="{y - frame}" width="{width + 2 * frame}" height="{height + 2 * frame}" rx="{round_ + frame}" fill="{INK}"/>'
             f'<image x="{x}" y="{y}" width="{width}" height="{height}" preserveAspectRatio="xMidYMin slice" clip-path="url(#screen)" href="{href}"/>')
    return document(w, h, body, VEST)


IDEAS = {'poster': poster, 'same-second': same_second, 'three-phones': three_phones}

if __name__ == '__main__':
    if len(sys.argv) > 1:
        for shape, (w, h) in SHAPES.items():
            write(LOOK / 'covers' / f'product-{shape}.svg', with_screen(w, h, Path(sys.argv[1])), png=w)
        raise SystemExit
    for idea, draw in IDEAS.items():
        for shape, (w, h) in SHAPES.items():
            write(LOOK / 'covers' / f'{idea}-{shape}.svg', draw(w, h), png=w)
    print('written', LOOK / 'covers')
