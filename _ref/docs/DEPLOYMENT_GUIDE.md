# 🚀 Bytescape Production Deployment Guide

**What this is:** Step-by-step walkthrough for deploying Bytescape from your local machine to a live server at `https://bytescape.social`.

**Time estimate:** 2-3 hours of your time (plus 5-15 minutes of DNS propagation).

**What you'll need:**
- A credit card (for VPS, ~$83/year paid upfront)
- Your domain name (`bytescape.social` — already on Namecheap ✅)
- A computer with SSH access (your current machine)

---

## Part 1: What We're Building

```
Visitor → https://bytescape.social → [Namecheap VPS] → [Caddy reverse proxy]
                                                  ↓
                                        ┌────────┴────────┐
                                        │                 │
                                     [Frontend]        [Backend]
                                    (React UI)       (Rust + Postgres
                                                      in Docker)
```

---

## Part 2: VPS Provider

**Provider:** Namecheap VPS — Pulsar plan
**Price:** $82.56/year (~$6.88/month)
**Specs:** 2 vCPU, 2GB RAM, 40GB SSD, 1TB bandwidth
**OS:** Ubuntu 24.04 (you select this during setup)
**Type:** User-Responsible (full root access — perfect for Docker)

**Why this works:** Same server specs as Hetzner, but integrated with your existing Namecheap domain. One dashboard, unified billing.

---

## Part 3: Docker vs Bare-Metal (In Plain English)

**Bare-metal** = Install Rust, Node, Postgres directly on the server. Like installing apps on your home computer.

**Docker** = Package everything into "containers" — self-contained boxes with everything they need. Like shipping a prefab house instead of building on-site.

**Why Docker wins:**
- Works exactly the same on your laptop and the server → "It works on my machine" disappears
- Easy backups: `docker-compose down; docker-compose up` and you're back
- Postgres, Redis, etc. all run in one command
- Easy to update: just rebuild the container and restart
- Can move to a different server in 10 minutes

**The only downside:** Slightly more complex to learn initially. But for deployment, it's actually easier once set up.

**Verdict:** Use Docker. It's what everyone uses now, and this guide assumes Docker.

---

## Part 4: Step-by-Step Deployment

### Step 1: Buy Namecheap VPS (10 minutes)

1. Log into your Namecheap account
2. Go to **Hosting** → **VPS Hosting**
3. Select the **Pulsar** plan (2 vCPU, 2GB RAM, 40GB SSD, 1TB bandwidth)
4. Choose:
   - **OS:** Ubuntu 24.04 LTS
   - **Management:** User-Responsible (this gives you full root access)
   - **Billing:** Annual ($82.56/year)
5. Complete checkout
6. Namecheap will send you an email with:
   - **Server IP address** (IPv4, looks like `123.45.67.89`)
   - **Root password** (or instructions to set one via their panel)
   - **Control panel login** (to manage/reboot the server)

**Write down the IPv4 address and root password.**

### Step 2: Point Domain to Server (2 minutes — already on Namecheap!)

Since your domain is already on Namecheap, this is easy:

