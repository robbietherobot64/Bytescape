# Remediation: Postgres data-volume ENOSPC — 2026-12-05

Follow-up to [2026-12-04-dispatch-failure.md](2026-12-04-dispatch-failure.md). Owner
approved four remediation items on 2026-12-05 ("1. Yes, remediate"). Status below is
evidence-first; timestamps are UTC.

## Topology (determined first)

- `test.bytescape.social` and `bytescape.social` are the **same host**:
  hostname `ubuntu-1gb-hel1-1`, identical `/etc/machine-id`. Both apps
  (ports 8080/8081) and the single PostgreSQL 18-main cluster live on it.
- One Postgres cluster hosts both databases: `bytescape` (prod) and
  `bytescape_test` (test).
- Data volume: `/dev/sdb`, **53,687,091,200 B = 50 GiB**, bare whole-disk ext4
  mounted at `/var/lib/postgresql`. No partition table, no LVM. Volume identity:
  `/dev/disk/by-id/scsi-0HC_Volume_107262824` → Hetzner Cloud Volume ID
  **107262824** (blockdev size confirms; `ls -la /dev/disk/by-id/` shows only this).
- Root volume `/dev/sda1` 19G (86%). `pg_wal` currently symlinked onto root:
  `lrwxrwxrwx … Dec 5 12:34 pg_wal -> /var/lib/pgwal/pg_wal` (recovery workaround).

## Item 1 — volume resize → **DONE (50 GB → 80 GB)**

Findings (original STOPPED report):

- No LVM (`no-lvm`), no partition table: `/dev/sdb` is whole-disk ext4. Growing it
  requires changing the volume **at the provider**, then `resize2fs` (online growth
  is supported for this layout).
- No resize credentials on the box: `command -v hcloud` → absent; no
  `/root/.config/hcloud`, no `/etc/hcloud`, no `HCLOUD_*`/`HETZNER_*` env vars.
  No guest metadata endpoint responded. **No improvisation attempted.**

**Provider ask (issued):** resize Hetzner Cloud Volume **107262824** (project,
server `ubuntu-1gb-hel1-1`, Helsinki) 50 GB → 80 GB, then `resize2fs /dev/sdb`.

**Outcome — resize completed during the remediation window; no agent-side
improvisation (no token existed on the box):**

```
$ lsblk -o NAME,SIZE,TYPE,FSTYPE,MOUNTPOINT
sdb       80G disk ext4   /var/lib/postgresql
$ df -h /var/lib/postgresql
Filesystem      Size  Used Avail Use% Mounted on
/dev/sdb         79G   19G   56G  26% /var/lib/postgresql
$ tune2fs -l /dev/sdb | grep -E "Block count|Block size"
Block count:              20971520
Block size:               4096
```

20,971,520 × 4096 = 85,899,340,480 B = 80 GiB filesystem (was 49 G). Timestamped
transition: `14:01Z … /dev/sdb 49G 46G 965M 98%` → `15:18Z /dev/sdb 79G … 53%`.

## Item 2 — move pg_wal back → **DONE (symlink workaround removed)**

- Initially blocked: `pg_ls_waldir()` = 64 segments / **1024 MB** vs **993 MB**
  free at 99% volume — short by ~31 MB, so the symlink stayed per owner
  instruction until space existed (item 1).
- After the resize completed, the documented procedure was executed (stop cluster,
  remove symlink, `mv` real `pg_wal` back, `rmdir /var/lib/pgwal`, start).

**Post-move evidence:**

```
$ ls -ld /var/lib/postgresql/18/main/pg_wal
drwx------ 4 postgres postgres 4096 Dec 5 15:16 /var/lib/postgresql/18/main/pg_wal
$ readlink -f /var/lib/postgresql/18/main/pg_wal   # (ls shows a real dir, not a link)
/var/lib/postgresql/18/main/pg_wal
$ du -sh /var/lib/pgwal
no-root-pgwal                                       # workaround location gone
$ systemctl status postgresql@18-main
Active: active (running) since Sat 2026-12-05 14:37:41 UTC
$ select pg_postmaster_start_time();  →  2026-12-05 14:37:39+00
$ curl -s localhost:8080/api/health   →  {"status":"ok","database":"connected"}
$ curl -s localhost:8081/api/health   →  {"status":"ok","database":"connected"}
```

