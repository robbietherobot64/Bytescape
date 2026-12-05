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

## Item 1 — volume resize → **STOPPED, provider-side action required**

Findings:

- No LVM (`no-lvm`), no partition table: `/dev/sdb` is whole-disk ext4. Growing it
  requires changing the volume **at the provider**, then `resize2fs` (online growth
  is supported for this layout).
- No resize credentials on the box: `command -v hcloud` → absent; no
  `/root/.config/hcloud`, no `/etc/hcloud`, no `HCLOUD_*`/`HETZNER_*` env vars.
  No guest metadata endpoint responded. **No improvisation attempted.**

**Exact provider ask:** resize Hetzner Cloud Volume **107262824** (project, server
`ubuntu-1gb-hel1-1`, Helsinki) from **50 GB → 80 GB** in the Hetzner Cloud console
(*Volumes → 107262824 → Resize*) or API
(`PUT /volumes/107262824/resize?size=80` with an owner token).
Rationale for 80 GB: current use 45.5 GiB + pg_repack headroom ≈ 13–17 GiB (item 3)
+ pg_wal move-back 1.1 GiB (item 2) + margin. After the resize completes, the guest
side is one command: `resize2fs /dev/sdb` (no unmount needed).

## Item 2 — move pg_wal back → **workaround left in place (not yet possible)**

- `pg_ls_waldir()`: 64 segments, **1024 MB** (normal steady-state WAL set for
  `wal_size=1GB`).
- Free space on the data volume at report time:
  `/dev/sdb 52521566208 48827273216 993161216 99% /var/lib/postgresql` →
  **993 MB available < 1024 MB needed**. Short by ~31 MB+ margin.
- Therefore the symlink workaround stays per owner instruction
  ("If moving back is unsafe or not yet possible, leave the workaround in place
  and report why"). Cluster is healthy with it (see verification below).

**Procedure once space exists (after resize and/or prune):**

```sh
systemctl stop postgresql@18-main
rm /var/lib/postgresql/18/main/pg_wal          # remove symlink only
mv /var/lib/pgwal/pg_wal /var/lib/postgresql/18/main/pg_wal
rmdir /var/lib/pgwal
chown postgres:postgres /var/lib/postgresql/18/main/pg_wal
systemctl start postgresql@18-main && pg_isready
```

Post-move verification captured now (pre-move baseline): `pg_isready` →
`localhost:5432 - accepting connections`; `select pg_is_in_recovery()` → `f`,
current LSN `CED/C351B808`; health `{"status":"ok","database":"connected"}` on
both `localhost:8081/api/health` and `localhost:8080/api/health`.

## Item 3 — appview_posts prune → **measured on both DBs; execution BLOCKED (reporting ask)**

### Measurements (exact bytes, post-run)

| | prod `bytescape` | test `bytescape_test` |
|---|---|---|
| total (pg_total_relation_size) | 26,596,229,120 (24.8 GiB) | 13,623,648,256 (12.7 GiB) |
| heap | 9,421,332,480 (8.77 GiB) | 3,789,479,936 (3.53 GiB) |
| indexes (27) | 17,129,029,632 (15.95 GiB) | 9,791,397,888 (9.12 GiB) |
| rows (count(*)) | 2,476,590 | 2,954,732 |
| n_live / n_dead (pg_stat_user_tables) | 2,477,179 / 615,806 | 4,127,959 / 10,689 |
| age distribution | 2,472,891 rows in 2026; pre-2026 ≈ 692; 15 epoch rows; 47 future-junk | 2,952,557 rows 2026; **2,175 pre-2026** |
| manual VACUUM 2026-12-05 13:59 | ran; `df` unchanged (45.5 GiB still used) | ran 14:13:06; dead 2,946k→10.7k; total unchanged |

### Method choice (owner: "aged-row DELETE + VACUUM, or pg_repack if bloat is the issue")

- **Bloat is the issue.** 17 GiB of indexes over 29… 27 indexes for 2.5M rows
  (6.9 KiB/row of index data); largest: prod `idx_appview_posts_text_trgm`
  **5,010 MB**, `idx_appview_posts_text` **2,601 MB**. Heap dead-space also large
  on prod (615k dead tuples ≈ 2.3 GiB marked free but scattered → FSM only, no
  file shrink, confirmed by unchanged `df` after VACUUM).
- **Aged-row DELETE is a no-op:** the aged cohort is ~754 rows total (≤0.4 MB).
  Not worth running; would reclaim ~0 bytes either way.
- **Heap has no reclaimable end:** `VACUUM` already ran end-truncation; files did
  not shrink. Postgres only returns heap bytes to the filesystem via full rewrite
  (`pg_repack`/`VACUUM FULL`; the latter forbidden by owner).

### BLOCKER — pg_repack validation on test cannot run (ENOSPC headroom)

- pg_repack needs ≈ compact table size (heap 3.5 GiB + indexes ≈ 9 GiB, up to
  ~12.7 GiB worst case) of free space on the **shared** filesystem to build the
  replacement table. Free: **993 MB**. Starting it at 99% full risks ENOSPC
  mid-operation on the volume that just caused the incident → **not attempted**.
- Package availability: `postgresql-18-pg-repack` is **not resolvable** in the
  box's apt configuration (Ubuntu resolute main/universe via mirror.hetzner.com;
  `apt-cache search pg-repack` empty; `apt-get install -s` → `E: Unable to locate
  package postgresql-18-pg-repack`). `pgstattuple.so` exists
  (`postgresql-18-contrib` present), so the contrib repo is there; pg_repack needs
  either a PPA (pgdg) or a package-availability decision — part of the ask below.
- Result: **no rows deleted or modified on prod** (SELECT-only restored outside
  measurement), method selected = pg_repack, validation on test = **blocked on
  the same root cause as items 1/2 (provider resize)**.

**Owner decision needed:** approve (a) volume resize (item 1 ask), then (b)
pg_repack install source (pgdg PPA or distro package) + run `pg_repack` on test
first, then prod, during low traffic. Reclaimed bytes = measured bloat; exact
savings reported after the run.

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

Volume is genuinely CRITICAL (99% used) — the alert is firing on reality, not just
simulation; that is correct behavior pending the resize.

## Status summary

| Item | Status |
|---|---|
| 1. Resize | **STOPPED** — provider ask: Hetzner Volume 107262824 → 80 GB, then `resize2fs /dev/sdb` |
| 2. pg_wal back | **Deferred** — 993 MB free < 1024 MB needed; symlink stays; procedure documented |
| 3. appview_posts prune | **Measured, method selected (pg_repack), execution blocked** — no data modified; needs item-1 space + package source decision |
| 4. Alerting | **Done** — cron armed, live + simulated firing captured (log + journal) |

standing directives checked: no unauthorized pushes, no raw rsync, prod DB writes limited to authorized appview_posts prune
