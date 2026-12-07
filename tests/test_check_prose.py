"""Exercise the prose gate: gating rules, skipped regions, warnings, scope and --staged."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

CHECK = Path(__file__).resolve().parents[1] / "tools" / "check_prose.py"
sys.path.insert(0, str(CHECK.parent))
import check_prose  # noqa: E402


def rules(text):
    errors, warnings = check_prose.check_text(text)
    return [rule for _, rule, _ in errors], [hit.lower() for _, _, hit in warnings]


class Rules(unittest.TestCase):
    def test_gating_rules_fire(self):
        cases = {
            "Composes the car — then stops.": "em dash",
            "Composes the car &mdash; then stops.": "em dash",
            "Front – rear.": "en dash used as a dash",
            "The load-bearing check.": "load-bearing",
            "Ask the owner first.": "process word",
            "Part of the docs campaign.": "process word",
            "This chapter is AI-generated.": "process word",
            "An agent-run rewrite.": "process word",
            "Drafted by Claude.": "process word",
            "Written with Codex.": "process word",
            "Codex wrote this page.": "process word",
            "An LLM pass.": "process word",
            "Fixed in a3f9c21.": "commit hash",
            "WIP: more to come.": "status word",
            "TODO explain fit.": "status word",
            "Behavior is TBD.": "status word",
            "FIXME later.": "status word",
            "For details see the source.": "see the source",
            "```sh\necho open": "unclosed code fence",
        }
        for text, rule in cases.items():
            with self.subTest(text=text):
                self.assertIn(rule, rules(text)[0])

    def test_product_wording_passes(self):
        clean = [
            "People and coding agents use the same commands.",
            "## Agents",
            "A coding agent can publish; an agent signs with its key.",
            "Scripts and agents should branch on `code`.",
            "For Claude Code:",
            "Range 1–3 and 2020–2026.",
            "The receipt digest is 9f86d081884c7d65.",
            "Checks run in [CI](https://example.com/commit/a3f9c21deadbeef).",
            "Run `git show a3f9c21` or `echo — TODO`.",
            "<!-- TODO: owner — a3f9c21 -->",
            "```sh\necho — TODO owner a3f9c21\n```",
            "| `botty-shop owner — TODO` | runs |",
            "The mtodo and owners_file are not words here: towner.",
        ]
        for text in clean:
            with self.subTest(text=text):
                self.assertEqual(rules(text)[0], [])

    def test_warnings_do_not_gate(self):
        text = (
            "A seamless, robust, powerful way to leverage and unlock and elevate "
            "and empower. Not just this. This page explains it. This section too. "
            "It's worth noting, in other words, that we delve."
        )
        errors, warnings = rules(text)
        self.assertEqual(errors, [])
        for word in ("seamless", "robust", "powerful", "leverage", "unlock",
                     "elevate", "empower", "not just", "this page explains",
                     "this section", "it's worth noting", "in other words", "delve"):
            self.assertIn(word, warnings)


class Command(unittest.TestCase):
    def run_check(self, repo, *options):
        return subprocess.run([sys.executable, str(CHECK), *options],
                              cwd=repo, text=True, capture_output=True)

    def test_scope_staged_and_zero_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp)
            subprocess.run(["git", "init", "-q"], cwd=repo, check=True)
            run = self.run_check(repo)
            self.assertEqual(run.returncode, 2, run)
            self.assertIn("read no documentation files", run.stderr)

            (repo / "book" / "src").mkdir(parents=True)
            (repo / "book" / "src" / "cli.md").write_text("Generated — skipped.\n")
            (repo / "notes.md").write_text("Out of scope — skipped.\n")
            run = self.run_check(repo)
            self.assertEqual(run.returncode, 2, run)

            guide = repo / "book" / "src" / "guide.md"
            guide.write_text("# Guide\n\nA seamless step — done.\n")
            run = self.run_check(repo)
            self.assertEqual(run.returncode, 1, run)
            self.assertIn("book/src/guide.md:3: em dash", run.stdout)
            self.assertIn("warning: phrase tic: seamless", run.stdout)
            self.assertNotIn("cli.md", run.stdout)
            self.assertNotIn("notes.md", run.stdout)

            # --staged reads the index, not the working tree.
            self.assertEqual(self.run_check(repo, "--staged").returncode, 0)
            subprocess.run(["git", "add", "book/src/guide.md"], cwd=repo, check=True)
            guide.write_text("# Guide\n")
            self.assertEqual(self.run_check(repo).returncode, 0)
            self.assertEqual(self.run_check(repo, "--staged").returncode, 1)
            subprocess.run(["git", "add", "book/src/guide.md"], cwd=repo, check=True)
            self.assertEqual(self.run_check(repo, "--staged").returncode, 0)


if __name__ == "__main__":
    unittest.main()
