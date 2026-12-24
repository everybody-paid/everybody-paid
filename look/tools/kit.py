"""Colours, type as outlines and the sign. Everything that draws uses these; no font is needed to show the result."""
import re
import subprocess
from functools import lru_cache
from pathlib import Path

LOOK = Path(__file__).resolve().parent.parent
FONT = LOOK / 'fonts' / 'Archivo-Variable.ttf'

VEST = '#C6F432'   # the one colour: high-visibility green-yellow, the vest on a building site
INK = '#0D0F0A'    # black with the same hue
PAPER = '#F6F7F1'
NIGHT = '#141610'
STONE = '#8A8F7E'
WHITE = '#FFFFFF'


@lru_cache(maxsize=None)
def _shape(text, size, wght, wdth):
    out = subprocess.run(
        ['hb-view', str(FONT), f'--variations=wght={wght},wdth={wdth}', '--features=tnum,kern',
         '--output-format=svg', '--margin=0', f'--font-size={size}', f'--text={text}'],
        check=True, capture_output=True, text=True).stdout
    width = float(re.search(r'<svg[^>]* width="([\d.]+)"', out).group(1))
    glyphs = {}
    for gid, body in re.findall(r'<g id="(glyph-\d+-\d+)">(.*?)</g>', out, re.S):
        found = re.search(r'd="([^"]*)"', body)
        glyphs[gid] = found.group(1).strip() if found else ''
    uses = [(g, float(x), float(y)) for g, x, y in
            re.findall(r'<use xlink:href="#(glyph-\d+-\d+)" x="([-\d.]+)" y="([-\d.]+)"', out)]
    return width, tuple((glyphs[g], x, y) for g, x, y in uses)


def measure(text, size, wght=600, wdth=100, track=0.0):
    width, uses = _shape(text, size, wght, wdth)
    return width + track * size * max(len(uses) - 1, 0)


def text(string, x, y, size, fill=INK, wght=600, wdth=100, track=0.0, anchor='start'):
    """A line of type as paths. y is the baseline, track is in em."""
    width, uses = _shape(string, size, wght, wdth)
    total = width + track * size * max(len(uses) - 1, 0)
    left = x - {'start': 0, 'middle': total / 2, 'end': total}[anchor]
    base = uses[0][2] if uses else 0
    paths = ''.join(
        f'<path transform="translate({left + gx + i * track * size:.2f} {y + gy - base:.2f})" d="{d}"/>'
        for i, (d, gx, gy) in enumerate(uses) if d)
    return f'<g fill="{fill}">{paths}</g>'


# The sign on a 100 x 100 field: one beam (paid once), three columns that reach the same line at the same time
# (everybody), and under each the slice that is kept back (the holdback account).
COLUMNS = ((13, 27), (49, 20), (78, 13))


def sign(x, y, size, ink=INK, feet=None):
    k = size / 100
    beam = 'M13 20a7 7 0 0 1 7-7h64a7 7 0 0 1 7 7v10H13z'
    columns = ''.join(f'<rect x="{cx}" y="29" width="{w}" height="40" />' for cx, w in COLUMNS)
    slices = ''.join(f'<rect x="{cx}" y="75" width="{w}" height="13" rx="2" />' for cx, w in COLUMNS)
    return (f'<g transform="translate({x} {y}) scale({k})"><g fill="{ink}"><path d="{beam}"/>{columns}</g>'
            f'<g fill="{feet or ink}">{slices}</g></g>')


def tile(x, y, size, ground=VEST, ink=INK, radius=0.22):
    return f'<rect x="{x}" y="{y}" width="{size}" height="{size}" rx="{size * radius}" fill="{ground}"/>' + \
        sign(x + size * 0.08, y + size * 0.085, size * 0.84, ink)


def wordmark(x, y, size, fill=INK, anchor='start'):
    return text('Everybody Paid', x, y, size, fill, wght=820, wdth=112, track=-0.022, anchor=anchor)


def document(width, height, body, ground=None):
    back = f'<rect width="{width}" height="{height}" fill="{ground}"/>' if ground else ''
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
            f'viewBox="0 0 {width} {height}">{back}{body}</svg>\n')


def write(path, svg, png=None):
    """Writes the SVG and, when a width is given, the PNG beside it."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(svg)
    if png:
        subprocess.run(['rsvg-convert', '-w', str(png), str(path), '-o', str(path.with_suffix('.png'))], check=True)
