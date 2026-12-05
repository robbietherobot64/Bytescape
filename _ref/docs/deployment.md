# Deployment & CI/CD Guide

## Repository

- **GitLab (source of truth):** https://gitlab.com/freeyourfeed/bytescape.git
- **GitHub (mirror):** https://github.com/robbietherobot64/Bytescape.git
- **Main branch:** `main` — all sprint branches merge into main
- **Sprint branches:** `sprint/<N>-<name>` — created from main, merged back when done

## CI/CD Pipeline

Defined in `.gitlab-ci.yml`. Three stages:

1. **check** (runs on MRs + main pushes)
   - `backend-check`: `cargo check --release` + clippy
   - `frontend-check`: `tsc --noEmit` + `vite build`
2. **deploy** (manual trigger on main)
   - SSH to production server, runs `/opt/deploy.sh`

### Required GitLab CI/CD Variables

Set these in **Settings → CI/CD → Variables**:

| Variable | Value | Description |
|----------|-------|-------------|
| `DEPLOY_SERVER` | `[REDACTED — use bytescape.social]` | Production server host |
| `DEPLOY_SSH_KEY` | (base64-encoded private key) | SSH key for server access |

To generate the base64-encoded key:
```bash
base64 -w0 /root/.ssh/gitlab_deploy
```

## Production Server

- **Host:** bytescape.social (Hetzner Cloud)
- **Repo location:** `/opt/Bytescape-repo` (git clone, tracks `main`)
- **Deployed backend:** `/opt/Bytescape/bytescape-server/` (binary + migrations + .env)
- **Deployed frontend:** `/var/www/bytescape/` (static files served by nginx)
- **Deploy script:** `/opt/deploy.sh`
- **systemd service:** `bytescape.service`

## Deploy Process

### Option 1: GitLab CI (recommended)

1. Merge code to `main` and push to GitLab
2. Go to **GitLab → CI/CD → Pipelines**
3. Find the pipeline for the `main` commit
4. Click **Play** on the `deploy-production` job
5. Watch the logs for `=== Deploy SUCCESS ===`

### Option 2: Manual deploy via SSH

```bash
ssh root@bytescape.social
/opt/deploy.sh
```

### Option 3: Local deploy via rsync (legacy, avoid)

This was the old method — rsync from local machine. Replaced by git-based deploy.

## What deploy.sh Does

1. `git pull origin main` — fetch latest code
2. Preserve `.env` file (not in git)
3. `cargo build --release` — build backend on server
4. Copy binary + migrations to deployment directory
5. `npm ci && npm run build` — build frontend
6. `rsync` frontend dist to nginx directory
7. `systemctl restart bytescape` — restart the service

## Deploy Key

The production server has an SSH deploy key at `/root/.ssh/gitlab_deploy` 
registered as a Deploy Key in the GitLab repo (with write access).

## Rules

1. **Never commit `.env`** — it contains secrets and is gitignored
2. **Never deploy from a branch other than `main`** — sprint branches must be merged first
3. **Commit frequently** — after each verified fix, commit with a descriptive message
4. **Test before deploy** — run `cargo build --release` and `npm run build` locally before pushing
5. **The `.kanban/` directory is gitignored** — kanban data is not in git
6. **Migration files** — always create new migration files, never edit existing ones