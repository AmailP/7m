#!/usr/bin/env python3
"""A model's card and the identity inside its file ("Card" and "Identity" in models/README.md).

    python3 models/shared/identity.py identify FILE       which model a .glb is (models/build.sh --identify FILE)
    python3 models/shared/identity.py stamp DIR FILE [SOURCES]
                                                   write into FILE what the card in DIR/README.md says. SOURCES is the
                                                   list of the build's sources (`in` lines, a file of the build's own, not built.txt): the card's line is
                                                   added to it. Without it the file is its own source.

Standard library only. The identity is in the glTF `asset` block: `copyright`, and in its `extras` `m7_model` and
`m7_sources`. Shapes, nodes, materials and the binary part keep their bytes."""
import hashlib, json, os, re, struct, subprocess, sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
WORDS = ("Licence", "Group", "Credit", "Measured from")      # the card's words; Credit may stand more than once, or not at all
FAMILIES = ("cars", "people", "trees", "landmarks")
CC_BY = "https://creativecommons.org/licenses/by/4.0/"
SHARED = ("models/build.sh", "models/shared/")               # tools of every model: not in a model's fingerprint


def stop(text):
    sys.exit("identity.py: " + text)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read(path):
    with open(os.path.join(ROOT, path), "rb") as f:
        return f.read()


def card(folder):
    """The card's lines as they stand, and what they say: {word: [text, ...]}."""
    path = folder + "/README.md"
    text = read(path).decode()
    m = re.match(r"# [^\n]+\n\n((?:- [^\n]+\n)+)\n", text)
    if not m:
        stop("%s has no card under its title (%s)" % (path, ", ".join(WORDS)))
    said = {}
    for line in m.group(1).splitlines():
        word, colon, rest = line[2:].partition(": ")
        if not colon or word not in WORDS or (word in said and word != "Credit"):
            stop("%s: not a line of a card: %r" % (path, line))
        said.setdefault(word, []).append(rest.strip())
    if list(said) != [w for w in WORDS if w in said]:
        stop("%s: the card's words come in the order %s" % (path, ", ".join(WORDS)))
    for word in WORDS:
        if word not in said and word != "Credit":
            stop("%s: the card does not say %r" % (path, word))
    group = said["Group"][0]
    if group not in ("ours", "open"):
        stop("%s: Group is 'ours' or 'open', not %r" % (path, group))
    if group == "open" and "Credit" not in said:
        stop("%s: what is measured on open data owes a Credit" % path)
    return m.group(1), said


def out_of(folder, said):
    """Where the model's finished file is kept."""
    family, key = folder.split("/")[1:]
    return {"cars": "assets/cars/%s/%s.glb" % (key, key), "people": "assets/models/people/%s.glb" % key}.get(
        family, "assets/overrides/%s/models/%s.glb" % (said["Group"][0], key))


def lines(text):
    """A list of sources, or a built.txt: [(word, checksum, path)]."""
    return [tuple(l.split()) for l in text.splitlines() if len(l.split()) == 3]


def shared(path):
    return path == SHARED[0] or path.startswith(SHARED[1])


def fingerprint(entries):
    """Of the model's own sources and its card."""
    own = sorted("%s %s\n" % (path, h) for what, h, path in entries if what in ("in", "card") and not shared(path))
    return sha("".join(own).encode())


def parts(data, name):
    if data[:4] != b"glTF" or len(data) < 20:
        stop("%s is no .glb" % name)
    n = struct.unpack("<I", data[12:16])[0]
    try:
        return json.loads(data[20:20 + n]), data[20 + n:]
    except (ValueError, RecursionError):
        stop("%s is no .glb" % name)


