#!/usr/bin/env bash
# test-deploy-union.sh — cumulative test-lane build helpers (issue #93).
#
# The test server holds ONE build at a time. Deploying a single issue's fix
# branch head overwrote every other issue's already-deployed fix ("completed
# issues knock out other issue fixes"). The test lane therefore ships a
# CUMULATIVE build: the merge baseline, plus every open issue's fix head
# plus every CLOSED issue that previously reached a lane (status/deployed or
# status/fixed — "once live, stays live"; owner 2026-12-09: previous test
# deploys must not knock previously deployed fixes off test), oldest branch
# first, plus this issue's fix sha — merged in the deploy worktree.
#
# Subcommands (stdout is data; diagnostics go to stderr):
#   baseline <repo>                          merge baseline sha:
#                                             rewrite/v2 head, else main, else fail
#   union <repo> <repo-slug> <skip-n> <sha>  space-joined fix heads of OPEN
#                                             issues + CLOSED issues labeled
#                                             status/deployed or status/fixed
#                                             (oldest branch first),
#                                             excluding skip-n@sha (the issue
#                                             currently deploying; its head is
#                                             merged separately as the issue sha)
#   merge <worktree> <base> <union> <issue-sha>
#                                             merge base, then union oldest-
#                                             first, then the issue sha, into
#                                             the detached deploy worktree
#                                             (HEAD moves to the cumulative
#                                             commit; caller reads rev-parse
#                                             HEAD). base and the issue sha
#                                             are MANDATORY; union members
#                                             are OPTIONAL: each is probed
#                                             with `git merge-tree --write-tree
#                                             HEAD <member>` first, and a
#                                             member that conflicts (stale fix
#                                             head vs the cumulative tree) is
#                                             SKIPPED, not parked — one stale
#                                             fix head must not block every
#                                             other fix from reaching the test
#                                             lane. rc 0 = cumulative tree
#                                             built; space-joined shas of the
#                                             SKIPPED union members printed on
#                                             stdout (possibly empty; caller
#                                             lists them as not-live). rc 1 =
#                                             MANDATORY-member merge conflict;
#                                             conflict file names printed on
#                                             stdout (caller parks with exit
#                                             7 + an on-issue comment). rc 2 =
#                                             non-conflict failure; error text
#                                             printed on stdout (caller exits
#                                             1, retry).
set -euo pipefail

cmd="${1:?usage: test-deploy-union.sh baseline|union|merge ...}"

case "$cmd" in
baseline)
  repo="${2:?repo}"
  # Issue fix branches fork from rewrite/v2; main is the fallback when the
  # lane branch is absent. Fail loudly (empty stdout, rc 1) otherwise — the
  # caller parks rather than deploying an undefined tree.
  for r in refs/heads/rewrite/v2 refs/heads/main; do
    if out="$(git -C "$repo" rev-parse --verify --quiet "$r^{commit}" 2>/dev/null)"; then
      [ -n "$out" ] || continue
      printf '%s\n' "$out"
      exit 0
    fi
  done
  exit 1
  ;;

union)
  repo="${2:?repo}"
  slug="${3:?repo slug}"
  skip_n="${4:-}"
  skip_sha="${5:-}"
  [ -n "$skip_sha" ] || { echo "test-deploy-union: missing issue sha" >&2; exit 1; }

  # Membership (owner 2026-12-09): OPEN issues, plus CLOSED issues that
  # previously reached a lane (status/deployed / status/fixed) — their fix
  # heads must STAY live on the cumulative build. Never-deployed closed
  # issues (status/triage, declined) stay excluded. PRs excluded; harmless
  # either way since fix/gh-N-* only exists for pipeline issues. gh failure
  # -> empty list -> caller decides.
  keep_nums="$(gh api "repos/$slug/issues?state=all&per_page=100" --paginate \
    --jq '.[] | select(has("pull_request") | not)
      | select(.state == "open"
        or any(.labels[].name; . == "status/deployed" or . == "status/fixed"))
      | .number' 2>/dev/null || true)"
  keep_nums="${keep_nums//$'\n'/ }"

  # Newest committer date per issue number (first hit wins: refs are listed
  # newest-first via --sort=-creatordate).
  declare -A newest=()
  while read -r ref ctime obj; do
    [ -n "${ref:-}" ] || continue
    rest="${ref#fix/gh-}"
    inum="${rest%%-*}"
    case "$inum" in '' | *[!0-9]*) continue ;; esac
    inum=$((10#$inum))
    case " $keep_nums " in
      *" $inum "*) : ;;
      *) continue ;;
    esac
    if [ "$inum" = "$skip_n" ] && [ "$obj" = "$skip_sha" ]; then
      continue
    fi
    [ -n "${newest[$inum]:-}" ] && continue
    newest[$inum]="$ctime $obj"
  done < <(git -C "$repo" for-each-ref --sort=-creatordate \
    --format='%(refname:strip=2) %(creatordate:unix) %(objectname)' \
    'refs/heads/fix/gh-*')

  # Oldest branch first (deterministic merge order; disjoint fix trees mean
  # order rarely matters, but determinism beats luck).
  for inum in "${!newest[@]}"; do printf '%s\n' "${newest[$inum]}"; done \
    | sort -n \
    | awk '{printf "%s%s", (NR > 1 ? " " : ""), $2}'
  exit 0
  ;;