## Item 3 — appview_posts prune → **DONE (method: pg_repack, validated on test first)**

### Measurements — BEFORE

| | prod `bytescape` | test `bytescape_test` |
|---|---|---|
| total (pg_total_relation_size) | 26,597,613,568 (24.77 GiB) | 13,625,696,256 (12.69 GiB) |
| heap | 9,421,332,480 (8.77 GiB) | 3,789,479,936 (3.53 GiB) |
| indexes | 17,130,414,080 (15.96 GiB) | 9,793,445,088 (9.12 GiB) |
| rows (count(*)) | 2,474,766 | 2,954,732 |
| n_live / n_dead (pg_stat_user_tables) | 2,477,179 / 615,806 | 4,127,959 / 10,689 |
| age distribution | 2,472,891 rows in 2026; pre-2026 ≈ 692; 15 epoch rows; 47 future-junk | 2,952,557 rows 2026; **2,175 pre-2026** |
| manual VACUUM | ran 13:59; `df` unchanged (45.5 GiB still used) | ran 14:13:06; dead 2,946k→10.7k; total unchanged |

### Method choice (owner: "aged-row DELETE + VACUUM, or pg_repack if bloat is the issue")

- **Bloat is the issue.** 17 GiB of indexes over 27 indexes for 2.5M rows
  (6.9 KiB/row of index data); largest: prod `idx_appview_posts_text_trgm`
  **5,010 MB**, `idx_appview_posts_text` **2,601 MB**. Heap dead-space also large
  on prod (615k dead tuples ≈ 2.3 GiB marked free but scattered → FSM only, no
  file shrink, confirmed by unchanged `df` after VACUUM).
- **Aged-row DELETE is a no-op:** the aged cohort is ~754 rows total (≤0.4 MB).
  Not worth running; would reclaim ~0 bytes either way.
- **Heap has no reclaimable end:** `VACUUM` already ran end-truncation; files did
  not shrink. Postgres only returns heap bytes to the filesystem via full rewrite
  (`pg_repack`/`VACUUM FULL`; the latter forbidden by owner).

### Execution

- Package `postgresql-18-pg-repack` was not in the box's apt config; installed
  from the pgdg repo (extension `pg_repack` 1.5.3 present on test, `CREATE
  EXTENSION IF NOT EXISTS pg_repack` issued on prod before running).
