"""Firehose census: tally record collections flowing through the ATProto
network (Jetstream JSON firehose) and keep sample payloads for non-core
collections. Answers 'who is doing stories on the Atmosphere and what do
their records look like'."""
import asyncio, json, collections, time
import websockets

URL = "wss://jetstream2.us-east.bsky.network/subscribe"
DURATION = 360  # 6 minutes

CORE_PREFIXES = ("app.bsky.", "com.atproto.", "chat.", "blue.mojito.")

async def main():
    counts = collections.Counter()
    samples = {}
    end = time.time() + DURATION
    async with websockets.connect(URL, max_size=None, open_timeout=30) as ws:
        while time.time() < end:
            try:
                raw = await asyncio.wait_for(ws.recv(), timeout=15)
            except asyncio.TimeoutError:
                continue
            try:
                msg = json.loads(raw)
            except Exception:
                continue
            if msg.get("kind") != "commit":
                continue
            c = msg["commit"]
            coll = c.get("collection", "?")
            counts[coll] += 1
            rec = c.get("record") or {}
            interesting = (not coll.startswith(CORE_PREFIXES)) or ("story" in coll.lower())
            if interesting and coll not in samples and rec:
                samples[coll] = rec
            # also sniff story-ish fields inside custom records
            if interesting and coll in samples and "expire" in json.dumps(rec).lower():
                samples[coll] = rec
    total = sum(counts.values())
    print(f"TOTAL ops seen: {total}")
    print("\n== ALL COLLECTIONS (count, nsid) ==")
    for coll, n in counts.most_common(80):
        print(f"{n:9d}  {coll}")
    print(f"\ncustom (non-core) collections: {sum(1 for c in counts if not c.startswith(CORE_PREFIXES))}")
    print("\n== SAMPLE PAYLOADS (non-core / story-ish) ==")
    for coll, rec in sorted(samples.items()):
        print(f"--- {coll}\n{json.dumps(rec)[:600]}\n")

asyncio.run(main())
