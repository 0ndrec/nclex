"""Checks the revisions of the built-in dialects' data (dialect specification, D-5.3).

Usage: check_revisions.py [RELEASE]

Compares each data file in data/dialects/ with the release RELEASE, by default
the last release tag (v*.*.*) reachable from HEAD. A file whose dialect differs
from that release must have the release's revision plus one (1 for a new
file), however many commits changed it since, and CHANGELOG.md must have a line
naming the dialect and that revision, such as "- `fanuc-mill` revision 2: ...".
A file whose dialect is equal keeps its revision: sources, comments and layout
are not part of the dialect. Deleting a data file is refused: a built-in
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


def last_release() -> str:
    return git("describe", "--tags", "--abbrev=0", "--match", "v[0-9]*.[0-9]*.[0-9]*", "HEAD").strip()


def dialect(data: dict) -> dict:
    """The dialect a data file defines: the file without its revision and sources."""
    data = {key: value for key, value in data.items() if key != "revision"}
    codes = data.get("codes", {})
    data["codes"] = {
        address: {
            code: {key: value for key, value in entry.items() if key != "source"}
            for code, entry in table.items()
        }
        for address, table in codes.items()
    }
    return data


def main() -> int:
    release = sys.argv[1] if len(sys.argv) > 1 else last_release()
    released = {
        Path(path).name
        for path in git("ls-tree", "--name-only", release, f"{DATA}/").split()
        if path.endswith(".toml")
    }
    current = {path.name for path in Path(DATA).glob("*.toml")}
    changelog = Path("CHANGELOG.md").read_text(encoding="utf-8").splitlines()
    errors = [
        f"{DATA}/{name}: a built-in dialect's data file is never deleted"
        for name in sorted(released - current)
    ]
    changed = 0
    for name in sorted(current):
        path = f"{DATA}/{name}"
        new = tomllib.loads(Path(path).read_text(encoding="utf-8"))
        if name in released:
            old = tomllib.loads(git("show", f"{release}:{path}"))
            old_revision = old["revision"]
            if dialect(new) == dialect(old):
                if new["revision"] != old_revision:
                    errors.append(
                        f"{path}: its dialect is that of {release}, so its revision stays "
                        f"{old_revision}, not {new['revision']}"
                    )
                continue
        else:
            old_revision = 0
        changed += 1
        revision = old_revision + 1
        if new["revision"] != revision:
            errors.append(
                f"{path}: its dialect differs from {release}, so its revision must be "
                f"{revision}, not {new['revision']}"
            )
            continue
        line = re.compile(rf"`{re.escape(Path(name).stem)}`.*\brevision {revision}\b")
        if not any(line.search(text) for text in changelog):
            errors.append(f"CHANGELOG.md: no line names `{Path(name).stem}` revision {revision}")
    for error in errors:
        print(f"error: {error}")
    if not errors:
        print(f"{changed} dialect(s) changed since {release}; revisions and changelog in order")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
