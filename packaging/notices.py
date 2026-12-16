"""Prints the licences of everything that is built into the program."""
import json, pathlib, subprocess

meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--format-version", "1"]))
ours = set(meta["workspace_members"])
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}

# Follow normal dependencies only; build tools are not part of the program.
seen, todo = set(), list(ours)
while todo:
    i = todo.pop()
    if i in seen:
        continue
    seen.add(i)
    for d in nodes[i]["deps"]:
        if any(k["kind"] is None for k in d["dep_kinds"]):
            todo.append(d["pkg"])

print("Spark Media Flyout contains the following work of others.\n")
texts = {}
for p in sorted((p for p in meta["packages"] if p["id"] in seen - ours), key=lambda p: (p["name"], p["version"])):
    label = f"{p['name']} {p['version']}"
    print(f"{label}: {p['license'] or 'see its licence file'}")
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")):
            texts.setdefault(f.read_text("utf-8", "replace").strip(), []).append(label)
for f in sorted(pathlib.Path("assets/fonts/licenses").iterdir()):
    texts.setdefault(f.read_text("utf-8").strip(), []).append(f"the font {f.stem.split('-', 1)[1]}")
for text, users in texts.items():
    print("\n" + "=" * 78 + "\n" + ", ".join(dict.fromkeys(users)) + "\n" + "-" * 78 + "\n" + text)
