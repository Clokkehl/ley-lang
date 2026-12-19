"""Each case: (name, program text, text the friendly message must contain, line the error points at or None).
These pin down the wording of the most common mistakes, so a change that makes a message worse fails a test."""
CASES = [
    ("unknown variable", 'scene a\n  when true\n  gold = 1\n', "gold", None),
    ("unknown function", 'scene a\n  when true\n  x = flub(2)\n', "flub", 3),
    ("division by zero", 'n: int = 0\nscene a\n  when true\n  n = 5 / 0\n', "zero", 4),
    ("stop outside loop", 'scene a\n  when true\n  stop\n', "stop", 3),
    ("skip outside loop", 'scene a\n  when true\n  skip\n', "skip", 3),
    ("int holds fraction", 'n: int = 0\nscene a\n  when true\n  n = 3.5\n', "int", None),
    ("int of fraction", 'n: int = 0\nscene a\n  when true\n  n = int(3.5)\n', "round", None),
    ("chance out of range", 'scene a\n  when true\n  x = chance(25)\n', "chance", 3),
    ("missing map key", 'm = {"a": 1}\nz: int = 0\nscene a\n  when true\n  z = m["b"]\n', "b", 5),
    ("list position out of range", 'xs = [1, 2]\nz: int = 0\nscene a\n  when true\n  z = xs[5]\n', "5", 5),
    ("max of empty", 'xs = []\nz: int = 0\nscene a\n  when true\n  z = max(xs)\n', "empty", 5),
    ("name clash scene and variable", 'cave: int = 0\nscene cave\n  when true\n', "cave", None),
    ("loop variable shadows", 'n: int = 0\nscene a\n  when true\n  for each n in 1..3\n    n = 1\n', "n", None),
    ("tab character", 'scene a\n\twhen true\n', "tab", 2),
    ("unclosed text", 'scene a\n  when true\n  "hello {x\n', "closing quote", 3),
    ("if without colon in text", 'scene a\n  when true\n  "{if x "y"}"\n', "if", 3),
    ("hub option without block", 'scene a\n  when true\n  hub\n    "Go"\n', "", None),
    ("goto is not a thing", 'scene a\n  when true\n  goto b\n', "not a statement", 3),
    ("typo suggests a word", 'scene a\n  when true\n  hub\n    "Go"\n      retrun\n', "not a statement", 5),
]