1. In your Namecheap account, go to **Domain List**
2. Click **Manage** next to `bytescape.social`
3. Go to the **Advanced DNS** tab
4. Find **Host Records** section
5. Edit the **A Record** (or add one if it doesn't exist):
   - Type: A Record
   - Host: `@` (this means the root domain)
   - Value: Your server's IPv4 address
   - TTL: Automatic (or 5 minutes)
6. Optional: Add a **CNAME Record**:
   - Type: CNAME Record
   - Host: `www`
   - Value: `bytescape.social`
7. Click **Save All Changes**

DNS propagation: 5 minutes to 2 hours.

### Step 3: Connect to Your Server

Namecheap gives you a root password. Open a terminal on your local machine:

```bash
ssh root@YOUR_SERVER_IP
# Replace YOUR_SERVER_IP with the actual IP from Step 1
# Enter the root password when prompted
```

**First time only:** You'll see a warning about "host authenticity" — type `yes` and press Enter.

You'll see a prompt like `root@bytescape-prod:~#`. You're in.

**Security tip (optional but recommended):** After you're in, add an SSH key so you don't need to type the password every time:
```bash
# On your local machine, run this ONCE:
ssh-copy-id root@YOUR_SERVER_IP
# Then you can log in without typing a password
```

### Step 4: Install Docker + Docker Compose (5 minutes)

On the server, run these ONE AT A TIME:

```bash
# Update the system
apt update && apt upgrade -y

# Install Docker
apt install -y docker.io docker-compose-plugin

# Start Docker and make it run automatically
systemctl enable --now docker

# Test Docker
docker run hello-world
# Should say "Hello from Docker!"
```

### Step 5: Prepare Your App for Shipping (10 minutes)

On your local machine (not the server), you need to build a "production" version of your frontend:

```bash
cd ~/Bytescape/bytescape-frontend
npm run build
```

This creates a `dist/` folder with static files. Leave it there for now.

### Step 6: Upload Your Code to the Server (5 minutes)

On your local machine:

```bash
cd ~/Bytescape

# Send the backend code
rsync -avz --exclude=target bytescape-server/ root@YOUR_SERVER_IP:/root/bytescape-server/

# Send the built frontend
rsync -avz bytescape-frontend/dist/ root@YOUR_SERVER_IP:/root/bytescape-frontend/dist/

# Send migrations and docker files
rsync -avz bytescape-server/migrations root@YOUR_SERVER_IP:/root/bytescape-server/migrations
```

### Step 7: Create Docker Compose File (10 minutes)

On the server, create the deployment configuration:

```bash
mkdir -p /root/bytescape-prod
cd /root/bytescape-prod
```

Create a file called `docker-compose.yml`:

```bash
cat > docker-compose.yml << 'EOF'
version: "3.8"

services:
  postgres:
    image: postgres:16-alpine
    restart: always
    environment:
      POSTGRES_USER: bytescape
      POSTGRES_PASSWORD: CHANGE_THIS_TO_A_STRONG_PASSWORD
      POSTGRES_DB: bytescape
    volumes:
      - postgres_data:/var/lib/postgresql/data
    ports:
      - "127.0.0.1:5432:5432"

  backend:
    build:
      context: ../bytescape-server
      dockerfile: Dockerfile
    restart: always
    environment:
      DATABASE_URL: postgres://bytescape:CHANGE_THIS_TO_A_STRONG_PASSWORD@postgres:5432/bytescape
      JWT_SECRET: CHANGE_THIS_TO_A_RANDOM_LONG_STRING
      DOMAIN: bytescape.social
      FRONTEND_URL: https://bytescape.social
      BLUESKY_CLIENT_ID: https://bytescape.social/oauth/client-metadata.json
      BLUESKY_REDIRECT_URI: https://bytescape.social/api/auth/bluesky/callback
      MASTODON_REDIRECT_URI: https://bytescape.social/api/auth/mastodon/callback
      GOOGLE_CLIENT_ID: YOUR_GOOGLE_CLIENT_ID_HERE
      GOOGLE_CLIENT_SECRET: YOUR_GOOGLE_CLIENT_SECRET_HERE
      RUST_LOG: info
    depends_on:
      - postgres
    ports:
      - "127.0.0.1:8080:8080"

  caddy:
    image: caddy:2-alpine
    restart: always
    ports:
      - "80:80"
      - "443:443"
    volumes:
      - ./Caddyfile:/etc/caddy/Caddyfile
      - caddy_data:/data
      - ../bytescape-frontend/dist:/srv/frontend:ro
    depends_on:
      - backend

volumes:
  postgres_data:
  caddy_data:
EOF
```

**IMPORTANT:** Replace `CHANGE_THIS_TO_A_STRONG_PASSWORD` with a real password and `CHANGE_THIS_TO_A_RANDOM_LONG_STRING` with a random 64-character string.

Create the Caddyfile:

```bash
cat > Caddyfile << 'EOF'
bytescape.social {
    # Frontend static files
    root * /srv/frontend
    try_files {path} /index.html
    file_server

    # API routes proxy to backend
    reverse_proxy /api/* backend:8080
    reverse_proxy /oauth/* backend:8080

    # Automatic HTTPS (Let's Encrypt)
    tls {
        protocols tls1.2 tls1.3
    }
}
EOF
```

### Step 8: Create Backend Dockerfile (5 minutes)

On the server:

```bash
cd /root/bytescape-server
cat > Dockerfile << 'EOF'
# Build stage
FROM rust:1.82 AS builder
WORKDIR /app
COPY . .
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates libssl-dev
WORKDIR /app
COPY --from=builder /app/target/release/bytescape-server /app/bytescape-server
COPY migrations /app/migrations
EXPOSE 8080
CMD ["/app/bytescape-server"]
EOF
```

### Step 9: Build and Start Everything (10 minutes)

On the server:

```bash
cd /root/bytescape-prod

# Download/build/start everything
docker compose up -d --build

# Watch logs to see if it works
docker compose logs -f backend
# Press Ctrl+C to exit log view when you see "Connected to Postgres" and "listening on 0.0.0.0:8080"
```

### Step 10: Test Access (2 minutes)

Open your browser:
```
https://bytescape.social
```

If you see a security warning about certificates, wait 2-3 minutes and refresh — Caddy is getting your SSL cert from Let's Encrypt.

If you see the Bytescape login screen → **it works!**

### Step 11: Secure Your Server (10 minutes)

```bash
# On the server
apt install -y ufw
ufw default deny incoming
ufw default allow outgoing
ufw allow 22/tcp    # SSH
ufw allow 80/tcp    # HTTP
ufw allow 443/tcp   # HTTPS
ufw --force enable

# Verify
docker compose ps
# Should show all services as "Up (healthy)"
```

---

## Part 5: Google OAuth Setup (Required for Sign-in)

1. Go to [Google Cloud Console](https://console.cloud.google.com/)
2. Create a new project → **APIs & Services** → **Credentials**
3. Click **Create Credentials** → **OAuth client ID**
4. Configure consent screen → **External** → Fill required fields
5. Create OAuth client ID:
   - Application type: **Web application**
   - Name: Bytescape
   - Authorized redirect URIs: `https://bytescape.social/api/auth/google`
   - Authorized JavaScript origins: `https://bytescape.social`
6. Copy the **Client ID** and **Client Secret**
7. Back on your server, edit the `.env`:
   ```bash
   docker compose exec backend sh -c 'echo "GOOGLE_CLIENT_ID=your_id_here" >> /app/.env'
   docker compose exec backend sh -c 'echo "GOOGLE_CLIENT_SECRET=your_secret_here" >> /app/.env'
   docker compose restart backend
   ```

---

## Part 6: Ongoing Maintenance

| Task | Command |
|------|---------|
| **View logs** | `docker compose logs -f backend` |
| **Restart after code update** | `docker compose up -d --build` |
| **Backup database** | `docker exec bytescape-prod-postgres-1 pg_dump -U bytescape bytescape > backup.sql` |
| **Update the OS** | `apt update && apt upgrade -y` |
| **Check disk usage** | `df -h` |
| **Renew Let's Encrypt** | Automatic (Caddy handles it) |

---

## Troubleshooting

| Problem | Fix |
|---------|-----|
| "Connection refused" | DNS hasn't propagated. Wait 30 min, check with `dig bytescape.social` |
| "502 Bad Gateway" | Backend crashed. Check logs: `docker compose logs backend` |
| SSL certificate error | Wait 2-3 minutes for Caddy to get the cert. Check: `docker compose logs caddy` |
| Database connection error | Make sure postgres container is up: `docker compose ps` |
| Out of disk space | Clean old Docker images: `docker system prune -a` |

---

## Next Steps After Going Live

Once deployed, these features will "just work":
- ✅ Bluesky OAuth (client metadata at `https://bytescape.social/oauth/client-metadata.json`)
- ✅ Mastodon OAuth (redirects to `https://bytescape.social`)
- ✅ Google OAuth (configured in Cloud Console)
- ✅ Bluesky reply forwarding (full thread context available)
- ✅ Web Push notifications (requires HTTPS)
- ✅ All existing features (feed, chat, events, vault, forums, exchange)

Take your time — this is infrastructure setup, not something to rush. Let me know when you're ready for the next sprint, or if you need help with any step.