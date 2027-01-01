---
name: finish-task
description: Finish a task in Ravel. Rebase the branch on the latest main, run the tests, commit, push the branch without opening a PR, build, then ask whether to install. Use when the user says to finish, wrap up or land the work, or to rebase, test and push it.
---

# Finishing a task

Do these steps in order. Each one must succeed before the next one starts. If a step fails, stop there, say what
failed and show the output, and fix it only when the cause is in this task's own change. Never open a pull request.

## 1. Put the work on its own branch

Each change gets its own branch off `main` with exactly one commit.

- On `main`, or on a branch that holds other work: create a new branch from `origin/main` named for the change, with
  a prefix like the repo's others (`feat/`, `fix/`, `chore/`, `docs/`). Carry over only this task's files and leave
  the user's other uncommitted edits alone.
- On a branch that already has this change's commit: keep it. The commit in step 4 is an amend.

## 2. Rebase on the latest main

```sh
git fetch origin
git rebase --autostash origin/main
```

`--autostash` keeps uncommitted work across the rebase. If there are conflicts, resolve the ones whose right answer
is clear from both sides and `git rebase --continue`. If a conflict needs a choice about behaviour, stop and ask the
user. Don't `git rebase --abort` without saying so.

## 3. Run the tests

```sh
.venv/bin/python tests/run.py
```

It runs only what changed since the tests last passed. It can take minutes, so run it in the background. Run it after
the rebase, so the tests see the code that will be pushed. Build and test with cargo as it is: no `RUSTFLAGS`,
`CARGO_INCREMENTAL`, `CARGO_PROFILE_*` or other settings of your own. If the disk is short, say so and leave
`cargo clean` to the user.

If a test fails, find out whether this change broke it. Fix it if so and run the tests again. If it also fails on
`origin/main`, report it and ask before going on.

## 4. Commit

Follow the commit-messages skill for the subject and description.

- New branch: `git add` this task's files only, then `git commit`.
- Branch already holding this change's commit: `git commit --amend` and update the message to cover the whole change.

Check `git status` afterwards: nothing of this task's left uncommitted, and nothing else swept in.

## 5. Push, without a PR

```sh
git push -u origin <branch>
```

If the branch was pushed before and the rebase or amend rewrote it, use `git push --force-with-lease`. Never push to
`main`, and never force-push a branch that isn't this task's. Don't run `gh pr create`.

## 6. Build

Build from the checkout the work is in, a worktree included, with the project's scripts:

- The REAPER extension, always: `hosts/reaper/build_mac.sh`, which writes
  `hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib`.
- The app too, when the change touches `hosts/app` or the app's AppKit code: `hosts/app/build_mac.sh`, which writes
  `hosts/app/build/Ravel.app`.

On Linux, use `hosts/reaper/build_linux.sh`. On Windows, `hosts\reaper\install.ps1` builds and installs in one step,
so ask before running it.

These builds take a while. Run them in the background.

## 7. Ask before installing

Don't install on your own. Ask the user whether to install the build into REAPER. Installing replaces the extension
REAPER loads, and REAPER has to be closed first.

On a yes, run `hosts/reaper/install.sh` from the same checkout. If it says REAPER is still running, ask the user to
close it and try again. For the app, say where `Ravel.app` is and ask before copying it anywhere.

## Report

Finish with a short summary:

- the branch, and that it's pushed with no PR,
- the commit's subject,
- which tests ran and whether they passed,
- what was built and where,
- whether it was installed.
