#!/usr/bin/env bash
# Share the native checks between a local macOS build and downloaded binaries.
set -eo pipefail
app=${2:?expected Gitok executable}
flows="$(dirname "$app")/flows"
case "${1:-}" in
  desktop)
    GITOK_CHECK_PREREQUISITES=desktop "$flows" run "$app"
    "$app" --check-window .
    GITOK_CHECK_PREREQUISITES=1 "$flows" run "$app"
    "$flows" run "$app"
    ;;
  scenarios)
    display=()
    if [[ ${RUNNER_OS:?} == Linux ]]; then
      display=(env -u WAYLAND_DISPLAY xvfb-run --auto-servernum)
    fi
    scenarios=(
      CHECK_RECOVERY CHECK_SYNC_RECEIPTS CHECK_HEALTH CHECK_COMMIT_RECOVERY
      CHECK_UPSTREAM MEASURE_PATH CHECK_WORKSPACE_BRANCH CHECK_PROTECTION
      CHECK_COMBOBOX CHECK_LOCAL_HISTORY CHECK_SNAPSHOTS CHECK_WORKSPACE_SEARCH
      CHECK_DEPENDENCY_GRAPH CHECK_WORKSPACE_PULLS CHECK_CONSOLE CHECK_PROFILES
      CHECK_PATCH CHECK_RANGE_DIFF CHECK_ARCHIVE CHECK_BUNDLE
      CHECK_WORKFLOWS CHECK_LFS CHECK_BISECT CHECK_RELEASE
      CHECK_WORKSPACE_RELEASE CHECK_IGNORE
    )
    for scenario in "${scenarios[@]}"; do
      echo "::group::$scenario"
      "${display[@]}" env "GITOK_$scenario=1" "$flows" run "$app"
      echo "::endgroup::"
    done
    ;;
  *) echo "Expected desktop or scenarios" >&2; exit 2 ;;
esac
