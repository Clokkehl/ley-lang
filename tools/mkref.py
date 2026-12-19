"""Helper used while authoring examples/reference: write files under a project folder."""
import os, textwrap, sys
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "examples", "reference")

def W(proj, name, text):
    path = os.path.join(ROOT, proj, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        f.write(textwrap.dedent(text).lstrip("\n"))

TOML_DAY = '[project]\nname = "example"\nseed = 1\n\n[time]\ntick = "day"\nunits = { week = 7 }\n'
