#!/usr/bin/env bash
# test-deploy-union.sh — cumulative test-lane build helpers (issue #93).
#
# The test server holds ONE build at a time. Deploying a single issue's fix
# branch head overwrote every other issue's already-deployed fix ("completed
# issues knock out other issue fixes"). The test lane therefore ships a
# CUMULATIVE build: the merge baseline, plus every open issue's fix head
# (oldest first), plus this issue's fix sha — merged in the deploy worktree.
#
# Subcommands (stdout is data; diagnostics go to stderr):
#   baseline <repo>                          merge baseline sha:
#                                             rewrite/v2 head, else main, else fail
#   union <repo> <repo-slug> <skip-n> <sha>  space-joined fix heads of OPEN
#                                             issues (oldest branch first),
#                                             excluding skip-n@sha (the issue
#                                             currently deploying; its head is
#                                             merged separately as the issue sha)
#   merge <worktree> <base> <union> <issue-sha>
#                                             merge base, then union oldest-
#                                             first, then the issue sha, into
#                                             the detached deploy worktree
#                                             (HEAD moves to the cumulative
#                                             commit; caller reads rev-parse
#                                             HEAD). rc 0 = cumulative tree
#                                             built. rc 1 = merge conflict;
#                                             conflict file names printed on
#                                             stdout (caller parks with exit
#                                             7 + an on-issue comment). rc 2 =
#                                             non-conflict failure; stderr text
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

  # Open issues (PRs excluded; harmless either way since fix/gh-N-* only
  # exists for pipeline issues). gh failure -> empty list -> caller decides.
  open_nums="$(gh api "repos/$slug/issues?state=open&per_page=100" --paginate \
    --jq '.[] | select(has("pull_request") | not) | .number' 2>/dev/null || true)"
  open_nums="${open_nums//$'\n'/ }"

  # Newest committer date per issue number (first hit wins: refs are listed
  # newest-first via --sort=-creatordate).
  declare -A newest=()
  while read -r ref ctime obj; do
    [ -n "${ref:-}" ] || continue
    rest="${ref#fix/gh-}"
    inum="${rest%%-*}"
    case "$inum" in '' | *[!0-9]*) continue ;; esac
    inum=$((10#$inum))
    case " $open_nums " in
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
  for m in "$base" $union "$sha"; do
    [ -n "$m" ] || continue
    if err="$(git -C "$wt" -c user.name=bytescape-test-deploy \
        -c user.email=test-deploy@bytescape.local \
        merge --no-edit --allow-unrelated-histories "$m" 2>&1)"; then
      continue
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
  done
  exit 0
  ;;

*)
  echo "test-deploy-union: unknown subcommand '$cmd'" >&2
  exit 2
  ;;
esac
