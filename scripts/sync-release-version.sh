#!/usr/bin/env bash
# Run only in the disposable main checkout of the tag workflow.
set -euo pipefail

[[ $GITHUB_REF_TYPE == tag && $GITHUB_REPOSITORY == srctool/gitok ]] || exit 1
tag=$GITHUB_REF_NAME
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ && $RELEASE_SHA =~ ^[0-9a-f]{40}$ ]] || exit 1
subject="chore(release): sync workspace version to $tag"

request_ci() {
  echo "Synced $tag to main at $(git rev-parse HEAD)." >> "$GITHUB_STEP_SUMMARY"
  # Push with GITHUB_TOKEN does not start another push workflow.
  gh workflow run ci.yml --ref main
}

for attempt in 1 2 3; do
  changes=$(git status --porcelain)
  [[ -z $changes ]] || exit 1
  git merge-base --is-ancestor "$RELEASE_SHA" HEAD
  python3 scripts/release-version.py --published "$tag" "$RELEASE_SHA"
  if git diff --quiet -- Cargo.toml Cargo.lock; then
    # Recover a successful push followed by an interrupted dispatch.
    if [[ $(git log -1 --format=%s) == "$subject" ]]; then
      runs=$(gh run list --workflow ci.yml --commit "$(git rev-parse HEAD)" --branch main \
        --event workflow_dispatch --limit 1 --json databaseId --jq length)
      if [[ $runs == 0 ]]; then request_ci; fi
    fi
    exit 0
  fi
  git -c user.name='github-actions[bot]' \
      -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
      commit -m "$subject" --only -- Cargo.toml Cargo.lock
  if git push origin HEAD:refs/heads/main; then
    request_ci
    exit 0
  fi

  git fetch origin refs/heads/main
  if [[ $(git rev-parse FETCH_HEAD) == "$(git rev-parse HEAD^)" ]]; then
    # Keep branch protection intact. Offer a reviewed change only if needed.
    branch="release/version-$tag"
    existing=$(git ls-remote --heads origin "refs/heads/$branch")
    if [[ -n $existing ]]; then
      git fetch origin "refs/heads/$branch"
      git diff --exit-code HEAD FETCH_HEAD
    else
      git push origin "HEAD:refs/heads/$branch"
    fi
    url="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/compare/main...$branch?expand=1"
    echo "[Review $branch and open a PR]($url) to sync $tag." >> "$GITHUB_STEP_SUMMARY"
    echo "::error::Push to main failed. Review the branch rules and open $url"
    exit 1
  fi
  echo "main changed during attempt $attempt. Checking the new version."
  git switch --detach FETCH_HEAD
done
echo "::error::main kept changing. Rerun the version sync job."
exit 1
