# Post-Upgrade Optimization Checklist
## Ryzen 5900XT + DDR4-3200 + Radeon 9060XT (16GB VRAM)

Run through this checklist after installing the new hardware. Each section is independent — tackle them in order.

> **Hardware Update (July 2026):** GPU upgraded to Radeon RX 9060XT (16GB VRAM, RDNA 4) instead of the originally planned Arc B580 (12GB VRAM). All VRAM calculations updated accordingly.

---

## 1. BIOS / Memory Verification

Before touching software, confirm the hardware is actually running at spec.

- [ ] **Enable XMP/DOCP** in BIOS to get DDR4-3200 (not 2133 fallback)
- [ ] **Verify Infinity Fabric** is running 1:1 with RAM (`1600 MHz` for DDR4-3200)
- [ ] **Check CPU boost clocks** — 5900XT should hit 4.5–4.8 GHz on some cores
- [ ] **Monitor temps** during `cargo build` — ensure cooler can handle 105W sustained load

### Verify in terminal:
```bash
# RAM speed
sudo dmidecode -t memory | grep Speed | head -4
# Or: lshw -short -C memory

# CPU info
lscpu | grep "Model name\|MHz\|CPU(s)"

# Infinity Fabric (if available)
cat /proc/cpuinfo | grep "cpu MHz" | head -4
```

---

## 2. LM Studio Reconfiguration

### 2a. Model Inventory for 16GB VRAM

| Model | Size (Q4_K_M) | Role | Fit? |
|-------|---------------|------|------|
| Qwen3-4B | ~3.0 GB | Historian (Magic Context) | ✅ Always loaded |
| nomic-embed-text | ~0.3 GB | Embeddings (CPU-offloaded) | ✅ Already CPU |
| Qwen3-8B | ~5.5 GB | Dreamer / backup historian | ✅ Fits alongside 4B |
| Qwen2.5-Coder-14B | ~8.0 GB | Subagent executor (code) | ✅ Fits if 4B + 14B = 11GB |
| Qwen3-14B | ~8.5 GB | Subagent executor (alternative) | ✅ Fits if 4B + 14B = 11.5GB |
| Qwen3-30B | ~16 GB | — | ⚠️ Tight, single model only |

### 2b. Recommended Loading Strategy

**Current Setup: Single Model**
- **Ornith-1.0-35B Q4_K_M** (~21.2 GB) — partial GPU offload (~16 GB GPU + ~5 GB RAM)
- Serves Explorer + Librarian for OMO-slim agents
- Only one local model loaded at a time (35B cannot coexist with 9B on 16 GB VRAM)

### 2c. LM Studio Settings

1. Open LM Studio → Settings
2. **GPU offloading**: Set to max layers (fully saturates 16 GB VRAM, the rest spills to RAM)
3. **Context length**: 64K for Ornith-1.0-35B
4. **API Server**: Enable, port `1234`, OpenAI-compatible endpoint
5. **Batch size**: 1024 (16 GB VRAM allows this comfortably)

---

## 3. Magic Context — Re-enable Dreamer

With 12GB VRAM, Qwen3-8B will actually fit and may successfully consolidate memories.

### 3a. Update `magic-context.jsonc`

```json
{
  "historian": {
    "model": "qwen/qwen3-4b",
    "enabled": true
  },
  "dreamer": {
    "model": "qwen/qwen3-8b",
    "enabled": true,
    "schedule": "02:00-05:00"
  },
  "sidekick": {
    "model": "qwen/qwen3-4b",
    "enabled": true
  }
}
```

### 3b. Verify It Works

After the first session with the new config:
```bash
# Check if dreamer produced output (not empty)
# Look in the Magic Context logs or just observe — 
# if no "Dreamer returned no assistant output" appears in 3 nights, it's working.
```

---

## 4. Subagent Switch: Cloud → Local

This is the **highest-impact** change enabled by the GPU upgrade.

### 4a. Download Qwen2.5-Coder-14B-Instruct

In LM Studio:
1. Search: `qwen2.5-coder-14b-instruct`
2. Download Q4_K_M quantization
3. Load in Slot 2

### 4b. Update `opencode.json` (Bytescape Project)

