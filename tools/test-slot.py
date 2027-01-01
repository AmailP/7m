#!/usr/bin/env python3
"""Test scripts/slot.py (who runs when) and scripts/check.sh (the full round's steps) without
building anything: the commands are shell one-liners and a stand-in `cargo`, and the slots are
kept in a temporary folder, apart from the machine's own.

    tools/test-slot.py

Standard library only; about half a minute.
"""
import importlib.util
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SLOT = ROOT + "/scripts/slot.py"
CHECK = ROOT + "/scripts/check.sh"
# How long a start that must not come is waited for [s]: some rounds of the script's own polling.
HOLD = 1.2


class Scratch(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.dir = os.path.realpath(d.name)
        self.env = {k: v for k, v in os.environ.items() if k not in ("M7_SLOT", "CARGO_TARGET_DIR", "VILLAGE_NEAR")}
        self.env["M7_SLOTS"] = self.dir + "/slots"
        # (Every loop of the commands ends when this file goes, with the folder at the latest.)
        open(self.dir + "/lives", "w").close()
        self.procs = []
        self.addCleanup(self.stop)

    def stop(self):
        """Lets every command end, then the programs around them."""
        open(self.dir + "/all", "w").close()
        for p in self.procs:
            try:
                p.communicate(timeout=10)
            except subprocess.TimeoutExpired:
                p.kill()
                p.communicate()

    def log(self):
        try:
            with open(self.dir + "/log") as f:
                return f.read().split()
        except FileNotFoundError:
            return []

    def until(self, what, why, limit=10):
        t = time.time()
        while not what():
            self.assertLess(time.time() - t, limit, "%s; log: %s" % (why, self.log()))
            time.sleep(0.02)


class Slots(Scratch):
    def job(self, kind, name):
        """A run called `name` that lasts until `end(name)`."""
        sh = 'echo +%s >> log; while [ ! -e end-%s ] && [ -e lives ] && [ ! -e all ]; do sleep 0.05; done; echo -%s >> log' % ((name,) * 3)
        p = subprocess.Popen([sys.executable, SLOT, kind, "sh", "-c", sh], cwd=self.dir, env=self.env,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.procs.append(p)
        return p

    def end(self, name):
        open(self.dir + "/end-" + name, "w").close()
        self.until(lambda: "-" + name in self.log(), name + " did not end")

    def starts(self, name):
        self.until(lambda: "+" + name in self.log(), name + " did not start")

    def held(self, *names):
        time.sleep(HOLD)
        for n in names:
            self.assertNotIn("+" + n, self.log())

    def status(self):
        return subprocess.run([sys.executable, SLOT, "status"], env=self.env, capture_output=True, text=True, check=True).stdout

    def queued(self, name):
        """Until `name` is in the list, so that the next one asks after it."""
        self.until(lambda: "+%s " % name in self.status(), name + " did not ask")

    def test_the_command_its_words_and_its_exit_code_pass_through(self):
        r = subprocess.run([sys.executable, SLOT, "small", "sh", "-c", 'printf "%s|" "$@"; exit 7', "x", "a b", "--full"],
                           env=self.env, capture_output=True, text=True)
        self.assertEqual((r.returncode, r.stdout), (7, "a b|--full|"))

    def test_a_command_that_is_not_there_gives_its_slot_back(self):
        r = subprocess.run([sys.executable, SLOT, "full", "no-such-program"], env=self.env, capture_output=True, text=True)
        self.assertEqual(r.returncode, 127)
        self.assertIn("no-such-program", r.stderr)
        self.assertNotIn("no-such-program", self.status())

    def test_wrong_words_are_refused(self):
        for args in ([], ["big", "true"], ["full"]):
            r = subprocess.run([sys.executable, SLOT] + args, env=self.env, capture_output=True, text=True)
            self.assertEqual(r.returncode, 2, args)

    def test_two_full_rounds_run_and_the_next_ones_wait_in_the_order_they_asked(self):
        for n in "abcd":
            self.job("full", n)
            self.queued(n)
        self.starts("a"), self.starts("b")
        self.held("c", "d")
        self.end("b")
        self.starts("c")
        self.held("d")
        self.end("a")
        self.starts("d")

    def test_a_small_run_starts_at_once(self):
        for n in "abc":
            self.job("full", n)
            self.queued(n)
        self.job("small", "s"), self.job("small", "t")
        self.starts("s"), self.starts("t")

    def test_alone_waits_for_all_and_holds_all(self):
        self.job("full", "a"), self.job("small", "s")
        self.starts("a"), self.starts("s")
        self.job("alone", "time")
        self.queued("time")
        self.job("full", "b")
        self.queued("b")
        # (Still waiting for the full round: small runs go on.)
        self.job("small", "t")
        self.starts("t")
        self.end("t")
        self.held("time", "b")
        self.end("a")
        # (Its turn: small runs asked for now wait, the one that runs is waited for.)
        self.until(lambda: re.search(r"alone +next", self.status()), "its turn did not come")
        self.job("small", "u")
        self.held("time", "b", "u")
        self.end("s")
        self.starts("time")
        self.held("b", "u")
        self.end("time")
        self.starts("b"), self.starts("u")

    def test_who_is_waited_for_is_said(self):
        a, b, c = [self.job("full", n) for n in "ab"] + [None]
        self.starts("a"), self.starts("b")
        c = self.job("full", "c")
        self.queued("c")
        time.sleep(HOLD)
        self.end("a")
        self.starts("c")
        self.end("c")
        said = c.communicate()[1]
        self.assertIn("waiting for", said)
        self.assertIn("+a ", said)
        self.assertIn(self.dir, said)
        self.assertNotIn("waiting", a.communicate()[1])

    def test_status_lists_runs_and_queue(self):
        self.assertIn("nothing", self.status())
        self.job("full", "a"), self.starts("a")
        self.job("alone", "b"), self.queued("b")
        lines = self.status().splitlines()
        self.assertRegex(lines[0], r"full +running .*\+a ")
        self.assertRegex(lines[1], r"alone +waiting .*\+b ")

    def test_one_killed_while_it_waits_leaves_the_queue(self):
        self.job("full", "a"), self.starts("a")
        self.job("full", "b"), self.starts("b")
        c = self.job("full", "c")
        self.queued("c")
        self.job("full", "d"), self.queued("d")
        c.kill()
        self.end("a")
        self.starts("d")
        self.assertNotIn("+c", self.log())

    def test_a_slot_is_held_while_its_command_runs_whatever_became_of_the_script(self):
        a = self.job("full", "a")
        self.starts("a")
        self.job("full", "b"), self.starts("b")
        self.job("full", "c"), self.queued("c")
        a.kill()
        self.held("c")
        self.end("a")
        self.starts("c")

    def test_what_a_run_leaves_behind_holds_no_slot(self):
        for _ in range(2):
            subprocess.run([sys.executable, SLOT, "full", "sh", "-c", "(while [ -e lives ] && [ ! -e all ]; do sleep 0.05; done) >/dev/null 2>&1 &"],
                           cwd=self.dir, env=self.env, check=True)
        self.job("full", "a")
        self.starts("a")

    def test_a_stop_reaches_the_command(self):
        p = subprocess.Popen([sys.executable, SLOT, "small", "sh", "-c", 'trap "echo told >> log; exit 3" TERM; echo +t >> log; while [ -e lives ]; do sleep 0.05; done'],
                             cwd=self.dir, env=self.env)
        self.starts("t")
        p.send_signal(signal.SIGTERM)
        self.assertEqual(p.wait(timeout=10), 3)
        self.assertIn("told", self.log())

    def test_a_stopped_run_keeps_its_slot_while_a_part_of_it_goes_on(self):
        sh = "(trap '' TERM; while [ -e lives ] && [ ! -e all ] && [ ! -e end-part ]; do sleep 0.05; done) & echo +t >> log; wait"
        p = subprocess.Popen([sys.executable, SLOT, "full", "sh", "-c", sh], cwd=self.dir, env=self.env,
                             stderr=subprocess.PIPE, text=True)
        self.addCleanup(p.stderr.close)
        self.starts("t")
        time.sleep(0.2)
        self.job("full", "a"), self.starts("a")
        self.job("full", "b"), self.queued("b")
        p.send_signal(signal.SIGTERM)
        self.assertEqual(p.wait(timeout=10), 128 + signal.SIGTERM)
        self.assertIn("still runs", p.stderr.readline())
        self.held("b")
        open(self.dir + "/end-part", "w").close()
        self.starts("b")

    def test_a_stop_reaches_what_the_command_started(self):
        # (As cargo and its test program: a stop of the first alone leaves the second running.)
        sh = "sh -c 'echo $$ > part; echo +t >> log; while [ -e lives ] && [ ! -e all ]; do sleep 0.05; done' & wait"
        for number in (signal.SIGTERM, signal.SIGINT):
            with self.subTest(number):
                p = subprocess.Popen([sys.executable, SLOT, "full", "sh", "-c", sh], cwd=self.dir, env=self.env)
                self.starts("t")
                p.send_signal(number)
                p.wait(timeout=10)
                with open(self.dir + "/part") as f:
                    part = int(f.read())
                self.assertRaises(ProcessLookupError, os.kill, part, 0)
                os.unlink(self.dir + "/log")

    def test_a_stop_while_the_command_is_being_started_stops_it(self):
        # (A `Popen` that is told to stop in the middle, as a signal at that moment does.)
        code = """if 1:
            import os, runpy, signal, subprocess, sys
            real = subprocess.Popen
            def popen(command, **k):
                p = real(command, **k)
                if command[0] == "sleep":
                    os.kill(os.getpid(), signal.SIGTERM)
                return p
            subprocess.Popen = popen
            sys.argv = ["slot.py", "small", "sleep", "20"]
            runpy.run_path(%r, run_name="__main__")""" % SLOT
        t = time.time()
        r = subprocess.run([sys.executable, "-c", code], env=self.env)
        self.assertEqual(r.returncode, 128 + signal.SIGTERM)
        self.assertLess(time.time() - t, 10)
        self.assertIn("nothing", self.status())

    def test_nohup_goes_on_working(self):
        p = subprocess.Popen(["nohup", sys.executable, SLOT, "small", "sh", "-c", "echo +t >> log; sleep 1; echo -t >> log"],
                             cwd=self.dir, env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.starts("t")
        p.send_signal(signal.SIGHUP)
        self.assertEqual(p.wait(timeout=10), 0)
        self.assertIn("-t", self.log())

    def test_a_small_run_held_by_a_timing_goes_before_the_next_timing(self):
        # (Asked of the rule itself: with real runs the small one often looks first and wins anyway.)
        spec = importlib.util.spec_from_file_location("slot", SLOT)
        slot = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(slot)
        run = lambda ticket, kind, state="waiting": dict(ticket=ticket, kind=kind, state=state)
        first, small, second = run(1, "alone", "running"), run(2, "small"), run(3, "alone")
        self.assertEqual(slot.waits_for(small, [first, small, second]), [first])
        self.assertEqual(slot.waits_for(second, [small, second]), [small])
        self.assertEqual(slot.waits_for(small, [small, second]), [])
        # (A small run asked for after the timing does not hold it.)
        late = run(4, "small")
        self.assertEqual(slot.waits_for(second, [second, late]), [])

    def test_a_slots_folder_that_went_away_does_not_fail_a_run(self):
        r = subprocess.run([sys.executable, SLOT, "small", "sh", "-c", 'rm -r "$M7_SLOTS"'], env=self.env)
        self.assertEqual(r.returncode, 0)

    def test_a_run_inside_a_slot_uses_that_slot(self):
        me = '"%s" "%s" ' % (sys.executable, SLOT)
        run = lambda outer, inner: subprocess.run([sys.executable, SLOT, outer, "sh", "-c", me + inner + " echo in"],
                                                  env=self.env, capture_output=True, text=True, timeout=10)
        self.job("full", "a"), self.starts("a")
        self.assertEqual(run("full", "full").stdout, "in\n")
        self.assertEqual(run("full", "small").stdout, "in\n")
        r = run("small", "full")
        self.assertEqual((r.returncode, r.stdout), (2, ""))
        self.assertIn("small", r.stderr)

    def test_the_machine_is_held_awake(self):
        os.mkdir(self.dir + "/bin")
        with open(self.dir + "/bin/caffeinate", "w") as f:
            f.write('#!/bin/sh\necho "$@" > "%s/awake"\n' % self.dir)
        os.chmod(self.dir + "/bin/caffeinate", 0o755)
        env = dict(self.env, PATH=self.dir + "/bin:" + self.env["PATH"])
        p = subprocess.Popen([sys.executable, SLOT, "small", "sleep", "0.5"], env=env)
        self.assertEqual(p.wait(), 0)
        with open(self.dir + "/awake") as f:
            self.assertEqual(f.read(), "-i -w %d\n" % p.pid)


# Writes what it was asked and when, and what the real one leaves behind: the game.
CARGO = r"""#!/bin/sh
[ "$1" != --version ] || { echo "cargo ${CARGO_IS:-1.100.1} (0 2026-01-01)"; exit; }
case "$*" in *wasm32*) n=web ;; *--ignored*) n=village ;; *test*) n=test ;; *) n=build ;; esac
echo "+$n" >> "$LOG/log"
echo "$n: $* | target ${CARGO_TARGET_DIR:-none} | home ${M7_HOME:-none} | snapshot ${M7_SNAPSHOT_AT_FRAME:-none} | slot ${M7_SLOT:-none} | warnings ${CARGO_BUILD_WARNINGS:-none}" >> "$LOG/asked"
i=0
while [ "${HANG:-}" = $n ] && [ -e "$LOG/lives" ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done
if [ $n = build ]; then
  mkdir -p "$CARGO_TARGET_DIR/release"
  printf '#!/bin/sh\necho +selftest >> "$LOG/log"\necho line\necho "SELFTEST ${SELFTEST:-PASSED}"\n' > "$CARGO_TARGET_DIR/release/7m"
  chmod +x "$CARGO_TARGET_DIR/release/7m"
fi
# (The tests and the web build each wait for the other to have begun.)
if [ $n = test ] || [ $n = web ]; then
  i=0
  while ! { grep -q +test "$LOG/log" && grep -q +web "$LOG/log"; } && [ $i -lt 100 ]; do sleep 0.05; i=$((i+1)); done
  [ $i -lt 100 ] || echo "$n: not side by side" >> "$LOG/log"
fi
echo "-$n" >> "$LOG/log"
[ "$FAIL" != $n ]
"""


class FullRound(Scratch):
    def round(self, **env):
        os.makedirs(self.dir + "/bin", exist_ok=True)
        with open(self.dir + "/bin/cargo", "w") as f:
            f.write(CARGO)
        os.chmod(self.dir + "/bin/cargo", 0o755)
        env = dict(self.env, PATH=self.dir + "/bin:" + self.env["PATH"], LOG=self.dir,
                   CARGO_TARGET_DIR=self.dir + "/target", **env)
        env.pop("M7_HOME", None)
        return env

    def check(self, **env):
        r = subprocess.run([CHECK], env=self.round(**env), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=60)
        if not os.path.exists(self.dir + "/asked"):
            return r.returncode, r.stdout, {}
        with open(self.dir + "/asked") as f:
            return r.returncode, r.stdout, dict(l.split(": ", 1) for l in f.read().splitlines())

    def test_a_good_round(self):
        code, said, asked = self.check()
        self.assertEqual(code, 0, said)
        self.assertEqual(said.splitlines()[-1], "CHECK PASSED")
        log = self.log()
        # (The self-test before the tests: they build the game again with what they ask of its crates.)
        self.assertEqual(log[:3], ["+build", "-build", "+selftest"])
        self.assertNotIn("not", log)
        self.assertEqual(sorted(asked), ["build", "test", "web"])
        self.assertTrue(asked["build"].startswith("build --release --workspace |"), asked["build"])
        self.assertTrue(asked["test"].startswith("test --release --workspace --no-fail-fast |"), asked["test"])
        self.assertIn("--target wasm32-unknown-unknown -p m7-app --bin 7m", asked["web"])
        for n, a in asked.items():
            self.assertIn("target %s/target%s |" % (self.dir, "/web" if n == "web" else ""), a)
            self.assertNotIn("home none", a)
            self.assertIn("snapshot 999999", a)
            self.assertIn("slot full | warnings deny", a)
        self.assertIn("village", said)

    def test_a_cargo_that_lets_warnings_pass_is_refused(self):
        code, said, asked = self.check(CARGO_IS="1.96.1")
        self.assertEqual((code, asked), (2, {}))
        self.assertIn("1.97", said)

    def test_a_stopped_round_takes_its_scratch_folder_along(self):
        for number in (signal.SIGINT, signal.SIGTERM):
            with self.subTest(number):
                # (In a group of its own, told whole, as Ctrl-C in a terminal does.)
                p = subprocess.Popen([CHECK], env=self.round(HANG="build", TMPDIR=self.dir), start_new_session=True,
                                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                self.until(lambda: os.path.exists(self.dir + "/asked"), "the build did not start")
                with open(self.dir + "/asked") as f:
                    home = re.search(r"home (\S+)", f.read()).group(1)
                self.assertTrue(os.path.isdir(home), home)
                os.killpg(p.pid, number)
                self.assertEqual(p.wait(timeout=10), 128 + number)
                self.assertFalse(os.path.exists(home))
                os.unlink(self.dir + "/asked")

    def test_a_build_that_fails_ends_the_round(self):
        code, said, asked = self.check(FAIL="build")
        self.assertEqual((code, list(asked)), (1, ["build"]))
        self.assertEqual(said.splitlines()[-1], "CHECK FAILED: build")

    def test_every_failure_is_named_and_the_rest_still_runs(self):
        for fail in ("test", "web"):
            with self.subTest(fail):
                code, said, _ = self.check(FAIL=fail)
                self.assertEqual((code, said.splitlines()[-1]), (1, "CHECK FAILED: " + fail))
                for step in ("+selftest", "-test", "-web"):
                    self.assertIn(step, self.log()[-5:])

    def test_a_self_test_that_does_not_say_passed_fails(self):
        code, said, _ = self.check(SELFTEST="FAILED")
        self.assertEqual((code, said.splitlines()[-1]), (1, "CHECK FAILED: selftest"))

    def test_the_streets_of_a_place_are_driven_when_one_is_named(self):
        code, said, asked = self.check(M7_WORLD=self.dir, VILLAGE_NEAR="somewhere")
        self.assertEqual(code, 0, said)
        self.assertTrue(asked["village"].startswith("test --release -p m7-app -- --ignored village:: |"), asked["village"])


if __name__ == "__main__":
    unittest.main()
