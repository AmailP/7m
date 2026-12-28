#!/usr/bin/env python3
"""Run a build, a test or a measurement when the machine has room for it: one queue for every
checkout and every agent of this user on this machine.

    scripts/slot.py small COMMAND ...    a targeted run (one crate, one test filter, a model
                                         build): starts at once
    scripts/slot.py full COMMAND ...     a full round (scripts/check.sh asks for it by itself):
                                         two run at a time, the rest in the order they asked
    scripts/slot.py alone COMMAND ...    a timing (frame rate, build time): waits its turn among
                                         the full rounds, then for the small runs, and holds
                                         everything else until it ends
    scripts/slot.py status               what runs and what waits

It gives the command's own exit code, says on stderr whom it waits for, and holds a Mac awake
while it waits and runs (caffeinate). A command run inside a slot that asks again uses the slot
it is in. Only what is started through this script is counted: a cargo started by hand is not
seen, and neither is a game being played.

The state is a folder ($M7_SLOTS, else ~/.cache/7m-slots) with one file for each run, locked for
as long as the run lasts: the system drops the lock with the last process that holds it, so a
killed run frees its slot and a slot whose script was killed stays taken while its command goes
on. Standard library only; macOS and Linux.
"""
import contextlib
import fcntl
import json
import os
import shutil
import signal
import subprocess
import sys
import time

# Two: compiling the game's crate keeps mostly to one core, half of a round; its unit tests use
# every core. More than two has not been measured.
FULL_ROUNDS = 2
KINDS = ("small", "full", "alone")
DIR = os.environ.get("M7_SLOTS") or os.path.expanduser("~/.cache/7m-slots")
POLL_S = 0.5


@contextlib.contextmanager
def queue():
    """The list of runs, held for one look or one change."""
    os.makedirs(DIR, exist_ok=True)
    with open(os.path.join(DIR, "lock"), "w") as f:
        fcntl.flock(f, fcntl.LOCK_EX)
        yield


def runs():
    """Every live run in the order they asked; the files of dead ones go. Inside `queue`."""
    out = []
    for name in sorted(n for n in os.listdir(DIR) if n.isdigit()):
        path = os.path.join(DIR, name)
        with open(path) as f:
            try:
                fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError:
                out.append(dict(json.load(f), ticket=int(name)))
            else:
                os.unlink(path)
    return out


def waits_for(me, all_runs):
    """The runs `me` cannot start before; none: it starts now."""
    others = [r for r in all_runs if r["ticket"] != me["ticket"]]
    running = lambda kind: [r for r in others if r["kind"] == kind and r["state"] == "running"]
    # (An `alone` whose turn has come lets no small run start before it.)
    alone = [r for r in others if r["kind"] == "alone" and r["state"] != "waiting"]
    if me["kind"] == "small":
        return alone
    ahead = [r for r in others if r["kind"] != "small" and r["state"] == "waiting" and r["ticket"] < me["ticket"]]
    full = running("full")
    if me["kind"] == "full":
        return alone + (full if len(full) >= FULL_ROUNDS else []) + ahead
    return alone + full + ahead or running("small")


class Run:
    """This run's place in the queue."""

    def __init__(self, kind, command):
        with queue():
            ticket = max([r["ticket"] for r in runs()], default=0) + 1
            self.path = os.path.join(DIR, "%08d" % ticket)
            self.file = open(self.path, "w")
            fcntl.flock(self.file, fcntl.LOCK_EX)
            self.me = dict(kind=kind, ticket=ticket, dir=os.getcwd(), command=" ".join(command))
            self.set("waiting")

    def set(self, state):
        self.me.update(state=state, since=time.time())
        self.file.seek(0)
        self.file.truncate()
        json.dump(self.me, self.file)
        self.file.flush()

    def wait(self):
        said, t0 = None, time.time()
        while True:
            with queue():
                before = waits_for(self.me, runs())
                if not before:
                    self.set("running")
                    break
                if self.me["kind"] == "alone" and self.me["state"] == "waiting" and all(r["kind"] == "small" for r in before):
                    self.set("next")
            who = [r["ticket"] for r in before]
            if who != said:
                say("waiting for", *["\n  " + line(r) for r in before])
                said = who
            time.sleep(POLL_S)
        if said:
            say("starts after", length(time.time() - t0))

    def end(self):
        with queue():
            os.unlink(self.path)
            # (By name: what the command left behind may hold the file open still.)
            fcntl.flock(self.file, fcntl.LOCK_UN)


def say(*words):
    print("slot:", *words, file=sys.stderr, flush=True)


def length(s):
    return "%d s" % s if s < 100 else "%d min" % round(s / 60)


def line(r):
    command = " ".join(r["command"].split())
    return "%-5s  %-7s  %6s  %s  %s" % (r["kind"], r["state"], length(time.time() - r["since"]), r["dir"],
                                        command if len(command) <= 100 else command[:97] + "...")


def main(args):
    if args == ["status"]:
        with queue():
            now = runs()
        print("\n".join(map(line, now)) or "nothing runs, nothing waits")
        return 0
    if len(args) < 2 or args[0] not in KINDS:
        print(__doc__.split("\n\n")[1], file=sys.stderr)
        return 2
    kind, command = args[0], args[1:]
    held = os.environ.get("M7_SLOT")
    if held in KINDS:
        if KINDS.index(kind) > KINDS.index(held):
            say("a run in a `%s` slot cannot ask for a `%s` one: start it outside" % (held, kind))
            return 2
        return os.execvp(command[0], command) if shutil.which(command[0]) else missing(command)

    child, stopped = None, False

    def stop(number, _):
        nonlocal stopped
        stopped = True
        if child is None:
            sys.exit(128 + number)
        child.send_signal(number)

    for s in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(s, stop)
    if shutil.which("caffeinate"):
        subprocess.Popen(["caffeinate", "-i", "-w", str(os.getpid())], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    run = Run(kind, command)
    try:
        run.wait()
        if not shutil.which(command[0]):
            return missing(command)
        child = subprocess.Popen(command, env=dict(os.environ, M7_SLOT=kind), pass_fds=[run.file.fileno()])
        code = child.wait()
        return code if code >= 0 else 128 - code
    finally:
        # (Stopped: parts of the command may go on, a test program without its cargo. They hold the
        # lock, and the slot is free when the last of them ends.)
        if not stopped:
            run.end()


def missing(command):
    say(command[0] + ": no such program")
    return 127


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
