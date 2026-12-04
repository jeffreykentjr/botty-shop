"""Exercise documentation discovery, Markdown/HTML handling, and partially staged edits."""

from pathlib import Path
import subprocess
import tempfile

CHECK = Path(__file__).resolve().parents[1] / "tools" / "check_english.py"


def check(repo, *options, expected=0):
    run = subprocess.run(
        ["uv", "run", str(CHECK), *options], cwd=repo, text=True, capture_output=True
    )
    assert run.returncode == expected, (run.stdout, run.stderr)
    return run.stderr


with tempfile.TemporaryDirectory() as tmp:
    repo = Path(tmp)
    subprocess.run(["git", "init", "-q"], cwd=repo, check=True)
    guide = repo / "new-guide.md"
    guide.write_text(
        "# Color and fit\n\n`tyre.slick@2` [tire](tyre.md)\n\n"
        "~~~sh\necho centre\n~~~\n\nUse British-built parts with the labelled rim.\n"
        "![Wheel colour](wheel-colour.png)\n"
    )
    html = repo / "help.html"
    html.write_text('<script>let colour;</script><input aria-label="Choose tyres">\n')
    report = check(repo, expected=1)
    assert "new-guide.md:9: use 'labeled'" in report, report
    assert "new-guide.md:10: use 'color'" in report, report
    assert "help.html:1: use 'tires'" in report, report
    assert report.count(": use '") == 3, report
    subprocess.run(["git", "add", "new-guide.md"], cwd=repo, check=True)
    guide.write_text("# Tire catalog\n")
    html.unlink()
    check(repo)
    assert "new-guide.md:9:" in check(repo, "--staged", expected=1)
    subprocess.run(["git", "add", "new-guide.md"], cwd=repo, check=True)
    guide.write_text("# Tyres\n")
    check(repo, "--staged")
