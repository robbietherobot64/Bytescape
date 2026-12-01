#!/usr/bin/env python3
"""Generate a markdown report of shipped bug fixes for Bytescape tickets.

Scans git history for merge/commit messages referencing GitHub ticket numbers
("Fixes #12", "gh-12", "https://github.com/.../issues/12") and emits one
section per matched ticket: commit, author, date, subject. Meant for the
owner's recurring patch/report ritual (or a future workflow step).

Usage:
  scripts/ticket-pipeline/bugfix-patch-report.py [--repo PATH] [--since DATE]
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys

ISSUE_RE = re.compile(
    r"(?:fix(?:es|ed)?\s+#(\d+))"
    r"|gh-(\d+)"
    r"|github\.com/[^/\s]+/[^/\s]+/issues/(\d+)",
    re.IGNORECASE,
)


def git(repo: str, *args: str) -> str:
    out = subprocess.run(
        ["git", "-C", repo, *args],
        check=True,
        capture_output=True,
        text=True,
    )
    return out.stdout


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--repo", default=".", help="path to the git repo")
    ap.add_argument("--since", default=None, help="only commits after this date (YYYY-MM-DD)")
    args = ap.parse_args()

    log_args = ["log", "--no-merges", "--format=%H%x1f%an%x1f%ad%x1f%s", "--date=short"]
    if args.since:
        log_args += [f"--since={args.since}"]

    tickets: dict[str, list[tuple[str, str, str, str]]] = {}
    for line in git(args.repo, *log_args).splitlines():
        sha, author, date, subject = line.split("\x1f", 3)
        nums = {m for tup in ISSUE_RE.findall(subject) if (m := next((t for t in tup if t), ""))}
        for n in sorted(nums):
            tickets.setdefault(n, []).append((sha[:10], author, date, subject))

    if not tickets:
        print("No ticket-referencing commits found.")
        return 0

    print("# Bytescape bugfix patch report\n")
    for n in sorted(tickets, key=int):
        print(f"## Ticket #{n}\n")
        for sha, author, date, subject in tickets[n]:
            print(f"- `{sha}` {date} {author}: {subject}")
        print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