merge)
  wt="${2:?worktree}"
  base="${3:?base sha}"
  union="${4:-}"
  sha="${5:?issue sha}"

  # Mandatory member (baseline / this issue's own sha): conflict = park —
  # print the conflict file list on stdout and exit 1 (caller exits 7).
  mand_merge() {
    local m="$1" err files
    if err="$(git -C "$wt" -c user.name=bytescape-test-deploy \
        -c user.email=test-deploy@bytescape.local \
        merge --no-edit --allow-unrelated-histories "$m" 2>&1)"; then
      return 0
    fi
    if git -C "$wt" rev-parse -q --verify MERGE_HEAD >/dev/null 2>&1; then
      files="$(git -C "$wt" diff --name-only --diff-filter=U | tr '\n' ' ')"
      files="${files% }"
      printf '%s\n' "${files:-unknown files}"
      git -C "$wt" merge --abort >/dev/null 2>&1 \
        || git -C "$wt" merge --quit >/dev/null 2>&1 || true
      exit 1
    fi
    printf '%s\n' "$err"
    exit 2
  }

  mand_merge "$base"

  # Optional union members (overlap-tolerant, issue #93 follow-up): probe
  # each against the CURRENT cumulative tree first. Probe conflict (rc 1) ->
  # skip the member and record it as not-live on stdout; probe infrastructure
  # error (rc > 1) -> abort (rc 2). Probe passes -> real merge; if the real
  # merge unexpectedly conflicts anyway, skip defensively (shouldn't happen);
  # a real-merge failure without MERGE_HEAD (non-conflict) -> rc 2.
  skipped=""
  for u in $union; do
    [ -n "$u" ] || continue
    mt_rc=0
    probe="$(git -C "$wt" merge-tree --write-tree HEAD "$u" 2>&1)" || mt_rc=$?
    case "$mt_rc" in
      1)
        skipped="${skipped:+$skipped }$u"
        continue
        ;;
      0) : ;;
      *)
        printf 'test-deploy-union: merge-tree probe failed for %s (rc=%s): %s\n' \
          "$u" "$mt_rc" "$probe"
        exit 2
        ;;
    esac
    if err="$(git -C "$wt" -c user.name=bytescape-test-deploy \
        -c user.email=test-deploy@bytescape.local \
        merge --no-edit --allow-unrelated-histories "$u" 2>&1)"; then
      continue
    fi
    if git -C "$wt" rev-parse -q --verify MERGE_HEAD >/dev/null 2>&1; then
      # Probe/merge disagreement (defensive): drop the member, keep going.
      git -C "$wt" merge --abort >/dev/null 2>&1 \
        || git -C "$wt" merge --quit >/dev/null 2>&1 || true
      skipped="${skipped:+$skipped }$u"
      continue
    fi
    printf '%s\n' "$err"
    exit 2
  done

  mand_merge "$sha"

  printf '%s\n' "$skipped"
  exit 0
  ;;

*)
  echo "test-deploy-union: unknown subcommand '$cmd'" >&2
  exit 2
  ;;
esac