def stamp(folder, file, sources=None):
    folder = folder.rstrip("/")
    text, said = card(folder)
    print_ = "none"
    if sources:
        with open(sources) as f:
            entries = [e for e in lines(f.read()) if e[0] == "in"]
        line = ("card", sha(text.encode()), folder + "/README.md")
        with open(sources, "w") as f:
            f.writelines("%-4s %s  %s\n" % e for e in entries + [line])
        print_ = fingerprint(entries + [line])
    with open(file, "rb") as f:
        doc, rest = parts(f.read(), file)
    asset = doc["asset"]
    asset["copyright"] = "Licence: %s." % said["Licence"][0]
    for credit in said.get("Credit", []):       # (what is under CC BY asks for its licence's address and a word on the change)
        asset["copyright"] += " Credit: %s%s." % (credit, " (%s; figures adapted from it)" % CC_BY if "CC BY 4.0" in credit else "")
    asset["extras"] = {"m7_model": folder.split("/")[-1], "m7_sources": print_}
    j = json.dumps(doc, separators=(",", ":"), ensure_ascii=False).encode()
    j += b" " * (-len(j) % 4)
    with open(file, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 20 + len(j) + len(rest)) + struct.pack("<I4s", len(j), b"JSON") + j + rest)


def git(*args):
    """What git prints, or nothing where there is no git or no history."""
    try:
        r = subprocess.run(["git", "-C", ROOT, *args], capture_output=True, text=True)
    except OSError:
        return ""
    return r.stdout if r.returncode == 0 else ""


def folder_of(key):
    for family in FAMILIES:
        if os.path.exists(os.path.join(ROOT, "models", family, key, "README.md")):
            return "models/%s/%s" % (family, key)


def today(folder, entries):
    """The list a build would write now: every file of the list as it is, the scripts that came since, the card."""
    paths = {path for what, _, path in entries if what == "in"}
    scripts = {path.rsplit("/", 1)[0] for path in paths if "/build/" in path} | {folder + "/build", "models/shared"}
    for where in scripts:       # (il Camoscio's too, for the cars made from it)
        if os.path.isdir(os.path.join(ROOT, where)):
            paths |= {"%s/%s" % (where, n) for n in os.listdir(os.path.join(ROOT, where)) if n.endswith(".py")}
    now = {path: ("in", sha(read(path)), path) for path in paths if os.path.isfile(os.path.join(ROOT, path))}
    now[folder + "/README.md"] = ("card", sha(card(folder)[0].encode()), folder + "/README.md")
    return now


def changed(folder, entries):
    """What a build would read now that is not as the list has it: (the model's own, the shared tools)."""
    was = {path: h for what, h, path in entries if what in ("in", "card")}
    now = today(folder, entries)
    if not any(e[0] == "card" for e in entries):        # a list from before the cards
        now.pop(folder + "/README.md")
    all_ = ["%s%s" % (p, " (new)" if p not in was else " (gone)" if p not in now else "")
            for p in sorted(was.keys() | now.keys()) if p not in was or p not in now or now[p][1] != was[p]]
    return [p for p in all_ if not shared(p.split(" ")[0])], [p for p in all_ if shared(p.split(" ")[0])]


def history(folder):
    """Every built.txt the model has had: (commit, day, its lines), the newest first."""
    path = folder + "/built.txt"
    for row in git("log", "--format=%h %cs", "--", path).splitlines():
        commit, day = row.split()
        yield commit, day, lines(git("show", "%s:%s" % (commit, path)))


def kept_once(data):
    """The commit that first had these bytes in a .glb: (commit, day, path), or None."""
    blob = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
    commit = found = None
    for row in git("log", "--format=%h %cs", "--raw", "--no-abbrev", "--no-renames", "--find-object=" + blob, "--", "*.glb").splitlines():
        if row.startswith(":"):
            if row.split()[3] == blob:
                found = (commit[0][:8], commit[1], row.split("\t")[1])
        elif row:
            commit = row.split()
    return found


def nowhere():
    """The words for a file that the history does not have, with how much history there is."""
    if not git("log", "-1", "--format=%h"):
        return "there is no git history here to look in"
    cut = git("rev-parse", "--is-shallow-repository").strip() == "true"
    return "this branch's history never kept it" + (", as far as this shallow clone goes" if cut else "")