```json
{
  "agent": {
    "backend-executor": {
      "mode": "subagent",
      "model": "lmstudio/qwen2.5-coder-14b-instruct",
      "api_base": "http://localhost:1234/v1",
      "description": "Executes backend Rust/axum sprint work for Bytescape.",
      "permission": {
        "write": {
          ".opencode/plans/*": "allow",
          ".kanban/*": "allow"
        }
      }
    },
    "frontend-executor": {
      "mode": "subagent",
      "model": "lmstudio/qwen2.5-coder-14b-instruct",
      "api_base": "http://localhost:1234/v1",
      "description": "Executes frontend TSX/React/CSS sprint work for Bytescape.",
      "permission": {
        "write": {
          ".opencode/plans/*": "allow",
          ".kanban/*": "allow"
        }
      }
    },
    "code-review": {
      "mode": "subagent",
      "model": "lmstudio/qwen2.5-coder-14b-instruct",
      "api_base": "http://localhost:1234/v1",
      "description": "Read-only code review against Bytescape conventions.",
      "permission": {
        "write": "deny"
      }
    }
  }
}
```

> ⚠️ **Exact syntax may vary.** OpenCode's config schema for local subagents is not fully documented. If `api_base` is not supported, try `base_url` or similar. Monitor OpenCode releases for updates.

### 4c. Fallback Strategy

If the 14B model gets stuck on a complex task, temporarily switch back to cloud:

```bash
# In the sprint doc or agent prompt:
# "Switch to frontier model for this file — complex lifetime issues"
```

Keep `opencode/deepseek-v4-flash-free` as a backup in the config comments.

---

## 5. GitNexus Worker Pool Tuning

The 5900XT auto-detects 15 workers (`cores - 1`, capped at 16). No manual change needed, but verify:

```bash
# Check what GitNexus detects
gitnexus doctor

# Expected output:
# Workers: 15 (or 16 if you override)
# CPU: 16 cores / 32 threads
```

If you want to push it:
```bash
# For a full re-index with max parallelism
gitnexus analyze --embeddings --workers 16 --verbose
```

> **RAM is the new bottleneck.** With 32 threads compiling Rust + 15 GitNexus workers + LM Studio inference, you’ll hit ~24–28 GB RAM usage. 32GB total is fine, but monitor with `htop`.

---

## 6. Rust Compilation Parallelism

### 6a. Cargo Config

Create or edit `bytescape-server/.cargo/config.toml`:

```toml
[build]
jobs = 16  # Match physical cores, not threads
```

### 6b. Build Benchmark

Test the improvement:
```bash
cd bytescape-server

# Clean build
cargo clean
time cargo build

# Incremental
time cargo build

# Tests
time cargo test
```

Compare against your old timings. Expected: **2.0–2.5× faster**.

---

## 7. System-Level Optimizations

### 7a. OOM Killer Insurance

With 32 threads + LM Studio + browser, you can spike RAM usage. Prevent the kernel from killing LM Studio mid-session:

```bash
# Add to ~/.bashrc or ~/.profile
# Give LM Studio (and OpenCode) higher OOM score
export OOMScoreAdjust=-500
```

Or use systemd user service with `OOMScoreAdjust=-500`.

### 7a. Swappiness

With 32GB RAM, you rarely swap. But if you do, make it less aggressive:

```bash
# Check current
sysctl vm.swappiness

# Set lower (default is usually 60)
sudo sysctl vm.swappiness=10

# Make persistent
sudo bash -c 'echo "vm.swappiness=10" >> /etc/sysctl.conf'
```

### 7b. CPU Governor (Desktop)

Ensure the CPU governor is set to `performance` for compilation workloads:

```bash
# Check
cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor

# Set (if not already)
cpupower frequency-set -g performance

# Or for all CPUs:
for cpu in /sys/devices/system/cpu/cpu*/cpufreq/scaling_governor; do
  echo performance | sudo tee $cpu
done
```

---

## 8. VRAM Monitoring Setup

With multiple models loaded, track VRAM so you don’t accidentally OOM the GPU:

### 8a. Install `nvtop` (GPU Monitoring)

```bash
# For AMD Radeon 9060XT (RDNA 4)
sudo apt install nvtop

# Monitor
nvtop  # Real-time GPU/VRAM usage
```

### 8a. LM Studio VRAM Display

LM Studio shows loaded model VRAM in the UI. Keep an eye on:
- **Ornith-1.0-35B**: ~21.2 GB total (~16 GB GPU + ~5 GB RAM)
- Single model; cannot load 9B simultaneously when 35B is loaded

---

## 9. Validation Sprint

After completing all steps above, run a **validation sprint** to prove the new setup works end-to-end.

### Suggested Task: Re-index + Minor Refactor

1. **Re-index Bytescape** with new hardware:
   ```bash
   gitnexus analyze --embeddings --verbose
   ```
   Target: < 2 minutes (was ~5.5 min)

