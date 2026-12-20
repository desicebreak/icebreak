"""The key codes scripts/ui-session presses: Linux input codes by name, and the
characters `type` can enter on the US layout, with whether each needs Shift."""

KEYS = {
    'esc': 1, 'backspace': 14, 'tab': 15, 'enter': 28, 'ctrl': 29, 'shift': 42,
    'alt': 56, 'space': 57, 'home': 102, 'up': 103, 'pageup': 104, 'left': 105,
    'right': 106, 'end': 107, 'down': 108, 'pagedown': 109, 'delete': 111,
    'f10': 68, 'menu': 127,
}
KEYS.update(zip('abcdefghijklmnopqrstuvwxyz',
                [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44]))
KEYS.update(zip('1234567890', range(2, 12)))
CHARACTERS = {character: (code, False) for character, code in KEYS.items() if len(character) == 1}
CHARACTERS.update({character.upper(): (code, True) for character, code in KEYS.items()
                   if len(character) == 1 and character.isalpha()})
CHARACTERS.update({' ': (57, False), '-': (12, False), '=': (13, False), ';': (39, False),
                   "'": (40, False), ',': (51, False), '.': (52, False), '/': (53, False),
                   '!': (2, True), '@': (3, True), '#': (4, True), '_': (12, True),
                   ':': (39, True), '?': (53, True), '(': (10, True), ')': (11, True),
                   '`': (41, False), '~': (41, True), '[': (26, False), ']': (27, False),
                   '{': (26, True), '}': (27, True), '\\': (43, False), '|': (43, True),
                   '"': (40, True), '<': (51, True), '>': (52, True), '$': (5, True),
                   '%': (6, True), '^': (7, True), '&': (8, True), '*': (9, True), '+': (13, True)})
