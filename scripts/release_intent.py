"""Treat a newly added, versioned review marker as the only release request."""

import json
import os
from pathlib import Path
import re
import subprocess
import tomllib

STRICT_VERSION = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)")
SHA = re.compile(r"[0-9a-f]{40}")


def git(*args: str) -> str:
    return subprocess.check_output(["git", *args], text=True)


def validate_request(
    version: str, changes: list[tuple[str, str]], root: Path,
) -> bool:
    if not STRICT_VERSION.fullmatch(version):
        raise ValueError(f"Expected a stable Cargo version, got {version!r}")
    filename = f"docs/releases/v{version}.publish"
    if not changes:
        return False
    if changes != [("A", filename)]:
        raise ValueError(f"Only a new {filename} can request this release; prior markers are immutable")
    if (root / filename).read_bytes() != f"v{version}\n".encode("ascii"):
        raise ValueError(f"{filename} must contain exactly v{version} followed by a newline")
    notes = root / filename.replace(".publish", ".md")
    if not notes.is_file() or not re.search(r"^[-*] \S", notes.read_text(encoding="utf-8"), re.M):
        raise ValueError(f"Expected a user-facing list of changes in {notes}")
    return True


def main() -> None:
    with open("Cargo.toml", "rb") as f:
        version = tomllib.load(f)["package"]["version"]
    event = os.environ["GITHUB_EVENT_NAME"]
    ref = os.environ["GITHUB_REF"]
    sha = os.environ["GITHUB_SHA"]
    with open(os.environ["GITHUB_EVENT_PATH"], encoding="utf-8") as f:
        payload = json.load(f)
    if git("rev-parse", "HEAD").strip() != sha or not SHA.fullmatch(sha):
        raise ValueError("Unexpected checked out commit")
    requested = False
    if event == "pull_request" or (event == "push" and ref == "refs/heads/main"):
        if event == "push":
            # Never grant authority on a forced push, initial ref creation or deletion.
            if payload.get("ref") != ref or payload.get("after") != sha:
                raise ValueError("Unexpected push context")
            if any(payload.get(key) for key in ("forced", "created", "deleted")):
                before = None
            else:
                before = payload["before"]
        else:
            before = payload["pull_request"]["base"]["sha"]
        if before is not None:
            if not SHA.fullmatch(before):
                raise ValueError("Unexpected base commit")
            subprocess.run(["git", "merge-base", "--is-ancestor", before, sha], check=True)
            fields = git("diff", "--name-status", "-z", "--no-renames", before, sha,
                         "--", ":(glob)docs/releases/*.publish").split("\0")
            fields.pop()
            if len(fields) % 2:
                raise ValueError("Unexpected Git diff")
            requested = validate_request(version, list(zip(fields[::2], fields[1::2])), Path("."))
    publish = requested and event == "push" and ref == "refs/heads/main"
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        print(f"publish={'true' if publish else 'false'}", file=output)
    print(f"Run {version}: " + (
        "reviewed release requested" if publish else
        "release marker valid (no publication from a PR)" if requested else "verification only"
    ))


if __name__ == "__main__":
    main()
