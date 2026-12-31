# Gitok

Gitok is a desktop Git client built with Rust and [GPUI](https://github.com/zed-industries/gpui).
Open a single repository or bring several independent repositories into one
workspace. If your project uses nested submodules, you can review changes at
every level and push commits in order, starting with the deepest submodule.

## Why the name Gitok?

**Gitok** stands for **Git OK**. In the Sambas language, *gitok* means
**“like this”** (*begini* or *seperti ini* in Indonesian).

[Get started](#getting-started) · [Workspaces](#workspaces) ·
[Sync](#syncing-repositories) · [GitHub](#github-issues-and-pull-requests) ·
[Troubleshooting](#troubleshooting-and-recovery) ·
[Platform support](#platform-support)

![Gitok showing changes in the app repository and its packages/ui submodule](docs/images/changes.png)

The sidebar shows the parent repository and its submodules together.
**Changes** separates staged and unstaged files, with **Commit** and
**Auto Commit** below the file list.

- [Review diffs](#reviewing-changes) and stage, unstage, or discard individual
  files or hunks. Select individual lines to stage or unstage.
- [Prepare commits](#preparing-commits) with local message suggestions or an
  optional AI agent. Split unrelated changes into separate commits.
- [Explore history](#history), create or switch branches, and resolve conflicts.
- [Fetch, pull, and push](#remotes-and-pull-strategies) across repositories,
  including [forks](#pushing-to-a-fork-or-another-branch).
- Use stashes and worktrees to switch tasks, or [give an agent a task in a
  separate worktree](#running-an-agent-task-in-a-worktree).

## Getting started

Gitok uses the [Git](https://git-scm.com) executable on your computer.
Install **Git 2.38 or later** and select it under **Settings → Git** if needed.
Your SSH configuration, credential helpers, hooks, and commit signing work
as they do in the terminal.

The [**GitHub CLI**](https://cli.github.com/) is optional. Sign in with `gh` to
read issues, pull requests, and the merge queue inside Gitok. You can select
a remote and open links in your browser without signing in through `gh`.
For [GitLab issues and merge requests](#gitlab-issues-and-merge-requests),
sign in with the optional [GitLab CLI](https://docs.gitlab.com/cli/).

See the [installation guide](docs/instalasi.md) if Gitok cannot find Git or
`gh`, or if your desktop and terminal use different values for `PATH`.
For a release build, see [updates and rollback](docs/instalasi.md#update-dan-rollback)
for options on your platform.

<a name="menjalankan-dari-kode-sumber"></a>

### Running from source

Install [Rust](https://rustup.rs) 1.100 or later, Git, and the
[build tools for your platform](docs/pengembangan.md#persiapan).
Then run the following commands, replacing `/path/to/project` with the
folder you want to open.

```sh
git clone https://github.com/srctool/gitok
cd gitok
cargo run -p gitok-app -- /path/to/project
```

Local builds run as **Gitok Dev**, separate from an installed copy of Gitok.
On macOS, `./build-app.sh` creates `Gitok Dev.app` so you can launch it
from Finder.

### Opening a project

Choose **Open folder** or right-click empty space in the sidebar and choose
**Add Repository…**. Select one or more Git repositories. To add more,
click **+** above the open repositories or drag folders into the window.
A named workspace is optional.

Click a repository to see its details. The badge next to each repository
updates as files change, including in repositories you aren't viewing.
Right-click a top-level repository and choose **Close Repository** to
remove it and its submodules from the sidebar. Its files and Git history
stay on disk. Closing a tab leaves the repository in the sidebar.

When you launch Gitok without a path, **Settings → Start with → Last project**
restores the open repositories and your selection, or the last named
workspace. Closing the last repository leaves the sidebar empty. Choose
**Project list** to start on the Projects screen instead.

### Cloning or initializing a repository

In **Projects** or on the welcome screen, choose one of these options.

- **Clone** accepts an HTTPS or SSH URL. Select a parent folder with
  **Choose folder…**, then enter a subfolder name or choose **Use repo name**
  to take the name from the URL. Check the full destination path before you
  start. Gitok only clones into a new or empty folder. If the folder already
  contains files, choose another folder or name. You can cancel a clone in
  progress.
- **Initialize** turns an existing folder into a Git repository. It leaves
  existing files unstaged and creates no commits.

Gitok opens the repository and adds it to **Projects** when the operation
finishes.

### Command Palette

Press **⌘K** on macOS or **Ctrl+K** on Windows and Linux, or click the
magnifying glass in the lower left. Type an action name, select it with
**↑** or **↓**, and press **Enter**. Unavailable actions include a reason.

- **Find files** searches names and paths in the selected repository.
  Select a changed file to see its diff. If the file appears in both
  **Staged** and **Changes**, choose which version to review. Gitok reveals
  unchanged files in your file manager.
- **Find commits** searches commit messages and hash prefixes of at least
  four characters in the history of `HEAD`. Press **Enter** to open a commit.
- **Search workspace history** runs the search across selected repositories.
  Try `#42` for an issue number, `-S"old name"` for a change in the number of
  occurrences, or `-Gpattern` for added or removed lines. Each repository
  reports up to 30 matches independently. **Open** switches to the source
  repository and shows the commit or the matching file diff.
- **Workspace commit timeline** merges the latest 30 commits per selected
  repository using commit time. Both local date filters are inclusive.
  **Open** shows commit details in the source repository.
- **Submodule dependency graph** shows each nested dependency, the commit
  in its immediate parent’s index and the local HEAD. Choose **Compare**
  on a changed link to inspect that exact pair. **Preview sync** opens
  Smart Submodule Sync for the root without publishing anything.

- **Workspace pull requests** lists open PRs for the GitHub sources selected
  in Remotes. Load another 25 per source with **Load more**. A short issue
  reference such as `#42` belongs to its base repository. Use `team/api#42`
  to link across repositories, or put `Task: rollout` on a separate line.
  Use `Depends on: team/api#7` for explicit dependencies. Gitok also shows
  stacked branches from loaded PRs. Open details to review a PR worktree,
  or Actions for the head commit. Compose requires a confirmed push.

The palette shows up to 60 results. Narrow your search if needed.
**Esc** clears the search field when it contains text and closes the
palette when the field is empty.

### Keyboard navigation

Press **Tab** to focus the sidebar and **↑** or **↓** to select a repository.
Tab to a file and press **Enter** to open its diff. To stage the file, press
**Shift+F10** on its row and choose **Stage**. Tab to the message field,
write your commit message, and press **⌘Enter** on macOS or **Ctrl+Enter**
on Windows and Linux.

## Reviewing changes

### Diff

![Side-by-side diff of README.md with Discard this part and Stage this part buttons](docs/images/diff.png)

Select a file in **Changes** and press **Space** to preview its diff. Gitok
marks additions and deletions and highlights the words that changed. Choose
**Side by side** for two columns or **Unified** for one. Gitok remembers
the layout for the next file.

Choose **Full Screen** in either layout to hide the other panels. Press
**Esc** once to restore the panels and again to close the preview.

#### Staging files, hunks, and lines

- For a **whole file**, drag it to **Drop to stage** or **Drop to unstage**
  below the list in **Changes**. Dragging works for regular files. Press
  **Esc** to cancel, or use the buttons or keyboard shortcuts instead.
- For a **hunk** (a block of changes), use the buttons below it to stage,
  unstage, or discard just that block.
- For **individual lines**, open **Lines…** and click the lines you want,
  or move with **↑** and **↓** and toggle a line with **Enter** or **Space**.
  For a replacement, select both the old line (`-`) and the new line (`+`).

In the line preview, **In commit** marks what the commit will include and
**Unstaged** marks what will stay in the working tree. Check the preview,
then choose **Stage selected** or **Unstage selected**. Both actions change
only the index (the staging area). If the diff changes, reopen it and
select the lines again.

#### Reading and searching a diff

Drag the divider in **Side by side** to resize the columns. **Word Wrap**
wraps long lines and **Syntax** highlights code.

In **Full Screen**, choose **Expand Context** for 20 lines of context,
**Show Full File** for the entire file within the 4 MiB patch limit, or
**Ignore Whitespace** to hide whitespace changes. All three options open a
read-only preview. Choose **Restore original diff** before staging or
discarding changes.

Press **⌘F** on macOS or **Ctrl+F** on Windows and Linux to search the loaded
lines. The search is case-sensitive. Use **Enter** and **Shift+Enter** to
move through the first 1,000 matches. **Esc** closes the search. In full
screen, click the minimap or use **Previous Change** and **Next Change**
to jump between changes.

#### Tracking your review

Choose **Mark as Reviewed** to save your reading position on this computer.
**Reviewed** applies to the current repository, file, and comparison base.
**Changed since review** flags later edits in the working tree, including
an agent's worktree. **Review scope changed** means the comparison base
has changed.

In **Full Screen**, choose **Open in Editor** to jump to the top visible
line on the result side. If the line has moved, Gitok follows it only when
its text occurs exactly once in the local file.

#### Diff themes

Open **Diff Theme** on the toolbar in **Changes**, revision comparisons,
or **Compare Files**. The default, **Follow app**, uses the application
theme. To change only the diff colors, choose **Light**, **Dark**, **Paper**,
or **Midnight**. Your choice applies to all text diffs and persists across
restarts. Changing the theme preserves your reading position.

#### Structural Diff

Under **Settings → Git Tools → Manage tools**, select **difftastic**,
check the `difft` executable or install it, then enable it for the current
repository. See the [Difftastic installation guide](https://difftastic.wilfred.me.uk/installation.html)
for manual setup.

In **Full Screen**, choose **Structural Diff** to compare local copies of
both versions. Gitok highlights changed tokens on the original lines.
A formatting-only edit can show no syntax changes. Use **Restore original
diff** to see every change before staging, unstaging or discarding it.
This preview is read-only. Closing it also cancels a pending comparison.

Gitok accepts UTF-8 text up to 512 KiB per side and displays up to 500
changed lines. If Difftastic falls back to text, takes more than 15 seconds
or returns a result Gitok cannot verify, Gitok reloads the Git diff.
The integration was tested with Difftastic 0.72.0.

#### Suggest Resolution

Enable [Mergiraf](https://mergiraf.org/installation.html) for the repository
under **Settings → Git Tools → Manage tools**. In the conflict editor,
choose **Suggest Resolution** for a text conflict with a base and both
sides. Gitok runs Mergiraf on temporary copies and shows the changes
against your current draft, including the number of conflicts left.

Choose **Keep my edits** to discard the suggestion or **Edit suggestion**
to replace the draft. Remove any remaining markers and compare the result
with either side. Only **Save and mark resolved** writes and stages the
file. If Mergiraf fails or times out, you can keep editing manually.
The integration was tested with Mergiraf 0.20.0.

#### External diff tools

Under **Settings → External Diff Tool**, Gitok looks for Meld (`meld`),
KDiff3 (`kdiff3`), or VS Code (`code --diff`) on `PATH`. Use
**Choose executable…** to select another program that accepts two file paths.

Choose **External Diff** in **Full Screen**. Gitok passes complete copies of
the before and after versions, in that order, including any whitespace hidden
in Gitok. For unstaged changes, the first copy comes from the index and the
second from the working tree.

Each side can be up to 16 MiB. An empty file stands in for a missing or
deleted version. Editing a copy leaves the project and index untouched.
Gitok removes the temporary copies when you close the window.

### Image diffs

For PNG, JPEG, GIF, and WebP files, **Before** and **After** show the images
and their dimensions. The versions depend on where you open the diff.

| View | Before | After |
| --- | --- | --- |
| **Changes** | Index | Working tree |
| **Staged** | Last commit | Index |
| **History** | First parent | Selected commit |

Previews show the first frame of an animation. Each file can be up to
16 MiB, with a maximum width and height of 4,096 pixels.

### Compare Files

In **Open a project** or **Projects**, click **Compare Files** next to
**Open folder**. Select **Choose left file…** and **Choose right file…**.
Gitok compares the files locally, even if they belong to different
repositories or sit outside a repository. It leaves your current project
and recent projects list unchanged.

Gitok highlights differences side by side. Use **Previous Change** and
**Next Change** to move between differences, **Swap** to switch sides,
or **Reload** to read both files from disk again. This read-only view
supports UTF-8 text files up to 2 MiB and 50,000 lines each.

## Preparing commits

### Git identity

Open **Repository profiles** from the Command Palette to see the active
author and committer for every repository. Choose **Change**, name a
profile such as Work, Personal or a client, then choose **Use current
identity**. Review the expected identity and mismatch warning before
saving. Reuse a profile in another repository with **Use profile**.

A repository profile takes precedence over the workspace expectation in
all workspaces that contain that path. **Use workspace default** restores
the previous check. Unassigned profiles can be deleted. These choices
change Gitok warnings only. Git continues to choose the commit identity.

Check your Git name and email above the commit draft or in **Remotes**.
Gitok shows both the author and committer if they differ.

Choose **Expect this identity** to save the expected identity for the
current project or named workspace in Gitok's local settings. **Clear
expectation** removes it. Neither action edits your Git configuration.
Check the expected identity again if you rename the workspace.

**Identity mismatch** warns you when the current identity differs from the
saved one. Check the repository rows in the **Push All**, **Fetch All**, and
**Smart Submodule Sync** previews as well. If the identity changes while a
commit is queued, Gitok stops the commit. Refresh and review the identity
and staged changes.

### Deployment profiles

Open a repository and go to **Settings → Git Tools → Deployment profiles**.
Give each destination a unique name, such as Staging or Production.
Choose SFTP (the default) or FTPS. Plain FTP requires explicit consent
because it sends files and credentials without encryption.

Enter a hostname or IP address, an optional port, and an absolute remote
folder such as `/www/site`. Leave credentials out of these fields.
Choose **Save profile**. To edit a profile, select its name. To remove it,
choose **Remove profile** and confirm. Profiles are local to this repository.
Saving a profile does not activate a tool, connect to a server or deploy files.

To activate [git-ftp](https://github.com/git-ftp/git-ftp) separately, go to
**Settings → Git Tools → Manage tools → git-ftp**. Check the executable
and version, then choose **Enable for this repository**. The macOS installer
uses Homebrew after confirmation. Other platforms have a manual installation guide.
Commit, Push and Sync never trigger deployment.

With a saved profile and git-ftp enabled, choose **Preview deployment** in
**Settings → Git Tools**. Select a destination and enter a local branch,
tag or commit (default `HEAD`). Choose **First upload** to list all files
or **Update** and enter the full SHA-1 from the destination's `.git-ftp.log`.
Choose **Preview files** to review the destination, resolved commit, uploads
and deletions. This offline preview trusts the supplied baseline. It never
contacts the server.

To send files, review the exact commit, server, folder and file lists. Choose
**Review deployment** and select how to sign in.

- **Use once** is the default. Enter the hosting username and password for this deployment.
- **Remember for this session** keeps the login in memory after a successful
  transfer, only for this repository and profile. Choose **Forget login** to
  clear it. Closing the project, changing the profile, disabling git-ftp or a
  failed deployment also clears the remembered login.
- **Use .netrc** reads the matching entry in your existing home `.netrc` file.
  Gitok never writes to that file.

Choose **Confirm deployment** for each transfer, even with a remembered
login. Only confirm for a trusted host. An existing remote folder is
required. For SFTP, verify the host key independently and
add it to `~/.ssh/known_hosts` first. FTPS uses implicit TLS. Plain FTP exposes
credentials and content to the network.

Gitok repeats the dry run at the pinned commit, checks the server log and
stops if the plan or baseline changed. First upload requires an absent log.
Check the server manually before a first upload because some FTP servers also
report unreadable files as missing. The reviewed git-ftp file list is applied
with curl, checking each operation before updating and reading back the log.
Avoid simultaneous deployments. There is no remote lock or automatic rollback.

The last attempt for each destination is recorded locally with its time,
revision and outcome. If interrupted, inspect the server for partial changes.
Gitok never retries automatically. To deploy an older revision, enter it
and the current server hash, preview the changes and confirm again.

Gitok uses git-ftp 1.6 and curl with support for the selected protocol.
It checks out the commit in a temporary repository and honors its
`.git-ftp-ignore`. Staged, unstaged and untracked changes stay local.
Preview requires a SHA-1 repository, a hostname or IPv4 address and an
absolute folder with URL-safe characters. Symlinks, submodules,
`.git-ftp-include` and tracked deployment logs are unsupported.

### Suggest Fixups

With a local branch checked out, enable [git-absorb](https://github.com/tummychow/git-absorb)
in **Settings → Git Tools → Manage tools** for this repository. Stage the
edits you want to review and choose **Suggest Fixups** in **Changes**.
Gitok runs the tool in a temporary repository with a separate index.
It considers up to ten recent first-parent commits and stops at a merge
or history already visible in a remote-tracking branch.

Review each target hash and subject, the original line numbers and the
number of lines added or removed. **Create Fixups** makes one `fixup!`
commit per matching target through Git, including your commit hooks.
Unmatched edits stay staged. Unstaged work stays on disk. If a hook stops
the sequence, check History and preview the remaining staged edits again.

When the working tree is clean, **Review Autosquash** opens a separate
interactive rebase preview. Confirm it separately to rewrite history.
You can also select the oldest target in History and use **Edit history**
and **Autosquash** later. This integration supports SHA-1 repositories
and up to 4 MiB of text patches. Tested with git-absorb 0.9.0.

### Scan for Secrets

In **Settings → Git Tools → Manage tools**, check or install
[Betterleaks 2](https://github.com/betterleaks/betterleaks#installation)
and enable it separately for each repository you want to scan.

Choose **Scan for Secrets** beside **Staged** in **Changes**, or use
the same action in **All Changes** for the current group. Gitok scans
the full staged text of added or changed files. It ignores later edits
on disk and reports skipped repositories, submodule pointers, binary
files and non-UTF-8 files. The text limit is 4 MiB per repository.
Review each reported path, line and type before committing. A scan
does not change the index or prevent a manual commit.

When enabled, Gitok also scans the request prepared for AI-assisted
**Auto Commit** and **Code review** after applying file exclusions.
A finding, a missing scanner or an incomplete report stops the request.
The alert identifies the line in the request, which can include instructions
and removed lines. **No AI** stays local. The scanner uses built-in rules,
redacted reports and no online credential validation. Tested with
Betterleaks 2.0.3.

### Auto Commit

Click **Auto Commit** to draft a message you can review before committing.
The default, **No AI**, generates the message locally. To use an installed
agent, choose Claude, OpenCode, or Hermes under **Settings → Agent**.
Gitok checks the program with `--help` without sending repository contents.

When you request an AI message, Gitok sends file names, diff excerpts, and
instructions to the selected agent. You can use
[sensitive file rules](docs/instalasi.md#mengecualikan-file-dari-permintaan-ai)
to block private files from **Auto Commit**, **Code review**, and **Agent task**
requests.

If Gitok cannot find the program, your draft stays available. Choose
**Agent settings** to [fix the program path](docs/instalasi.md#agent-ai-opsional)
or **Use a message without AI** to generate a local message for this commit.

Under **Settings → Commit message preferences…**, choose English or Indonesian
and a plain message or Conventional Commits format. These preferences apply
to local suggestions and agent requests. Only AI-assisted **Auto Commit**
sends your extra instructions. Gitok saves the executable path for each
agent and also uses it for **Code review**. Leave the path blank to use `PATH`.

### Reviewing code before a commit

Select an agent in **Settings**, then open **Code review…** below the commit
message field in **Changes**. Check the scope before choosing **Review**.
If you have staged changes, Gitok reviews only those changes. Otherwise,
it reviews changes to tracked files, excluding submodules.

The agent and its provider may receive file paths and diff contents.
Check for secrets first. Gitok limits input to 100 files and 64 KiB of diff
text and flags partial results. Each finding points to a file and line number
in the old version for deletions or the new version for additions. Review
suggestions before editing your code. Closing the dialog cancels an active
request.

### Sharing changes as a patch

Open **Create or apply a patch** from the command palette. Pick **Staged**
or **Unstaged**, include the files to share, and choose **Preview export**.
Save to a new file. Gitok preserves binary changes and the original bytes
even when the preview shows only the beginning. Patches are limited to
64 MiB. Stage new symlinks first and export nested changes from their own repo.

Use **Open patch** to review the affected paths and check for conflicts.
**Apply to working tree** runs a second check against the reviewed repository
and uses the same bytes you opened. It leaves staging untouched. If any file
conflicts, resolve it first and reopen the patch.

### Changelists

Use changelists to keep related files together across commits. Open
**Changes → Changelists…**, enter a list name, and click **Create**.
Choose a destination list and click **Add** or **Move here** on a file.
Each path can belong to one list. **Group unassigned** applies the same
local suggestions as [Group staged](#group-staged) to files outside a list.

1. Review the files at the top of the list. Click **Diff** to inspect a file
   in **Changes**, then reopen **Changelists…** to continue.
2. Choose **Stage list** to stage any unstaged files. Gitok preserves your
   selection for files marked **Partial**. Select additional lines in
   **Changes** if needed.
3. Click **Review commit…**, check the files and message, and confirm the
   commit. Repeat for the next list. Staged files outside the current list
   stay staged.

Gitok saves list names and paths locally for each repository and branch.
Unchanged files disappear from view and return to their list the next time
they change. **Remove** takes a file out of the list. **Delete list** removes
the list and leaves the files and index intact.

### Group staged

To split staged work into several commits, stage the files or hunks you want
to include and open **Changes → Group staged…**. Gitok groups files locally
by folder and by type, such as documentation, tests, or other code. This
step runs without an agent.

Use **Split** to start a new group with one file or the arrows to move a
file to an adjacent group. **Skip** leaves a file staged. Edit the message
for each group, then choose **Commit** to commit each nonempty group in
order. **Cancel** discards the plan.

Gitok uses only staged content. If it stops partway through, check the
hashes of completed commits and the list of files whose status is still
unconfirmed. Check **History** as well if a Git hook changed the result.
Reopen **Group staged…** to review the remaining changes.

### Running an agent task in a worktree

1. Select an agent in **Settings**. Open **Worktrees**, enter a new branch
   name, and choose **Create worktree**. Choose a name that isn't already in
   use so the branch starts at the current commit.
2. On the new worktree's row, choose **Agent task…**. Check the branch,
   commit, folder, and agent. Enter the relative path to one tracked file
   and your instructions. The worktree must be clean.
3. Choose **Send file and run** only if you can share the instructions,
   path, and entire file with the agent and its provider. The limits are
   64 KiB for the UTF-8 text file and 4 KiB for instructions. Choose **Stop**
   or close the dialog to cancel a running task.
4. Choose **Review changes** to open the worktree. Inspect the diff in
   **Changes**, stage the parts you want, and commit. If you already closed
   the dialog, choose **Open** on the worktree's row.
5. Reopen the destination repository and switch to the target branch.
   In **Branches**, merge the task branch. Save your work and back up any
   ignored files you need before removing the worktree.

## History

![History graph showing the feature/folders branch merging into main and two version tags](docs/images/history.png)

The **History** graph shows how commits, branches, and tags relate to one
another. Hollow circles mark merge commits. Choose **All branches** to
include unmerged local and remote branches. If the graph has more than ten
lanes, use the arrows next to **File history…** to scroll horizontally.

Right-click a commit with a branch, tag, or remote label. Choose **Solo**
to see the history reachable from that label or **Hide** to see the history
of the other labels, including shared ancestors. **Show All** clears the filter.

With the list focused, use **Alt+Left** and **Alt+Right** to revisit a
repository, commit, or diff without switching branches. You can also choose
**Navigate back** and **Navigate forward** in the Command Palette.

### Comparing revisions

Choose **Compare…** to compare two commits, branches, or tags. Filter by
part of a path, file extension, or change type. Gitok reads both revisions
without changing the index or your local files.

Select a submodule row to see the direction of the change and the commit
hash each parent revision recorded. Choose **Compare submodule** to explore
files or nested submodules. If a commit is missing locally, choose
**Fetch submodule**, wait for it to finish, then choose **Check again**.

### File history and blame

Open **File history…** and search for a file by name or path in the latest
commit. To start from the revision you're reviewing, click **History** in
the diff panel. Choose a revision to open its diff. Gitok follows renames
that Git detects.

**Blame** shows the author and commit that last changed each line in the
selected revision. Select a line to open the commit details and press **Esc**
to go back. If that revision deleted the file, Gitok shows the contents
just before deletion. Uncommitted local edits are excluded.

### Browse files

Select a commit in **History** and click **Browse files…** to explore its
folders and files. **Diff with working tree** shows tracked changes at the
same path, including unstaged edits. **Show file** returns to the committed
version. Browsing leaves your checkout and index untouched. Previews support
UTF-8 text up to 512 KiB. Submodules appear as commit pointers.

### Tags and release notes

In **History**, open a commit and choose **Tag & release**. Enter the tag
and, optionally, a previous tag on the same line of history. **Review tag**
builds an editable draft from up to 500 commits through the selected commit.
Use **Copy draft** or **Save as…** before closing or changing the range.
Choose a new Markdown file. Gitok leaves existing files untouched.

For optional grouping by Conventional Commits, open **Settings → Git Tools
→ Manage tools**, select **git-cliff**, check or install it, then enable
it for the repository. In either release dialog, choose **Draft with
git-cliff**. Compare the preview with your edits before choosing
**Replace draft** or **Keep my draft**. Gitok uses its own configuration,
requests [offline processing without external commands](https://git-cliff.org/docs/usage/args/)
and checks that the result covers exactly the reviewed commits. Plain
subjects appear under **Other changes**. If generation fails, you can
continue editing the original draft.

**Create local tag** keeps HEAD and staging intact. To publish, review the
same tag again, choose **Review push** for one remote and check its address.
**Publish tag** can trigger remote workflows, including automatic releases.
Gitok does not publish the draft or force an existing tag to move.

Open **Workspace release manager** from the command palette to prepare tags
for each repository’s HEAD and edit each changelog separately. Reviewing
the same range after creating a tag keeps your edits. Leave a version
blank to skip that repository. Gitok compares committed submodule pointers
with the index and nested checkouts. Create each local tag separately, then
review again to publish. Results stay in this window. After confirmation,
Gitok checks the remote and skips sending a tag it already has at the same
object.

### Exporting a ZIP

Open a commit in **History** and choose **Export ZIP**. To change revisions,
choose **Commit or tag**, enter the tag or commit, then **Review ZIP**.
Check the full commit hash and excluded submodules before **Save ZIP**.
Choose a new filename. Gitok streams the archive from that commit, respects
Git’s export attributes and leaves any existing destination untouched.

### Finding the first bad commit

In **History**, open the commit where you know the problem occurs and choose
**Bisect**. Paste the full hash of a known good ancestor. Copy each candidate
hash, test it in a separate checkout, then select **Good** or **Bad** until
Gitok identifies the first bad commit. Close the dialog to finish or cancel.
The session stays in memory and leaves your branch, staged changes, working
files and any command-line bisect session untouched.

### Checking out an older commit

Open a commit and click its short hash to copy the full hash. To copy a
branch name, click the copy icon next to it in **Branches**.

Choose **Check out…** in the commit details to open that revision in your
working tree. Git carries local changes over when possible and refuses the
checkout if it would overwrite them. Your branch stays at its current commit.

With a **detached HEAD**, new commits belong to no branch. Use
**Branches → Create branch** to keep your work at this point. If you were
just looking around, choose **Switch** on your original branch to return.

### Amending or undoing the last commit

Open the latest commit in **History** or search the Command Palette for
**Amend last commit** or **Undo last commit**. Check the hash, branch, and
file list before confirming.

- **Amend** replaces the last commit. To change only the message, make sure
  **Staged** is empty. To change the contents, stage your edits in **Changes**.
  The dialog shows the old message, additional staged changes, and the final
  commit contents relative to the first parent.
- **Undo last commit** moves `HEAD` to its first parent and leaves the index
  and working files intact. The undone changes join any changes already
  staged, so edits that cancel each other out may disappear from the list.
  Unstaged edits stay unstaged. Gitok fills an empty draft with the previous
  message. `ORIG_HEAD` holds the previous hash until another Git operation
  overwrites it.

Undoing the first commit leaves the branch with no commits. After undoing a
merge, making an ordinary commit will lose the link to the second parent.

Both actions change local history only. Gitok warns you if a locally known
remote branch already contains the commit. Run **Fetch** first if that
information may be stale. Coordinate with your team before rewriting shared
history.

### Cherry-pick, revert, and interactive rebase

Start with a clean working tree and index. In **History**, select a commit
and open **Edit history…**. Check the target branch and commit before
confirming **Cherry-pick** or **Revert**. Each creates a new commit.
Enable **All branches** to pick a commit from another branch.

**Interactive rebase** covers the selected commit through `HEAD`. Reorder
commits from top to bottom or use **Drop** to remove one. Keep at least one
commit. Gitok supports ranges without merge commits within the last 100
commits along the first-parent history. Run **Fetch** before reviewing
warnings about published commits, since these checks use local
remote-tracking references. Coordinate with your team before rebasing
shared commits.

### Reviewing a rebase

Choose **Compare commit series** from the command palette after a rebase.
Gitok remembers the most recent completed non-root interactive rebase for
each repository in this session. You can also start in **Compare revisions**
and supply the two bases. Each range excludes its base and includes its tip.

Git matches up to 300 non-merge commits per side. Review **Changed** entries
with **Show changes** and check **Added** and **Dropped** entries separately.
**Compare files** opens the two fixed revisions in the usual file review.
This compares the full trees, which can differ even for identical patches
applied on different bases.

### Protected branches

In **Branches → Protected branches**, enter an exact name like \`main\` or a
case-sensitive prefix like \`release/*\`. **Protect locally** adds a
\`gitok.protectedBranch\` entry to this repository's Git config. Remove a
local rule in the same dialog. Inherited rules must be edited at their
source. Cleanup and stack updates also respect these entries.

Gitok warns before committing or pushing on a matching branch, including
a one-time push to a protected destination. **Create and switch** keeps
your draft, staged files and working changes so you can review the operation
on the new branch. **Continue anyway** approves the reviewed operation.
Check warnings on individual rows in Push All and Smart Submodule Sync.

Local rules do not change GitHub permissions. If a server rejects a push
under a branch rule, Gitok can show that prior rejection on the same
destination while the problem is open. It does not query GitHub for a
complete list of rules. Branches protected by default for cleanup only
need an explicit rule to show commit and push warnings.

### Workspace snapshots

Open **Workspace snapshots** in the command palette before running an agent
or changing several repositories. Enter a name and choose **Review snapshot**.
Check each repository, branch, HEAD, staged paths, working files, nested
submodule pointers, skipped paths and the total size. Use **Exclude** to
leave out additional files. Only **Save snapshot** stores the reviewed data.
If a repository changes, review it again before saving.

The snapshot records changes relative to HEAD, including separate staged
and working text. It skips unavailable repositories, conflicts, sensitive
or ignored files, links, binary data and files over 512 KiB. Capture is
limited to 256 paths and 8 MiB of file data. A **Partial** label means
some content is missing. Snapshots are unencrypted, stored outside the
workspace and listed for the same set of repository roots.

**Storage limits** applies across all workspaces in the same app channel.
The defaults are 30 days and 64 MiB. Gitok removes expired snapshots on
access or when you apply a shorter retention period. If a save or a lower
quota would exceed the limit, Gitok refuses it. Choose **Delete** and then
**Confirm deletion** to remove one snapshot without changing your files.

Choose **Compare** for a saved snapshot to review each repository. Open
**Staging** and **Working file** separately to see what would be restored.
**Restore this repository** applies all listed changes to one repository.
Other repositories, unrelated files and branch tips stay in place. Return
to the recorded branch and HEAD first. Gitok refuses to overwrite newer
changes to affected paths. A saved submodule pointer can be staged again
when the child checkout still matches. Restore the child's own changes
separately. Restoring a snapshot never switches submodule checkouts.

### Local History

Right-click a file in **Changes → Local History** and choose **Save working
file** to record its current contents on disk. A partially staged file keeps
its separate staged version. Open **Local History** in the command palette
to see saved versions for the current repository, even after a commit.
**Compare** shows the current file on the left and the saved version on the
right. **Restore working file** first saves the file it replaces and leaves
the index alone. Compare again if the file changed after preview. A missing
file can be recreated if its parent directory still exists.

Gitok stores these manual versions as unencrypted text in its settings
folder, outside the working repository. The limit across repositories in
one app channel is 256 versions or 8 MiB. Oldest versions are evicted first.
Entries expire after seven days and are pruned on the next use. To remove a
version earlier, choose **Remove → Confirm removal**.

Only regular UTF-8 text files up to 512 KiB are supported. Gitok skips
symlinks, ignored paths, common credential filenames and files marked
\`gitok-sensitive\` in Git attributes. Review the contents before saving.
A filename check cannot find every secret.

### Ignoring a file

In **Changes**, right-click a changed file and choose **Ignore…**. The
default **Team** rule goes in the repository's root \`.gitignore\`. Stage and
commit that file separately to share it. Choose **Local** for Git's
\`info/exclude\` instead. Preview the selected file, its folder, or an
extension across the repository. Nested rules may override these patterns.

**Unstage & Ignore** removes a new file from staging. **Ignore & Stop
Tracking** keeps the file on disk and stages its deletion from the repository.
The next commit shares that deletion even if the rule is local. Earlier
commits still contain the file. Other tracked files keep their index entries.
Gitok refuses to remove a staged version that differs from both HEAD and
the working file. Preserve that version before trying again.

### Merging branches

In **Branches**, click **Merge** or right-click a branch and choose
**Merge into current branch**. The preview shows the source and target
commits, how many commits differ, which files would change, and potential
conflicts. The preview leaves your working tree and index untouched.
For diverged branches, Git must support `merge-tree --write-tree`.
Local edits and Git settings can still affect the merge.

Choose **Refresh** to recalculate the preview. Gitok checks both branches
again when you confirm. If either has changed, review the new preview and
confirm again. If a branch changes while the merge is queued, Gitok stops
the operation. Reopen **Merge** for a fresh preview.

### Resolving conflicts

If Git stops at a conflict, choose **Resolve…** in the message to open the
first affected file in its repository. Open other files from **Changes**.
Compare both versions, edit the result, and review the diff before marking
each file as resolved.

During a rebase, *ours* is the history being rebuilt and *theirs* is the
commit being applied. Use an external editor for binary files, symlinks,
non-UTF-8 text, and files over 512 KiB.

Once all conflicts are resolved, check the staged changes. Choose
**Continue** for a cherry-pick, revert, or rebase. For a regular merge,
create a commit.

**Abort** can discard conflict resolutions. Back up important edits and
move untracked files to a safe location before aborting.

## Workspaces

Use a named workspace to save a specific set of repositories. While it is
open, **Add Repository…** edits that workspace. **Open folder** returns to
your regular sidebar and adds the selected folders there.

1. Open **Projects → New workspace…** and name the workspace.
2. Click **Add repositories…** and select repository folders. Gitok also
   recognizes folders inside a repository. To find several repositories
   at once, click **Scan folder…** and select the results you want.
3. Choose **Save and open**. To rename the workspace or change its members,
   choose **Edit…** on its row in **Projects**. Removing a repository from
   a workspace leaves its folder and Git history on disk.

A scan stops at each repository root and skips symlinks under the selected
folder. Use **Add repositories…** for independent repositories nested inside
another repository. Submodules open with their parents and appear only once.
Gitok flags missing repositories and keeps the others open.

### Saving a task across repositories

In **Branches → Workspace branches → Branch sets**, enter a task name,
select repositories and choose **Save current branches**. For example, a
login task can use \`feat/login\` in the frontend and \`main\` in the backend.
Select repositories with existing local branches. Gitok stores the names
and paths in local settings for this project or named workspace.

Select a task to compare each current branch with its destination. Opening
a saved session or reviewing a task leaves branches unchanged. Choose
**Activate** to switch, or **Activate ready repositories** to skip blocked
repositories. Resolve missing branches or local conflicts, then choose
**Review unfinished** to retry only those repositories. Gitok never creates
a missing branch during activation. Removing a task leaves Git branches
intact. Renaming a workspace changes which saved tasks are visible.

### Organizing the sidebar

The number next to a repository counts changed paths. A partially staged
file counts once. **↓** shows incoming commits and **↑** shows outgoing
commits based on the latest local data. Hover over a row for its branch,
path, and details. A warning labeled **conflicts** shows how many files
still need attention.

Right-click a repository to choose **Add Repository**, **New Group**, or
**Pin to Favorites**. Enter an existing group name to join it. Drag groups
or repositories to reorder them. Submodules follow their parent. Choose
**Repository Label** to assign a color and icon. Use the magnifying glass
to search by name or filter by status, even in collapsed groups.

To watch a folder, right-click a repository in the destination group and
choose **Watch Folder**. Gitok checks the folder every 30 seconds while
the project is active. When it finds new repositories, click **Review**
and select the ones to add. The scan stops at repository roots so that
submodules stay with their parents. Click **Stop** to end monitoring early.

Open **Repository Dashboard** from the icon above the sidebar or the
Command Palette. The dashboard counts each open repository path once.
Click a name to open it, or use the controls on the left to select several
repositories and review eligible fetch or push targets.

### Repository tabs and windows

Right-click another repository in the sidebar and choose **Open in New Tab**.
Click a tab to return to that repository. Gitok remembers its commit draft,
selected file in **Changes**, and reading position in the diff. If two
repositories share a name, their tabs include the folders that distinguish
them. Hover over a tab for the full path.

Click **×** to close a tab. The repository stays in the sidebar, where you
can monitor running Git operations. The tab bar hides automatically when
only one repository tab remains.

To work in a separate window, right-click a repository and choose
**Open in New Window**. For a different worktree, choose **New Window** in
**Worktrees**. Each window runs its own Gitok process with a separate queue.

### All Changes

With multiple repositories open, choose **All Changes** next to the
repository tabs or in the Command Palette. Group entries by **Project**,
**Repository**, or **Change type**. Select a sidebar group to narrow the
list or **All projects** to see everything. Submodules belong to their
parent's group.

Click a file or press **↑** or **↓** to review its diff. Check the repository,
path, and branch above the diff. Partially staged files have both **Staged**
and **Unstaged** rows. Choose **Stage** or **Unstage** on the relevant row
for the whole file, or **Lines…** for individual lines.

Selecting a file also selects the repository for your commit. Check the
destination above the draft. **Commit** records only the active repository's
staged changes. Drafts for other repositories stay intact. If the branch,
`HEAD`, or index changes before the commit runs, refresh and review the list
again. Click **Changes** to return to one repository.

### Workspace Sessions

Open **Projects → Sessions…** or search for **Workspace Sessions** in the
Command Palette. Name the session, for example *Work*, and choose
**Save session**. Choose **Open** to restore the project or workspace,
repository tab order, panels, history filters, review position, and commit
drafts. **Update** saves the session again and **Delete** removes it.
Both ask for confirmation.

Gitok refreshes repository status without checking out a branch. If the
branch has changed, Gitok shows the current branch name and clears stale
filters. It reopens available commits by hash and skips diffs that no
longer exist. It never reruns operations that were in progress when you
saved the session.

Gitok stores drafts as plain text in `sessions.json` in the local settings
folder. Keep secrets out of commit messages. If your current drafts differ,
choose **Open, keep drafts** to retain them or **Open, replace drafts** to
use the saved copies. A named session changes only when you save it.

### Daily Summary

Open **Daily Summary** from the Command Palette, select repositories, and
click **Create local draft**.

- **Committed today** lists commit titles since local midnight in each
  repository's `HEAD` history, filtered by the active Git author email for
  that repository.
- **Local changes** counts changed files without including names, contents,
  or diffs. A partially staged file appears in both categories and counts
  once toward the total.

Edit the draft and click **Copy Markdown**. If you selected an agent in
**Settings**, remove sensitive repository names, branch names, or commit
titles before clicking **Send to**. The agent receives the edited text and
may use network services. Its response replaces the draft, which you can
continue editing.

## Remotes and pull strategies

Open **Remotes** in the selected repository. Enter a name and URL and
choose **Add remote**. To change a URL, choose **Edit**, check the old and
new addresses, and confirm. Any separately configured push URL stays in
effect.

Click the trash icon to remove a remote. Gitok asks for confirmation before
removing the remote, its tracking references, and upstream associations.
Your local branches, files, and the repository on the server stay intact.

### Choosing a pull strategy

Under **Settings → Git**, the **When pulling** preference applies to
**Pull** and **Sync** across all repositories.

| Strategy | Behavior |
| --- | --- |
| **Follow git** | Uses your Git configuration and defaults to a merge if no strategy is set. |
| **Merge** | Fast-forwards when possible and merges otherwise. |
| **Rebase** | Replays local commits on top of the remote commits. |
| **Fast-forward only** | Stops if the local and remote branches have diverged. |

If **Switch**, **Pull**, or **Sync** detects local files that would be
overwritten, choose **Review changes** to inspect them in their repository.
Gitok opens any available diff in **Changes**. You may need an external
editor to inspect ignored files. Commit or stash your work as needed,
then retry the action.

A pull may fetch updated remote information before it stops. Gitok disables
autostash for **Pull** and **Sync** without changing your Git configuration.
A rebase may require a clean working tree.

### Reviewing incoming and outgoing commits

Click **↓** next to **Pull** to see upstream commits missing from your
local branch. Click **↑** next to **Push** to see local commits missing
from the push destination shown on the button. In **History**, select a
commit and then a file to read the diff. **Show All** clears the filter.

These previews use local history. Check the comparison branch and fetch
time above the list. Gitok uses the active workspace's fetch record or a
`FETCH_HEAD` entry matching the branch, URL, and commit. If you see
**Last fetch unknown**, fetch from the relevant remote. For a fork that
differs from your pull source, run `git fetch <fork-remote>`.

**↑?** means Gitok cannot give a reliable count, for example when the push
and fetch URLs differ. Click it to see what information is missing or
choose a destination in **Remotes**. If your fork already has all your
local commits, Gitok disables **Push** even if your branch is ahead of
the team's repository.

<a name="push-ke-fork-atau-branch-lain"></a>

### Managing Git LFS

In **Settings → Git Tools → Manage tools**, select **git-lfs** to check
its version, installation path and project recommendation. If needed, use
**Install** after reviewing the proposed package command or follow the
[Git LFS installation guide](https://github.com/git-lfs/git-lfs/blob/main/INSTALLING.md).
Then choose **Enable for this repository**. Each submodule has its own choice.

Open **Manage Git LFS** from the palette to see tracking patterns, file
sizes, cache availability and checkout status. Git LFS may record its local
repository format version. Gitok isolates hooks for these commands and does
not configure filters or run `git lfs install`. Keep the usual LFS setup for
normal Git uploads.

- **Review tracking** previews a pattern such as `*.psd`. **Track pattern**
  updates `.gitattributes`. Review and stage the change separately.
- **Review fetch** shows the remote, LFS endpoints and commit. **Fetch objects**
  downloads into the LFS cache without replacing pointer files.

Disabling this integration leaves existing tracking rules, filters, hooks
and local objects in place.

### Analyzing repository size

Open **Settings → Git Tools → Manage tools**, select **git-sizer** and
check its location. Review the installation command before confirming
or follow the [manual instructions](https://github.com/github/git-sizer#getting-started).
Make sure Git and git-sizer are on your PATH. Choose **Enable for this
repository** for each repository you want to inspect.

Open **Repository Health** and choose **Analyze repository size** under
the repository name. The report counts objects reachable from Git refs.
It shows uncompressed blob sizes, history depth, the largest checkout
and locations worth inspecting. A large file can remain in history after
you delete it. Local edits and files that are only staged are excluded.
The totals differ from disk usage because Git compresses objects.

Choose **Cancel analysis** to stop. Gitok stops the scan after two minutes.
Disabling git-sizer leaves the executable installed.

### Checking outgoing workflows locally

In **Settings → Git Tools → Manage tools**, choose **Check actionlint**.
If needed, review the installation command and confirm, or follow the
[manual installation guide](https://github.com/rhysd/actionlint/blob/main/docs/install.md).
Choose **Enable for this repository** separately. Gitok stores this choice in
its own settings. Disabling the integration leaves the program installed.

Open the outgoing commit count (↑) and choose **Check workflows**. Gitok
checks added and modified workflow YAML files from the outgoing commit
since the common ancestor with the last fetched push destination. It uses
committed content, with ShellCheck and Pyflakes disabled. Choose **Open diff**
to review the reported file. The local check does not push, run workflows
or report a GitHub Actions status.

A team can suggest tools in an optional repository-root `gitok.jsonc` file.
For example, `{"schema_version":1,"recommended_tools":["actionlint"]}`
shows a recommendation. Cloning or switching branches cannot install tools,
select their executables or enable them.

### Transferring history offline

Choose **Transfer history offline** in the command palette. Select a local
branch or tag and **Save bundle** to a new file. This includes its reachable
history, including deleted files, so review what you share.

In the destination repository choose **Open bundle**. Check the listed
references and any missing prerequisite commits. If a prerequisite is missing,
import its earlier bundle first, then reopen this one. Select a branch or tag
and check the proposed destination before **Import selected reference**.
Git unpacks the bundle and creates just that branch or tag under `imported/`
with a short object ID suffix. No branch is switched or replaced.

### Pushing to a fork or another branch

1. Open **Remotes**, find the destination remote, and click **Push to…**.
2. Verify the URL, enter the destination branch, and choose **Review push**.
   If the outgoing count is unavailable, choose **Check remote branch**
   to inspect the branch on the server without publishing anything.
3. Choose **Push once** to send the reviewed commits once. To save a
   destination for later, choose **Remember for this branch**. This saves
   Gitok's choice in the repository's local configuration. It leaves the
   pull upstream and command-line push destination unchanged and sends
   no commits. **Restore Git default** clears the choice.

**Publish & track** sets the pull upstream for a new branch after a
successful push. Use **Push once** to publish without setting an upstream.

If one remote pushes to several URLs, create a separate remote with a
single URL first. Gitok also disables quick push for multiple refspecs,
matching mode, and mirror mode. Choose **Review push target** to open
**Remotes**. If the destination is ambiguous, **Sync** stops before pulling.
You can still run **Pull** separately.

If a push fails and the destination has a tracking reference, choose
**Compare last fetch** in the message. Gitok checks the destination settings
again and compares the local tracking reference with the commit you tried
to push. Check the last fetch time before deciding what to do.

**Show details → Choose another remote** opens the remote list. Choose
**Push to…** or add another remote. For GitHub repositories, **Create fork
on GitHub…** opens the fork creation page. You create the fork and select
the new destination yourself.

After a confirmed push, Gitok offers **Open pull request…** when it can
identify distinct GitHub branches in the same repository or a fork with
the same name. Review the source and target before opening your browser.
Check the comparison and submit the pull request on GitHub. Choosing an
issues source in **Remotes** leaves your push destination unchanged.

## Syncing repositories

### Fetch and push across repositories

Use **Fetch** to refresh remote information. In **Fetch all** or **Push all**,
check the list and select a group, **Favorites**, or individual repositories.
Confirm the selection. Gitok processes each repository once, even if it's
also pinned, and pushes submodules before their parents.

Review each result before closing the dialog. If remote or push settings
change while a push is queued, Gitok stops that push. Refresh the status
and review the destination.

### Smart Workspace Sync

Use **Smart Workspace Sync** to coordinate pulls, commits, submodule pointer
updates, and pushes across selected repositories.

1. Run **Fetch** to update local references. Open **Smart Workspace Sync**
   from the Command Palette or the sync folder icon in the workspace sidebar.
2. Select each repository and submodule, including parents that need to
   record new submodule pointers. Choose **Include staged** only where you
   want to commit everything staged in that repository. Click **Preview plan**.
3. Review and approve each phase. A pull can only fast-forward to the commit
   you reviewed. If a branch has diverged or a repository that needs a pull
   has staged changes, handle that pull separately.
4. Check the message and files before approving a commit. Click **Review
   next phase** to refresh Git status before Gitok updates pointers and
   pushes commits, starting with the deepest submodule.

If a step fails, fix the problem and click **Review remaining steps**.
If you're unsure whether a push succeeded, fetch from the destination first.

### Smart Submodule Sync

A submodule pointer is the commit hash a parent repository records for a
submodule. **Smart Submodule Sync** updates these pointers and pushes
commits within one project. Other repositories in the workspace stay
untouched.

Select the parent repository or one of its submodules. Open **Smart
Submodule Sync** from the Command Palette or, in a single project, use
the sync folder icon.

For example, if `app` contains `libs` and `libs` contains `ui`, Gitok pushes
`ui` first. It then records the new `ui` commit in `libs`, pushes `libs`,
and finally updates `app`.

1. Commit file changes in each repository first. Gitok creates commits
   only for submodule pointers. Other staged files stay staged. If a
   pointer is already staged, commit or unstage it first.
2. Check the order, branches, push destinations, and hashes to record.
   Gitok skips uninitialized submodules. If both commits are available,
   choose **Compare** at a pointer update step to review the files.
   This closes the preview without running the sync. Reopen **Smart
   Submodule Sync** to review the latest plan.
3. Choose **Commit pointers and push**, or **Push commits** if all pointers
   are current. This operation never pulls.

If a step fails or a destination changes, Gitok stops and shows each step's
result. Completed commits and pushes remain in effect. Once you've fixed
the problem, choose **Review remaining steps** to refresh the repositories.
Gitok checks the original destination for an interrupted Push. A confirmed
commit drops out of the Push list. If the local tracking branch is stale,
the preview includes a Fetch before the parent records the pointer. When
the result is unknown, the parent waits. Check the connection and try
**Read again**. Review and approve the remaining steps before continuing.

<a name="issues-dan-pull-request-github"></a>

## GitHub issues and pull requests

Gitok uses the GitHub CLI to read data from GitHub.com. Use an account
already signed in through `gh` or run the following command.

```sh
gh auth login --hostname github.com --web
```

Make sure the account can read the repository, issues, pull requests, and
checks you want to view. Gitok does not store tokens. Local Git operations
work without `gh`.

1. In **Remotes**, choose **Use for Issues & PRs** on a GitHub remote. If
   **origin** points to your fork, select **upstream** to follow the main
   repository. Your push destination stays the same.
2. Click **GitHub · Issues & PRs**, or right-click a repository in the
   sidebar and select **Issues** or **Pull Requests**. Check `owner/repo`
   in the title and the account at the bottom. **Refresh** reloads the
   first page.
3. Choose **Load more** for the next 25 entries. Title and number searches
   and personal filters apply to loaded entries. **Details** shows the
   description and conversation. **Diff** shows pull request changes
   without a checkout. Choose **Open on GitHub** to reply, review, or
   merge in your browser.
4. In **Merge Queue**, leave the branch field empty for the default branch
   or enter a target branch, then choose **Show branch**. Gitok distinguishes
   an empty queue from an unavailable one. GitHub supplies queue positions.
   Review approval alone does not add a pull request to the queue.

After switching accounts in the GitHub CLI, click **Refresh**. Gitok clears
old data when the next response identifies a different account. If you're
offline or reach an API rate limit, use **Refresh** to retry later.

## GitLab issues and merge requests

Gitok supports GitLab.com and self-managed GitLab servers. It reads the
host and full project path from the selected fetch URL, including nested
subgroups. For example, `git@code.example.org:team/tools/app.git` and
`https://code.example.org/team/tools/app.git` select the same project.

1. In **Remotes**, select **Use for Issues & MRs** for GitLab.com. For a
   custom host, select **Use as GitLab…**, verify the server and project,
   then confirm **Use for Issues & MRs**. Your push destination stays the same.
2. Sign in to the selected server with [GitLab CLI](https://docs.gitlab.com/cli/auth/login/).
   For example, run `glab auth login --hostname code.example.org --use-keyring`.
   For a custom HTTPS port, see the [installation guide](docs/instalasi.md#gitlab-cli-opsional).
3. Open **GitLab · Issues & MRs** or right-click the repository and choose
   **Issues** or **Merge Requests**. Search loaded entries by title or number.
   Issue `#7` and merge request `!7` have separate discussions.
4. Use **Details** to read comments or **Diff** to inspect a merge request.
   Check review and pipeline status, then choose **Open on GitLab** to reply,
   review or merge in your browser.

## Settings

![Settings panel with General, Git, Git Tools, and Appearance sections](docs/images/settings.png)

In **Settings**, configure automatic fetching, Git, pull behavior, appearance,
and the terminal or editor Gitok opens. For commit drafts and AI agents,
see [Auto Commit](#auto-commit).

Use **Tab** to move between settings. Click a selection or press **Enter**
or **Space** to open its list. Use **↑** and **↓** to highlight an option,
then **Enter** to save. **Esc** or a click outside cancels the change.
Editor and Terminal list installed applications only. If a program is
unavailable, the setting explains why it cannot be selected.

Under **Settings → Git**, select a Git executable you trust. Gitok runs
`--version` before saving the selection. Choose **Use PATH** to let Gitok
find Git on `PATH` again.

### Appearance and controls

Under **Settings → Appearance**, follow the system theme or choose **Light**,
**Dark**, **Paper** (warm light), or **Midnight** (bluish dark). Adjust the
text size and drag the sidebar or file list divider to resize it. Gitok
saves these choices for your next session.

While the project is open, Gitok remembers the active tab, panel widths,
and list scroll positions for each repository. When you return to **Changes**,
Gitok reopens the diff if the file still appears in the same group after
a refresh.

Right-click a repository, branch, commit, or file to open its action menu.
With the keyboard, focus a row or button and press **Shift+F10**. Use the
arrow keys and **Enter** to select an action. Press **Esc** to close the menu.

### Restoring settings

Gitok keeps `settings.json` and one backup, `settings.json.bak`, in the
[settings folder for each release channel](docs/pengembangan.md#dev-dan-production).
If the main file is corrupt, Gitok tells you when it loads the backup.
Review your preferences and save a settings change to restore the main
file. If both files are corrupt, close Gitok and move both files to a safe
location before restarting with the defaults.

## Troubleshooting and recovery

### Checking a failed operation

Open **Repository Health** from the command palette to see issues across
the project. Repositories with unfinished operations or conflicts appear
first. Choose **Review** to open the affected repository. **Check again**
reads local status without retrying an operation or contacting the remote.

Choose **Minimize** to hide an operation message and keep working. While
the project is open, click the exclamation mark next to the repository to
reopen the message. Click it again to cycle through other failures in the
same repository. You can also focus the icon with **Tab** and press
**Enter**. **Auto Fetch** groups repeated reports by repository.

If Git still holds the index lock, you can read diffs, edit drafts, or work
in another repository. Wait for Git to finish, then choose **Check again**
in **Changes**. Gitok leaves `index.lock` in place. Hover over the button
to see the redacted lock path.

When **Commit**, **Push**, **Push All**, or **Fetch All** fails, choose
**Show details** to see the steps and Git output. **Copy details** copies
that text. Gitok redacts common credential patterns, home directories, and
macOS temporary folder identifiers. Review the text before sharing it
because Git hooks can print arbitrary content.

**Check again** refreshes the local repository without retrying the operation.
If you lose the connection during a push, choose **Check remote**. For
**Push All**, return to the original project to check the failed repository.
Gitok looks for the commit on the destination branch you reviewed without
pushing again or resuming the queue.

If the server has yet to respond or local history cannot confirm the result,
Gitok shows **Push status unknown**. Check the destination's history before
deciding whether to push again.

<a name="jika-gitok-berhenti-saat-operasi-berjalan"></a>

### If Gitok quits during an operation

While a queued operation runs in an open project, Gitok saves a temporary
recovery file at `recovery/run-*/pending.json` in the local settings folder.
It contains plain-text commit drafts, repository paths, view state, the
current `HEAD`, and the operation name. Keep secrets out of drafts.
For an active Push, Gitok also records the commit, branch, remote name,
destination branch and a fingerprint of the repository and push address.
The checkpoint omits the raw URL and its credentials. Gitok deletes the
file when the operation finishes.

If Gitok quits unexpectedly, reopen the same project or workspace. Gitok
does this at startup if you enabled reopening the last project. After
refreshing Git status, Gitok restores tabs and drafts that still apply,
preserving any nonempty drafts. It reports interrupted operations and any
changes to the branch or `HEAD`. Gitok uses the recovery file once. Named
sessions stay separate.

For an interrupted Push, choose **Check remote** to look for the commit
on the original branch, including a fork selected with **Push once**.
If Gitok cannot verify the repository or destination, or the server is
offline, the result stays unknown. Check the destination before retrying.

A Git command can finish after Gitok quits. Check **Changes**, **History**,
and the push destination before trying again. Recovery never repeats an
operation or switches branches. To save drafts when no operation is running,
use a [named session](#workspace-sessions).

### Activity and diagnostics

Open **History → Activity** or search for **Activity and Recovery** in the
Command Palette. **This window** shows operations for the active repository
among the last 200 actions in that window. Gitok keeps these records in
memory for up to 24 hours or until the window closes, whichever comes first.

Open **Git Activity Console** from the Command Palette to follow queued
Git actions in the active repository. Each entry shows command names, UTC
time, duration and outcome. **View in Activity** selects the matching record.
The console keeps up to 160 lines or 32 KiB of output per action under the
same retention limits. It streams complete lines from supported Git writes,
including hook messages. Command arguments, standard input and raw Git read
results are omitted. Known credential formats and home directories are
masked. Custom hooks may print other sensitive content.

Type part of an action, command, or visible output to filter the console.
The filter ignores case. Empty the search field to show all actions again.
**Clear** resets the filter and removes all console entries for this repo
in this window, including hidden entries. Running jobs continue streaming
new output. Activity, the reflog and other repositories stay intact.

When operations are available, choose **Preview diagnostics** to inspect a
report for the active repository. The JSON contains only UTC timestamps,
operation types, durations in milliseconds, and results. It excludes branch
names, repository paths, commit contents, Git output, and the reflog.

**Copy JSON** copies the preview to the clipboard. **Save JSON…** writes the
same content to a new file without overwriting an existing one. Gitok sends
no reports to a server. Activity retention limits apply only to the records
in memory. Any copies or files you create are yours to manage.

### Recovering a local commit

**Local reflog** shows up to 150 reference updates that Git still retains.

1. Find the commit from before a reset or amend. For a branch deleted in
   Gitok, also look for the deletion in **This window**.
2. Choose **View** to inspect the commit and file diffs. Choose **Recover**,
   enter a new branch name, and select **Create branch**. Gitok keeps your
   current branch, index, and working files unchanged.
3. For an eligible last local commit, **Review undo** opens a preview.
   Check it before confirming. Undo leaves any pushed commits on the remote.

Reflog entries can expire and Git can prune commit objects. Changes that
Git never recorded may be unrecoverable.

## Platform support

| Platform | Build | Tests | Desktop app |
| --- | --- | --- | --- |
| macOS Apple Silicon | Passed | Passed | In use and tested |
| macOS Intel | Passed | Not run | Untested |
| Windows x64 | Passed | Passed | Window opens in CI. Daily use is untested. |
| Linux x64 | Passed | Passed | Window opens in CI on X11 and Wayland. Release formats include `.tar.gz`, AppImage, `.deb`, `.rpm`, and Flatpak. |

## Documentation

The following guides and project notes are in Indonesian.

- [Development guide](docs/pengembangan.md) covers setup, testing, and troubleshooting.
- [Architecture](docs/arsitektur.md) explains state ownership, queue rules, and how to add operations.
- [Architecture decisions](docs/keputusan.md) explain key design choices.
- [Release process](docs/rilis.md) covers versioning, packaging, and publishing.
- [Changelog](CHANGELOG.md) lists changes by release.
- [Roadmap](NEXT.md) tracks current and planned work.

## License

[Apache-2.0](LICENSE)
