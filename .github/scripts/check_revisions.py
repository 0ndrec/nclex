"""Checks the revisions of the built-in dialects' data (dialect specification, D-5.3).

Usage: check_revisions.py BASE

Every data file in data/dialects/ that differs between the commit BASE and the
working tree must raise its `revision` by exactly one (a new file starts at 1),
and CHANGELOG.md must have a line naming the dialect and its new revision, such
as "- `fanuc-mill` revision 2: ...". Deleting a data file is refused: a built-in
dialect is never removed.
"""

import re
import subprocess
import sys
import tomllib
from pathlib import Path

DATA = "data/dialects"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout


def main() -> int:
    base = sys.argv[1] if len(sys.argv) > 1 else ""
    if not re.fullmatch(r"[0-9a-f]{40}", base) or set(base) == {"0"}:
        print(f"no base commit ({base!r}): nothing to compare")
        return 0
    changed = git("diff", "--name-only", base, "--", DATA).split()
    changelog = Path("CHANGELOG.md").read_text(encoding="utf-8")
    errors = []
    for path in changed:
        if not path.endswith(".toml"):
            continue
        name = Path(path).stem
        if not Path(path).exists():
            errors.append(f"{path}: a built-in dialect's data file is never deleted")
            continue
        new = tomllib.loads(Path(path).read_text(encoding="utf-8"))["revision"]
        try:
            old_text = git("show", f"{base}:{path}")
        except subprocess.CalledProcessError:
            old = 0
        else:
            old = tomllib.loads(old_text)["revision"]
        if new != old + 1:
            errors.append(f"{path}: changed, so its revision must be {old + 1}, not {new}")
            continue
        line = re.compile(rf"`{re.escape(name)}`.*\brevision {new}\b")
        if not any(line.search(text) for text in changelog.splitlines()):
            errors.append(f"CHANGELOG.md: no line names `{name}` revision {new}")
    for error in errors:
        print(f"error: {error}")
    if not errors:
        print(f"{len(changed)} data file(s) changed; revisions and changelog in order")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
