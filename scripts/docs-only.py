#!/usr/bin/env python3
"""Does a pull request change documents alone? GitHub's checks ask it before they build the game
(.github/workflows/ci.yml, the job "what changed").

    scripts/docs-only.py [MERGE]

MERGE is the merge of the pull request with main (HEAD, as GitHub checks it out); its changes are those against its
first parent, main. Prints `true` or `false`, and on stderr the files that decide. It says `true` only when it could
read the list and every file on it is a document that the checks do not read:

  - a .md file in the top folder or anywhere under docs/, and
  - a picture under docs/,

but for the ones in READ. Everything else is `false`: the documents beside the models are read by the game's tests,
and what cannot be read is not guessed at. A file moved counts under both its names.

Standard library only; tools/test-docs-only.py tests it, and looks for a source under crates/ that names a document. GitHub runs main's
copy of this file, so that a pull request is not judged by its own.
"""
import subprocess
import sys

# Documents that a test reads: a change to one can fail it.
READ = {
    "docs/manual.md",  # its tables of figures: crates/m7-app/src/controls/figures.rs
    "SCENE-LICENCE.md",  # its credits: crates/m7-scene/tests/licences.rs
}
PICTURES = (".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg")


def document(path):
    """Whether nothing is built from the file at `path` (from the repository's top folder) and no test reads it."""
    if path in READ:
        return False
    if path.startswith("docs/"):
        return path.endswith((".md", *PICTURES))
    return "/" not in path and path.endswith(".md")


def changed(merge):
    """The files a merge changes against its first parent. Raises when it is no merge, or not all of it is here."""
    git = lambda *a: subprocess.run(["git", *a], check=True, capture_output=True, text=True).stdout
    git("rev-parse", "--verify", "--quiet", f"{merge}^2")
    names = git("diff", "--name-only", "--no-renames", "--ignore-submodules=none", "-z", f"{merge}^1", merge)
    return [n for n in names.split("\0") if n]


def main(merge="HEAD"):
    try:
        files = changed(merge)
    except (OSError, ValueError, subprocess.CalledProcessError) as e:
        print(f"the changes cannot be read, so everything runs: {e}", file=sys.stderr)
        return False
    others = [f for f in files if not document(f)]
    print(f"{len(files)} files changed, {len(others)} of them more than documents", file=sys.stderr)
    for f in (others or files)[:20]:
        print(f"  {f}", file=sys.stderr)
    return bool(files) and not others


if __name__ == "__main__":
    print("true" if main(*sys.argv[1:2]) else "false")