def state(folder, said, data, print_):
    """What a file of this model is: (whether its bytes are known here, one line)."""
    out, h = out_of(folder, said), sha(data)
    here = os.path.isfile(os.path.join(ROOT, out))
    if here and not os.path.exists(os.path.join(ROOT, folder, "built.txt")):       # its own source
        if sha(read(out)) == h:
            return True, "current: the file kept in %s, which is its own source" % out
        once = kept_once(data)
        return bool(once), "%s; the one kept now is %s, its own source" % ("old: kept in commit %s of %s" % once[:2] if once else nowhere(), out)
    if not here:
        return False, "built only: no finished file of this model is kept"
    kept = lines(read(folder + "/built.txt").decode())
    found = [("", "", kept)] if ("out", h) in {e[:2] for e in kept} else []
    found = found or [x for x in history(folder) if ("out", h) in {e[:2] for e in x[2]}][:1]
    if found:
        commit, day, entries = found[0]
        own, tools = changed(folder, entries)
        where = "kept in %s" % out if not commit else "kept in commit %s of %s" % (commit, day)
        if not commit and sha(read(out)) != h:
            where = "the file built.txt names, though another stands in %s now" % out
        if own:
            return True, "old: %s; changed since: %s" % (where, ", ".join(own + tools))
        if tools:
            return True, "same sources, other shared tools: %s; changed since: %s" % (where, ", ".join(tools))
        return True, "current: %s" % where if not commit else "same sources and tools, another build than the kept one: %s" % where
    once = kept_once(data)
    if once:
        return True, "old: kept in commit %s of %s as %s" % once
    # The bytes are nowhere: what is inside the file is all there is to go by.
    if print_ and print_ == fingerprint(today(folder, kept).values()):
        return False, "same sources, but not the kept file: another build, other shared tools, or a file changed by hand; it does not say which"
    if print_:
        for commit, day, entries in history(folder):
            if fingerprint(entries) == print_:
                return False, "old: its sources are those of commit %s of %s, but the file itself: %s" % (commit, day, nowhere())
        return False, "old or changed: its sources are not today's; %s" % nowhere()
    return False, "not known: it says nothing of its sources, and %s" % nowhere()


def claims(doc):
    """What a file says of itself: (its key, its fingerprint, its copyright, its only root's name), None where it says nothing fit."""
    table = lambda x: x if isinstance(x, dict) else {}
    asset = table(table(doc).get("asset"))
    extras = table(asset.get("extras"))
    text = lambda x: x if isinstance(x, str) else None
    key = lambda x: x if isinstance(x, str) and re.fullmatch("[a-z0-9-]+", x) else None
    try:
        tops = doc["scenes"][doc.get("scene", 0)]["nodes"]
        root = doc["nodes"][tops[0]].get("name") if len(tops) == 1 else None
    except (KeyError, IndexError, TypeError, AttributeError):
        root = None
    return key(extras.get("m7_model")), text(extras.get("m7_sources")), text(asset.get("copyright")), key(root)


def identify(file):
    try:
        with open(file, "rb") as f:
            data = f.read()
    except OSError as e:
        stop("%s: %s" % (file, e.strerror))
    own, print_, rights, root = claims(parts(data, file)[0])
    key = own or root
    folder = folder_of(key) if key else None
    if not folder:
        once = kept_once(data)
        if once:
            print("model    none of today's: kept in commit %s of %s as %s" % once)
            return 0
        print("%s: not a model of this repository%s" % (file, " (it says %r)" % key if key else ""))
        return 1
    said = card(folder)[1]
    known, text = state(folder, said, data, print_)
    if own:
        print("model    %s (%s)" % (key, folder))
    else:
        print("model    %s%s (%s): the file does not say it, its root is named so" % ("" if known else "perhaps ", key, folder))
    print("licence  %s" % (rights or ("not in the file; the card: %s" % "; ".join(said["Licence"] + said.get("Credit", [])) if known else "not in the file")))
    print("state    %s" % text)
    return 0


if __name__ == "__main__":
    a = sys.argv[1:]
    if len(a) == 2 and a[0] == "identify":
        sys.exit(identify(a[1]))
    if len(a) in (3, 4) and a[0] == "stamp":
        stamp(*a[1:])
    else:
        stop("identify FILE, or stamp DIR FILE [SOURCES]")
