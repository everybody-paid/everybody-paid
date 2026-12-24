"""Social preview pictures from the chosen cover. Run: python3 look/tools/social.py"""
from covers import poster, same_second
from kit import LOOK, write

for name, draw, (w, h) in (('og', poster, (1200, 630)), ('square', poster, (1080, 1080)),
                           ('repository', poster, (1280, 640)), ('second', same_second, (1080, 1080))):
    write(LOOK / 'social' / f'{name}.svg', draw(w, h), png=w)
print('written', LOOK / 'social')
