#!/usr/bin/env python3
"""Build tests once, then run them in parts, on as many machines as there are parts. GitHub's checks do
(.github/workflows/ci.yml); `cargo test` is the way everywhere else.

    scripts/test-parts.py build LIST CARGO_ARGUMENTS ...     builds the tests of `cargo test CARGO_ARGUMENTS`, and
                                                             writes to LIST which programs they are
    scripts/test-parts.py files LIST ...                     what another machine needs beside the repository, at the
                                                             same paths: the lists, the tests, the programs they start
    scripts/test-parts.py run LIST ... [--part K/N] [--at-once P] [--threads T] [--skip TEXT ...] [--tell FILE]
    scripts/test-parts.py times LIST ... [--only TEXT] [--at-once P] [--skip TEXT ...]
                                                             measures the tests again, for the sharing

`run` shares all the programs' tests out into N parts that should take equally long, and runs the K-th. The longest
test goes first, each to the part with the least work so far; the work is the processor time in scripts/test-times.json. A
test without a time there, a new one or a quick one, counts as the mean of the quick ones. Whatever is added,
renamed or measured, the N parts are every test once. FILE gets a line `partK=TESTS ALL SHARING`: how many tests this part has and
how many there are, and a sum over the whole sharing, the same in every part, by which the workflow sees that no test was lost.

It runs P programs at a time (2), those with the most work first, each with T tests at a time (4); a program runs all
of its share in one go, so its tests go on sharing what they build. As with cargo, a program runs in its crate's
folder, an ignored test is not run, and TEXT leaves out the tests with it in their name. It fails when a program
fails, or runs another number of tests than it was given; the last lines name the tests that failed.

`times` runs every test by itself, P at a time, and writes the file: the tests of 5 s and more by name, the mean of the
others. With --only it measures the tests with that text in their program's name or their own, and leaves the rest of
the file as it is. A test that fails keeps the time it had, and is named at the end. Alone, a test also does what it
shares with others in a run, so those count a little too much. Processor time, all cores added up, because the time on
the clock goes by what runs beside a test.

Every line of a program is printed as it comes, after the program's name. Standard library only;
tools/test-test-parts.py tests it.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

FAILED = re.compile(r"^test (.+) \.\.\. FAILED$")
TIMES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "test-times.json")
LISTED_FROM = 5.0  # s; listing from 2 s shared the tests of 1 January 2027 no more evenly, with three times the lines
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


def to_run(programs, skip):
    """Every test that is run: (its program's place in the list, its name)."""
    every = []
    for i, p in enumerate(programs):
        ignored = set(names(p, "--ignored"))
        every += [(i, t) for t in sorted(names(p)) if t not in ignored and not any(s in t for s in skip)]
    return every


def work_of(programs, times):
    """How long a test works [s]."""
    return lambda test: times["tests"].get(f"{programs[test[0]]['name']} {test[1]}", times["others"])


def share(every, work, n):
    """The tests in n parts of equal work, as near as it goes: the longest first, each to the part with the least."""
    parts, sums = [[] for _ in range(n)], [0.0] * n
    for test in sorted(every, key=lambda t: (-work(t), t)):
        k = sums.index(min(sums))
        parts[k].append(test)
        sums[k] += work(test)
    assert sorted(t for p in parts for t in p) == sorted(every), "the parts are not every test once"
    return parts, sums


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
    k, n = int(m[1]), int(m[2])
    with open(a.times) as f:
        work = work_of(programs, json.load(f))
    every = to_run(programs, a.skip)
    parts, sums = share(every, work, n)
    mine = {}
    for i, t in sorted(parts[k - 1]):
        mine.setdefault(i, []).append(t)
    say(f"part {a.part}: {len(parts[k - 1])} of {len(every)} tests, in {len(mine)} programs; "
        f"working time of the parts [s]: {', '.join(f'{s:.0f}' for s in sums)}")
    if a.tell:
        whole = json.dumps([[(programs[i]["name"], t) for i, t in p] for p in parts])
        with open(a.tell, "a") as f:
            f.write(f"part{k}={len(parts[k - 1])} {len(every)} {hashlib.sha256(whole.encode()).hexdigest()[:16]}\n")
    # (The programs with the most work first.)
    order = sorted(mine, key=lambda i: -sum(work((i, t)) for t in mine[i]))
    with ThreadPoolExecutor(a.at_once) as pool:
        wrong = [w for w in pool.map(lambda i: run_one(programs[i], mine[i], a.threads), order) if w]
    for w in wrong:
        say(f"FAILED: {w}")
    if not every:
        wrong.append("no tests")
    say("PARTS FAILED" if wrong else f"part {a.part} passed")
    sys.exit(1 if wrong else 0)


def measure(program, test):
    """The processor time of a test run by itself [s], and whether it passed."""
    p = subprocess.Popen([program["program"], "--exact", "--test-threads=1", test], cwd=program["folder"],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    _, status, used = os.wait4(p.pid, 0)
    p.returncode = os.waitstatus_to_exitcode(status)
    return used.ru_utime + used.ru_stime, p.returncode == 0


def times(a):
    programs, _ = read(a.list)
    every = [(i, t) for i, t in to_run(programs, a.skip) if a.only in f"{programs[i]['name']} {t}"]
    if not every:
        sys.exit("no such test")
    with open(a.times) as f:
        old = json.load(f)
    with ThreadPoolExecutor(a.at_once) as pool:
        took = list(pool.map(lambda x: measure(programs[x[0]], x[1]), every))
    keys = [f"{programs[i]['name']} {t}" for i, t in every]
    failed = [k for k, (_, passed) in zip(keys, took) if not passed]
    new = {k: round(s, 1) for k, (s, passed) in zip(keys, took) if passed}
    quick = [s for s, passed in took if passed and s < a.listed_from]
    others = old["others"] if a.only or not quick else round(sum(quick) / len(quick), 2)
    listed = {k: s for k, s in old["tests"].items() if k in failed or a.only and k not in new}
    listed |= {k: s for k, s in new.items() if s >= a.listed_from}
    with open(a.times, "w") as f:
        json.dump({"others": others, "tests": dict(sorted(listed.items()))}, f, indent=1)
        f.write("\n")
    say(f"{len(new)} tests measured, {sum(new.values()):.0f} s of working time; {len(listed)} are listed in {a.times}")
    if failed:
        sys.exit("not measured, these failed: " + ", ".join(failed))


def main():
    if sys.argv[1:2] == ["build"] and len(sys.argv) > 2:
        build(sys.argv[2], sys.argv[3:])
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["build", "files", "run", "times"])
    ap.add_argument("list", nargs="+")
    ap.add_argument("--part", default="1/1")
    ap.add_argument("--at-once", type=int, default=2)
    ap.add_argument("--threads", type=int, default=4)
    ap.add_argument("--skip", nargs="*", default=[])
    ap.add_argument("--times", default=TIMES)
    ap.add_argument("--tell")
    ap.add_argument("--only", default="")
    ap.add_argument("--listed-from", type=float, default=LISTED_FROM)
    a = ap.parse_args()
    {"files": files, "run": run, "times": times}[a.what](a)


if __name__ == "__main__":
    main()
