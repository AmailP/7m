#!/usr/bin/env python3
"""Test scripts/docs-only.py: which files are documents, what it says of made-up merges, and that no
source under crates/ names a file it calls a document.

    tools/test-docs-only.py

Standard library only; a few seconds. GitHub's `crates` job runs it.
"""
import importlib.util
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SCRIPT = os.path.join(ROOT, "scripts", "docs-only.py")
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("docs_only", SCRIPT)
docs_only = importlib.util.module_from_spec(spec)
spec.loader.exec_module(docs_only)

# Rust's comments, strings (raw ones too) and character literals: the strings are the second and third group.
TOKENS = re.compile(r"""//[^\n]*|/\*.*?\*/|b?r(#*)"(.*?)"\1|"((?:[^"\\]|\\.)*)"|'(?:[^'\\\n]|\\.[^'\n]*)'""", re.S)
# Strings that name a document but read none of the repository's: made-up folders, and the README.md beside each model.
NO_READ = {
    ("crates/m7-app/src/model_cards_tests.rs", "{folder}/README.md"),
    ("crates/m7-app/src/model_cards_tests.rs", "card {}  {}/README.md"),
    ("crates/m7-app/src/model_files.rs", "{folder}/README.md"),
    ("crates/m7-inputs/src/lib.rs", "README.md"),
    ("crates/m7-inputs/tests/door.rs", "README.md"),
    ("crates/m7-inputs/tests/door.rs", "a/README.md"),
}


def strings(source):
    """The strings of a Rust source, without its comments."""
    return [t[1] or t[2] for t in TOKENS.findall(source) if t[1] or t[2]]


def names(text):
    """The document, or folder of documents, that a whole string names from the repository's top folder, else None.
    What stands before it (`../../`, `{root}/`, a leading `/`) is left out; a message that speaks of one is no name."""
    path = re.sub(r"^(?:.*(?:\.\./|\}/)|\.?/)", "", text)
    there = Path(ROOT, path)
    if path.rstrip("/") == "docs" or path.startswith("docs/") and "\n" not in path and there.is_dir():
        return path
    return path if docs_only.document(path) and there.is_file() else None


def git(folder, *args):
    who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]
    subprocess.run(["git", *who, *args], cwd=folder, check=True, capture_output=True)


def said(folder, merge="HEAD"):
    out = subprocess.run([sys.executable, SCRIPT, merge], cwd=folder, capture_output=True, text=True, check=True)
    return out.stdout.strip()


class Names(unittest.TestCase):
    def test_documents(self):
        for f in ["README.md", "AGENTS.md", "docs/developing.md", "docs/superpowers/specs/a.md", "docs/img/a.png"]:
            self.assertTrue(docs_only.document(f), f)

    def test_everything_else(self):
        for f in ["docs/manual.md", "SCENE-LICENCE.md", "models/LICENCE.md", "models/cars/piera/README.md", "crates/a/README.md",
                  "vendor/gilrs-core/README.md", "docs/a.ron", "docs/a.py", "a.png", "Cargo.lock", ".github/workflows/ci.yml",
                  "crates/m7-app/src/docs/a.md", "README.md.rs", "docs"]:
            self.assertFalse(docs_only.document(f), f)


class Merges(unittest.TestCase):
    def merged(self, change):
        """A repository whose HEAD merges a branch, on which `change(folder)` was made, into a main that moved on in code."""
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        at = tmp.name
        git(at, "init", "-q", "-b", "main")
        os.makedirs(f"{at}/docs")
        for f in ["README.md", "docs/a.md", "docs/manual.md", "code.rs"]:
            Path(at, f).write_text(f"{f}\n" * 20)
        git(at, "add", "."), git(at, "commit", "-qm", "0")
        git(at, "checkout", "-qb", "change")
        change(at)
        git(at, "add", "-A"), git(at, "commit", "-qm", "1", "--allow-empty")
        git(at, "checkout", "-q", "main")
        Path(at, "other.rs").write_text("moved on\n")
        git(at, "add", "."), git(at, "commit", "-qm", "2")
        git(at, "merge", "-q", "--no-ff", "-m", "3", "change")
        return at

    def write(self, *files):
        def change(at):
            for f in files:
                with open(f"{at}/{f}", "a") as to:
                    to.write("more\n")
        return self.merged(change)

    def test_documents_alone(self):
        self.assertEqual(said(self.write("README.md", "docs/a.md", "docs/ä b.md")), "true")

    def test_one_other_file(self):
        self.assertEqual(said(self.write("README.md", "code.rs")), "false")
        self.assertEqual(said(self.write("docs/manual.md")), "false")

    def test_a_file_taken_away_or_moved(self):
        self.assertEqual(said(self.merged(lambda at: os.remove(f"{at}/docs/a.md"))), "true")
        self.assertEqual(said(self.merged(lambda at: os.remove(f"{at}/code.rs"))), "false")
        self.assertEqual(said(self.merged(lambda at: os.rename(f"{at}/code.rs", f"{at}/docs/code.md"))), "false")

    def test_in_doubt_everything_runs(self):
        self.assertEqual(said(self.merged(lambda at: None)), "false")
        at = self.write("README.md")
        self.assertEqual(said(at, "HEAD^1"), "false")  # (no merge)
        self.assertEqual(said(at, "nothing"), "false")
        with tempfile.TemporaryDirectory() as empty:
            self.assertEqual(said(empty), "false")


class Sources(unittest.TestCase):
    def test_how_a_document_is_named(self):
        for source in ['include_str!("../../../docs/design.md")', 'concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/design.md")',
                       'format!("{root}/docs/design.md")', 'root().join("docs").join("design.md")', 'text("README.md")',
                       'const A: &str = r#"docs/design.md"#;', 'read_dir(root().join("docs/img"))', "let q = '\"'; f(\"AGENTS.md\")"]:
            self.assertTrue(any(map(names, strings(source))), source)
        for source in ['// "docs/design.md"', '/* "README.md" */', '"see docs/design.md, chapter 2"', '"docs/manual.md"', '"docs/none.md"']:
            self.assertFalse(any(map(names, strings(source))), source)

    def test_no_source_names_a_document(self):
        named, read = set(), set()
        for path in Path(ROOT, "crates").rglob("*.rs"):
            for text in strings(path.read_text(encoding="utf-8")):
                if names(text):
                    named.add((path.relative_to(ROOT).as_posix(), text))
                read |= {d for d in docs_only.READ if text.endswith(d)}
        self.assertEqual(named - NO_READ, set(), "a test that reads it: add the document to READ in scripts/docs-only.py; no read: to NO_READ here")
        # (The search finds the ones we know of.)
        self.assertEqual(read, docs_only.READ)


if __name__ == "__main__":
    unittest.main()
