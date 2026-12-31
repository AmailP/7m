#!/usr/bin/env python3
"""Build tests once, then run them in parts, on as many machines as there are parts. GitHub's checks do
(.github/workflows/ci.yml); `cargo test` is the way everywhere else.

    scripts/test-parts.py build LIST CARGO_ARGUMENTS ...     builds the tests of `cargo test CARGO_ARGUMENTS`, and
                                                             writes to LIST which programs they are
    scripts/test-parts.py files LIST ...                     what another machine needs beside the repository, at the
                                                             same paths: the lists, the tests, the programs they start
    scripts/test-parts.py run LIST ... [--part K/N] [--at-once P] [--threads T] [--skip TEXT ...]

`run` takes every N-th test, from the K-th on, of all the programs' tests in the order of their names: together the
N parts are every test once, whatever is added or renamed. It runs P programs at a time (2), each with T tests at a
time (4); a program runs all of its share in one go, so its tests go on sharing what they build. As with cargo, a
program runs in its crate's folder, an ignored test is not run, and TEXT leaves out the tests with it in their name.
It fails when a program fails, or runs another number of tests than it was given; the last lines name the tests that
failed.

Every line of a program is printed as it comes, after the program's name. Standard library only;
tools/test-test-parts.py tests it.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

FAILED = re.compile(r"^test (.+) \.\.\. FAILED$")
RESULT = re.compile(r"^test result: (\w+)\. (\d+) passed; (\d+) failed;")


def build(to, arguments):
    """The programs of `cargo test ARGUMENTS`, built: written to `to` as {"tests": [{name, folder, program}, ...],
    "started": [program, ...]}, the second the crates' own programs, which their tests start."""
    command = ["cargo", "test", "--no-run", "--message-format=json-render-diagnostics", *arguments]
    run = subprocess.run(command, stdout=subprocess.PIPE, text=True)
    programs, started = [], []
    for line in run.stdout.splitlines():
        m = json.loads(line) if line.startswith("{") else {}
        if m.get("reason") != "compiler-artifact" or not m.get("executable"):
            continue
        if not m["profile"]["test"]:
            started.append(m["executable"])
        else:
            folder = os.path.dirname(m["manifest_path"])
            name = f"{os.path.basename(folder)}/{m['target']['name']}"
            if m["target"]["kind"] == ["lib"]:
                name += " (lib)"
            programs.append({"name": name, "folder": folder, "program": m["executable"]})
    if run.returncode == 0 and not programs:
        sys.exit("cargo built no tests")
    with open(to, "w") as f:
        json.dump({"tests": programs, "started": started}, f, indent=1)
    sys.exit(run.returncode)


def names(program, *more):
    """The names of a program's tests: all of them, or with `--ignored` the ignored ones."""
    out = subprocess.run([program["program"], "--list", "--format", "terse", *more],
                         cwd=program["folder"], stdout=subprocess.PIPE, text=True, check=True).stdout
    return [l.removesuffix(": test") for l in out.splitlines() if l.endswith(": test")]


def part(programs, skip, k, n):
    """The k-th of n parts (from 1): the tests of each program, by its place in the list."""
    every = []
    for i, p in enumerate(programs):
        ignored = set(names(p, "--ignored"))
        every += [(i, t) for t in sorted(names(p)) if t not in ignored and not any(s in t for s in skip)]
    mine = {}
    for i, t in every[k - 1 :: n]:
        mine.setdefault(i, []).append(t)
    return mine, len(every)


PRINTING = threading.Lock()


def say(line):
    with PRINTING:
        print(line, flush=True)


def run_one(program, tests, threads):
    """Runs these tests of a program. What went wrong, or None."""
    begun = time.monotonic()
    command = [program["program"], "--exact", f"--test-threads={threads}", *tests]
    p = subprocess.Popen(command, cwd=program["folder"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                         text=True, errors="replace")
    passed, failed = None, []
    for line in p.stdout:
        line = line.rstrip("\n")
        say(f"{program['name']}: {line}")
        if m := RESULT.match(line):
            passed = int(m[2])
        elif m := FAILED.match(line):
            failed.append(m[1])
    code = p.wait()
    say(f"{program['name']}: {passed} of {len(tests)} tests passed in {time.monotonic() - begun:.0f} s")
    if code != 0:
        return f"{program['name']} failed (exit {code}): {', '.join(failed) or 'no test named'}"
    if passed != len(tests):
        return f"{program['name']} was given {len(tests)} tests and ran {passed}"


def read(lists):
    all = []
    for l in lists:
        with open(l) as f:
            all.append(json.load(f))
    tests = sorted((p for l in all for p in l["tests"]), key=lambda p: p["name"])
    return tests, sorted({p for l in all for p in l["started"]})


def files(a):
    tests, started = read(a.list)
    print("\n".join([*map(os.path.abspath, a.list), *(p["program"] for p in tests), *started]))


def run(a):
    programs, _ = read(a.list)
    m = re.fullmatch(r"(\d+)/(\d+)", a.part)
    if not m or not 1 <= int(m[1]) <= int(m[2]):
        sys.exit(f"--part K/N with K from 1 to N, not {a.part}")
    mine, every = part(programs, a.skip, int(m[1]), int(m[2]))
    say(f"part {a.part}: {sum(map(len, mine.values()))} of {every} tests, in {len(mine)} programs")
    # (The programs with the most tests first.)
    order = sorted(mine, key=lambda i: -len(mine[i]))
    with ThreadPoolExecutor(a.at_once) as pool:
        wrong = [w for w in pool.map(lambda i: run_one(programs[i], mine[i], a.threads), order) if w]
    for w in wrong:
        say(f"FAILED: {w}")
    if not every:
        wrong.append("no tests")
    say("PARTS FAILED" if wrong else f"part {a.part} passed")
    sys.exit(1 if wrong else 0)


def main():
    if sys.argv[1:2] == ["build"] and len(sys.argv) > 2:
        build(sys.argv[2], sys.argv[3:])
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["build", "files", "run"])
    ap.add_argument("list", nargs="+")
    ap.add_argument("--part", default="1/1")
    ap.add_argument("--at-once", type=int, default=2)
    ap.add_argument("--threads", type=int, default=4)
    ap.add_argument("--skip", nargs="*", default=[])
    a = ap.parse_args()
    files(a) if a.what == "files" else run(a)


if __name__ == "__main__":
    main()
