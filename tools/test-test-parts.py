#!/usr/bin/env python3
"""Test scripts/test-parts.py without building anything: a stand-in `cargo`, and shell scripts for its test programs.

    tools/test-test-parts.py

Standard library only; some twenty seconds, most of them for starting Python.
"""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "scripts" / "test-parts.py"

# A test program as Rust's harness makes them: its tests, the ignored ones, what it says it passed (else all it was
# given), and its exit code. It writes down what it ran, and where.
PROGRAM = """#!/usr/bin/env python3
import os, sys
tests, ignored, passed, code = {tests!r}, {ignored!r}, {passed!r}, {code!r}
if "--list" in sys.argv:
    for t in (ignored if "--ignored" in sys.argv else tests + ignored):
        print(t + ": test")
    sys.exit()
assert sys.argv[1] == "--exact" and sys.argv[2].startswith("--test-threads=")
with open({ran!r}, "a") as f:
    f.write("".join(f"{name} {{t}} {{os.getcwd()}}\\n" for t in sys.argv[3:]))
if code:
    print("test y ... FAILED")
print(f"test result: ok. {{len(sys.argv[3:]) if passed is None else passed}} passed; 0 failed; 0 ignored")
sys.exit(code)
"""


class Parts(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.at = Path(tmp.name).resolve()
        self.ran = self.at / "ran"
        self.programs = []

    def program(self, name, tests, ignored=(), passed=None, code=0):
        folder = self.at / name
        folder.mkdir()
        exe = folder / "tests"
        exe.write_text(PROGRAM.format(tests=list(tests), ignored=list(ignored), passed=passed, code=code, ran=str(self.ran), name=name))
        exe.chmod(0o755)
        self.programs.append({"name": name, "folder": str(folder), "program": str(exe)})

    def times(self, others=1.0, **tests):
        (self.at / "times").write_text(json.dumps({"others": others, "tests": {k.replace("__", " "): s for k, s in tests.items()}}))

    def run_part(self, *more):
        if not (self.at / "times").exists():
            self.times()
        (self.at / "list").write_text(json.dumps({"tests": self.programs[1:], "started": []}))
        (self.at / "list2").write_text(json.dumps({"tests": self.programs[:1], "started": []}))
        self.ran.write_text("")
        r = subprocess.run([sys.executable, SCRIPT, "run", self.at / "list", self.at / "list2", "--times", self.at / "times", *more],
                           capture_output=True, text=True)
        self.said = r.stdout + r.stderr
        return r.returncode, sorted(tuple(l.split()[:2]) for l in self.ran.read_text().splitlines())

    def test_the_parts_are_every_test_once(self):
        self.program("a", [f"t{i}" for i in range(23)], ignored=["slow"])
        self.program("b", ["one", "two::three"])
        self.program("c", [], ignored=["never"])
        every = sorted([("a", f"t{i}") for i in range(23)] + [("b", "one"), ("b", "two::three")])
        self.assertEqual(self.run_part(), (0, every))
        for n in (2, 3, 7, 40):
            parts = [self.run_part("--part", f"{k}/{n}") for k in range(1, n + 1)]
            self.assertEqual({c for c, _ in parts}, {0})
            self.assertEqual(sorted(t for _, ts in parts for t in ts), every, f"{n} parts")
            sizes = [len(ts) for _, ts in parts]
            self.assertLessEqual(max(sizes) - min(sizes), 1)

    def test_the_parts_work_equally_long(self):
        self.program("a", ["long", "half", "other_half", *(f"q{i}" for i in range(10))])
        self.program("b", ["new"])
        # (A test that is gone, or was never measured, changes nothing but the balance.)
        self.times(others=1.0, a__long=10, a__half=6, a__other_half=5, a__gone=50)
        parts = [self.run_part("--part", f"{k}/3")[1] for k in (1, 2, 3)]
        self.assertIn("working time of the parts [s]: 11, 11, 10", self.said)
        self.assertEqual([len([t for _, t in p if t in ("long", "half", "other_half")]) for p in parts], [1, 1, 1])
        self.assertEqual(sum(map(len, parts)), 14)

    def test_what_the_parts_tell(self):
        self.program("a", [f"t{i}" for i in range(11)])
        told = self.at / "told"
        for k in (1, 2, 3):
            self.run_part("--part", f"{k}/3", "--tell", told)
        lines = [l.split("=") for l in told.read_text().splitlines()]
        self.assertEqual([k for k, _ in lines], ["part1", "part2", "part3"])
        said = [v.split() for _, v in lines]
        self.assertEqual(sum(int(s[0]) for s in said), 11)
        self.assertEqual(len({(s[1], s[2]) for s in said}), 1)
        # Another sharing of the same tests has another sum.
        self.times(a__t3=7)
        self.run_part("--part", "1/3", "--tell", told)
        self.assertNotEqual(told.read_text().split()[-1], said[0][2])

    def test_the_times_are_measured(self):
        self.program("a", ["works", "quick"])
        self.program("b", ["bad"], code=101)
        exe = Path(self.programs[0]["program"])
        exe.write_text(exe.read_text().replace(
            'if code:', 'import time\nwhile "works" in sys.argv and time.process_time() < 0.6: pass\nif code:', 1))
        def times(*more):
            (self.at / "list").write_text(json.dumps({"tests": self.programs, "started": []}))
            r = subprocess.run([sys.executable, SCRIPT, "times", self.at / "list", "--times", self.at / "times", "--listed-from", "0.5", *more],
                               capture_output=True, text=True)
            return r.returncode, json.loads((self.at / "times").read_text())
        self.times(others=0.5, a__other=9, b__bad=8)
        code, after = times("--only", "works")
        self.assertEqual((code, after["others"], sorted(after["tests"])), (0, 0.5, ["a other", "a works", "b bad"]))
        self.assertGreaterEqual(after["tests"]["a works"], 0.5)
        # All of them: the test that is gone goes, the one that fails keeps its time.
        code, after = times()
        self.assertEqual((code, sorted(after["tests"]), after["tests"]["b bad"]), (1, ["a works", "b bad"], 8))
        self.assertLess(after["others"], 0.5)
        self.assertEqual(times("--skip", "bad")[0], 0)

    def test_what_is_left_out(self):
        self.program("a", ["x::long_one", "x::long_two", "y"])
        self.assertEqual(self.run_part("--skip", "long_one", "other"), (0, [("a", "x::long_two"), ("a", "y")]))

    def test_a_program_runs_in_its_folder(self):
        self.program("a", ["y"])
        self.run_part()
        self.assertEqual(self.ran.read_text().split()[2], str(self.at / "a"))

    def test_what_fails(self):
        self.program("good", ["y"])
        self.program("bad", ["y"], code=101)
        self.assertEqual(self.run_part()[0], 1)
        self.assertIn("FAILED: bad failed (exit 101): y\n", self.said)
        self.programs = []
        self.program("short", ["y", "z"], passed=1)
        self.assertEqual(self.run_part()[0], 1)
        self.assertIn("was given 2 tests and ran 1", self.said)
        self.programs = []
        self.assertEqual(self.run_part()[0], 1)
        for part in ("0/2", "3/2", "2", "a/b"):
            self.assertNotEqual(self.run_part("--part", part)[0], 0, part)

    def test_what_cargo_built(self):
        bin_dir = self.at / "bin"
        bin_dir.mkdir()
        def artifact(crate, target, kind, test, exe):
            return json.dumps({"reason": "compiler-artifact", "manifest_path": f"/w/{crate}/Cargo.toml", "profile": {"test": test},
                               "target": {"name": target, "kind": [kind]}, "executable": exe})
        lines = [artifact("m7-app", "7m", "bin", False, "/t/7m"), artifact("m7-app", "7m", "bin", True, "/t/7m-tests"),
                 artifact("m7-app", "seventh_car", "test", True, "/t/seventh"), artifact("m7-scene", "m7_scene", "lib", True, "/t/scene"),
                 artifact("other", "other", "lib", False, None), "not json", '{"reason": "build-finished", "success": true}']
        cargo = bin_dir / "cargo"
        def stand_in(code, out):
            cargo.write_text(f"#!/bin/sh\necho \"$@\" > {self.at}/asked\ncat <<'END'\n" + "\n".join(out) + f"\nEND\nexit {code}\n")
            cargo.chmod(0o755)
            env = {**os.environ, "PATH": f"{bin_dir}:{os.environ['PATH']}"}
            return subprocess.run([sys.executable, SCRIPT, "build", self.at / "made", "--release", "-p", "m7-app"], env=env, capture_output=True).returncode
        self.assertEqual(stand_in(0, lines), 0)
        self.assertRegex((self.at / "asked").read_text(), r"^test --no-run --message-format=\S+ --release -p m7-app\n$")
        made = json.loads((self.at / "made").read_text())
        self.assertEqual([(p["name"], p["folder"], p["program"]) for p in made["tests"]],
                         [("m7-app/7m", "/w/m7-app", "/t/7m-tests"), ("m7-app/seventh_car", "/w/m7-app", "/t/seventh"),
                          ("m7-scene/m7_scene (lib)", "/w/m7-scene", "/t/scene")])
        files = subprocess.run([sys.executable, SCRIPT, "files", self.at / "made"], capture_output=True, text=True, check=True).stdout.split()
        self.assertEqual(files, [str(self.at / "made"), "/t/7m-tests", "/t/seventh", "/t/scene", "/t/7m"])
        self.assertEqual(stand_in(101, lines), 101)
        self.assertNotEqual(stand_in(0, lines[-2:]), 0)


if __name__ == "__main__":
    unittest.main()