2. **Create a trivial kanban card**:
   ```bash
   kanban .kanban/data.json
   # Add card: "Test subagent local model"
   ```

3. **Run a mini-sprint**:
   - Write a sprint doc for a 1-hour task (e.g., "Add health check endpoint")
   - Hand to `backend-executor` subagent (now local 14B)
   - Verify it:
     - Creates the file
     - Runs `cargo build` successfully
     - Returns in < 10 minutes

4. **Check dreamer output**:
   - Leave a session open overnight
   - Next morning, check Magic Context for new memories
   - If empty, dreamer still failing — revert to disabled

---

## 10. Rollback Plan

If anything breaks:

| Issue | Fix |
|-------|-----|
| Subagent 14B model fails repeatedly | Revert `opencode.json` to `opencode/deepseek-v4-flash-free` |
| Dreamer still empty after 3 nights | Re-disable in `magic-context.jsonc` |
| LM Studio OOM (12GB exceeded) | Unload one model, use single-model strategy |
| GitNexus crashes with 16 workers | Reduce to `--workers 12` |
| System feels sluggish | Check RAM usage in `htop`; if > 30GB, reduce Cargo jobs to 12 |

---

## Summary of Expected Gains

| Metric | Before (3600 + 2100 + RX 6600) | After (5900XT + 3200 + RX 9060XT) |
|--------|-------------------------------|----------------------------------|
| `cargo build` clean | ~3 min | ~75 sec |
| `cargo test` | ~90 sec | ~40 sec |
| `gitnexus analyze` | ~340 sec | ~120 sec |
| Subagent model | Cloud API (latency) | Local 14B (zero latency) |
| VRAM available | 8 GB | 16 GB |
| Concurrent models | 1 small | 2 medium |
| Dreamer | Disabled | Enabled (test) |
| System threads | 12 | 32 |

**Total time saved per sprint iteration: ~4 minutes.**
**Over a 10-task sprint: ~40 minutes saved.**

---

## 11. oh-my-opencode-slim (OMO-slim) Integration

Installed July 2026. Multi-agent orchestration plugin for OpenCode.

### 11a. Installed Configuration

**Preset:** `bytescape` (hybrid local/cloud)

| Agent | Model | Source | Cost |
|-------|-------|--------|------|
| Orchestrator | `opencode/glm-5.2` | Cloud | Paid |
| Oracle | `opencode/glm-5.2` | Cloud | Paid |
| Explorer | `ornith/deepreinforce-ai/Ornith-1.0-35B` | Local GPU+RAM | Free |
| Librarian | `ornith/deepreinforce-ai/Ornith-1.0-35B` | Local GPU+RAM | Free |
| Designer | `opencode/mimo-v2.5-pro` | Cloud | Paid |
| Fixer | `opencode/mimo-v2.5-pro` | Cloud | Paid |
| Observer | `opencode/kimi-k2.6` | Cloud | Paid |

**Council (multi-model consensus):**
- Councillors: MiMo v2.5 Free (OpenCode Zen) + DeepSeek V4 Flash (OpenCode Zen) + Kimi K2.6
- Synthesizer: GLM 5.2 (via Orchestrator)

### 11b. Skills Installed

- `codemap` — Hierarchical repository maps
- `deepwork` — Structured workflow for large coding sessions
- `verification-planning` — Evidence path planning before changes
- `simplify` — Behavior-preserving simplification
- `worktrees` — Git worktrees as isolated coding lanes
- `clonedeps` — Clone dependency source locally
- `reflect` — Turn workflow friction into reusable skills
- `oh-my-opencode-slim` — Plugin self-configuration

### 11c. Usage

```
# Start OpenCode with OMO-slim
opencode

# Orchestrate a task (Orchestrator dispatches specialists automatically)
> Implement the health check endpoint

# Use Council for architecture decisions
@council compare these two approaches for the import parser

# Use Oracle for hard debugging
@oracle why is the federation delivery queue failing silently?

# Use Explorer for codebase scouting
@explorer find all places where follow status is checked
```

### 11d. Config Location

`~/.config/opencode/oh-my-opencode-slim.json`

### 11e. No Conflicts With Existing Plugins

OMO-slim coexists with:
- Magic Context (memory)
- GitNexus (code intelligence)
- Codebase Index (semantic search)
- Plan Manager (filesystem planning)
- Kanban MCP (sprint board)
- Sequential Thinking MCP (structured reasoning)

---

*Document version: 2026-07-18*
*Hardware: Ryzen 5900XT + Radeon RX 9060XT (16GB VRAM)*
*Update when hardware arrives — check off each box as you go.*
