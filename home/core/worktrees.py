"""Manage Git worktrees from a project action or a terminal."""

import subprocess as sp
import sys
from pathlib import Path


def choose(prompt, options):
    result = sp.run(
        ["fzf", "--prompt", prompt, "--no-sort", "--read0", "--print0"],
        input="\0".join(options),
        text=True,
        check=False,
        stdout=sp.PIPE,
    )
    if result.returncode:
        sys.exit(0)
    return result.stdout.rstrip("\0")


def manage(repo):
    def git(*args):
        return sp.check_output(["git", "-C", repo, *args], text=True)

    records = git("worktree", "list", "--porcelain", "-z").strip("\0").split("\0\0")
    paths = [Path(row.split("\0")[0].removeprefix("worktree ")) for row in records]
    options = ["Create worktree"]
    if len(paths) > 1:
        options.append("Remove linked worktree")
    if choose("Worktrees › ", options) == options[0]:
        branch = input("Branch (existing or new from HEAD): ").strip()
        if not branch or branch.startswith("-"):
            return
        git("check-ref-format", "refs/heads/" + branch)
        folder = Path.home() / "code" / ".worktrees" / paths[0].name
        target = folder / branch.replace("%", "%25").replace("/", "%2F")
        exists = git("branch", "--list", "--format=%(refname)", branch).strip()
        args = [target, branch] if exists else ["-b", branch, target, "HEAD"]
        git("worktree", "add", *args)
    else:
        target = Path(choose("Remove › ", [str(p) for p in paths[1:]]))
        if input(f"Remove {target} (keep branch)? [y/N] ").lower() != "y":
            return
        # Never force removal of a dirty or locked checkout.
        git("worktree", "remove", target)
    sp.run(["project-index", "--refresh"], check=True, stdout=sp.DEVNULL)


if __name__ == "__main__":
    try:
        manage(sys.argv[1] if len(sys.argv) > 1 else ".")
    except sp.CalledProcessError:
        if sys.stdin.isatty():
            input("Worktree command failed. Press Enter to close.")
        sys.exit(1)