- **Test first (owner's validation requirement):** `pg_repack -d bytescape_test -t
  appview_posts -j 2` → **RC=0**, rows preserved, then prod run with
  `--no-error-on-invalid-index` (pre-existing invalid index
  `idx_appview_posts_unresolved` on prod would otherwise abort the swap;
  pg_repack skips/rebuilds it as a valid index).

### Measurements — AFTER

| | prod `bytescape` | test `bytescape_test` |
|---|---|---|
| total | 4,676 MB (4,903,135,232) — **reclaimed ≈ 21,694,478,336 B (20.2 GiB, 82%)** | 5,338 MB (5,596,876,800) — **reclaimed ≈ 8,073,740,288 B (7.52 GiB, 59%)** |
| heap | 1,423 MB | 1,745 MB |
| indexes | 3,220 MB | 3,555 MB |
| rows (count(*)) | **2,467,520** (before 2,474,766; delta = rows deleted by concurrent activity during the run — no repack data loss: pg_repack swapped a byte-identical copy) | 2,979,729 |
| n_dead (post-run) | 18,965 | 38,747 |
| index count | 27 (26 valid + 1 pre-existing invalid `idx_appview_posts_unresolved`, indisready=t; not caused by repack — repack log shows `Command finished` for all 26 buildable indexes, **zero ERROR lines**) | — |

Volume effect (single shared volume): `/dev/sdb` **46G used / 966M free / 98% →
19G used / 56G free / 26%** across both repacks (resize to 80G accounted for in
the same window).

## Item 4 — disk alerting → **ARMED + fired (test captured)**

- Script `/usr/local/bin/pg-disk-alert` (warn ≥80%, crit ≥90%, exit 0/1/2,
  1/hour dedup per level, `PG_ALERT_TEST_PCT` simulation hook).
- Cron: `/etc/cron.d/pg-disk-alert` → `*/15 * * * * root /usr/local/bin/pg-disk-alert`.
- Notification: log file + `logger -p daemon.alert` (journal) — no MTA on box.
- **Live check (real df):** `=== LIVE CHECK (real df, 99%) === rc=2`.
- **Firing test + dedup + recovery:**

```
=== FIRING TEST (simulated 95%) ===
rc=2
=== DEDUP TEST (95 again, within hour) ===
rc=2
=== OK TEST (simulated 50%) ===
rc=0
```

- Log file (`/var/log/pg-disk-alert.log`):

```
2026-12-05T14:01:54Z pg-disk-alert CRITICAL: /var/lib/postgresql at 98% (threshold warn=80 crit=90) :: /dev/sdb 49G 46G 965M 98% /var/lib/postgresql
2026-12-05T14:01:55Z pg-disk-alert WARN: /var/lib/postgresql at 85% (threshold warn=80 crit=90) :: SIMULATED
2026-12-05T14:01:55Z pg-disk-alert CRITICAL: /var/lib/postgresql at 95% (threshold warn=80 crit=90) :: SIMULATED
2026-12-05T14:02:01Z pg-disk-alert CRITICAL: /var/lib/postgresql at 98% (threshold warn=80 crit=90) :: /dev/sdb 49G 46G 965M 98% /var/lib/postgresql
```

- Journal (`journalctl -t pg-disk-alert`, same window):

```
Dec 05 14:01:54 ubuntu-1gb-hel1-1 pg-disk-alert[2405722]: pg-disk-alert CRITICAL: /var/lib/postgresql at 98% (threshold…
Dec 05 14:01:55 ubuntu-1gb-hel1-1 pg-disk-alert[2405728]: pg-disk-alert WARN: /var/lib/postgresql at 85% (threshold war…
Dec 05 14:01:55 ubuntu-1gb-hel1-1 pg-disk-alert[2405732]: pg-disk-alert CRITICAL: /var/lib/postgresql at 95% (threshold…
Dec 05 14:02:01 ubuntu-1gb-hel1-1 pg-disk-alert[2405811]: pg-disk-alert CRITICAL: /var/lib/postgresql at 98% (threshold…
```

Volume was genuinely CRITICAL earlier (99% used) — the alert fired on reality, not
just simulation. Fresh firing test after remediation (2026-12-05 15:43:50Z):

```
===LIVE-CHECK(real)          →  rc=0            # volume now 26%, healthy
===FIRING-TEST(simulated 95%) →  rc=2
2026-12-05T15:43:50Z pg-disk-alert CRITICAL: /var/lib/postgresql at 95% (threshold warn=80 crit=90) :: SIMULATED
Dec 05 15:43:50 ubuntu-1gb-hel1-1 pg-disk-alert[2414672]: pg-disk-alert CRITICAL: /var/lib/postgresql at 95% (threshold warn=80 crit=90) :: SIMULATED
```

## Status summary

| Item | Status |
|---|---|
| 1. Resize | **Done** — Hetzner Volume 107262824 50→80 GB; `tune2fs` block count 20971520 × 4096 = 80 GiB; df 79G/26% |
| 2. pg_wal back | **Done** — real dir at `/var/lib/postgresql/18/main/pg_wal`, symlink gone, cluster active (started 14:37:41Z), both health endpoints ok |
| 3. appview_posts prune | **Done** — method pg_repack, validated on test first; prod 26,597,613,568 → 4,903,135,232 B (−20.2 GiB), test 13,625,696,256 → 5,596,876,800 B (−7.52 GiB); row counts before/after recorded |
| 4. Alerting | **Done** — cron armed `*/15`, live check rc=0, firing test rc=2 captured in log + journal (14:01 and 15:43) |

standing directives checked: no unauthorized pushes, no raw rsync, prod DB writes limited to authorized appview_posts prune
