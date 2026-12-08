"""Throttled offline handle backfill: keyset over distinct DIDs whose recent
posts lack author_handle, batched getProfiles, UPDATE posts + upsert the
did_handle map, 1s pause. Handles arrived only via rare firehose handle
events (1% coverage) — every handle-gated query saw 1% of the index."""
import json, subprocess, time, urllib.parse, urllib.request
PSQL = ['psql', '-h', '127.0.0.1', '-U', 'postgres', '-d', 'bytescape', '-At', '-c']
def sql(q):
    r = subprocess.run(PSQL + [q], capture_output=True, text=True,
                       env={'PATH': '/usr/bin:/bin', 'PGPASSWORD': open('/opt/bytescape/.pgpw').read().strip()})
    return [l for l in r.stdout.strip().splitlines() if l]
last = ''
done = 0
while True:
    rows = sql(
        "SELECT DISTINCT author_did FROM appview_posts "
        "WHERE created_at > now() - interval '14 days' "
        "AND (author_handle IS NULL OR author_handle = '') "
        f"AND author_did > '{last}' ORDER BY author_did LIMIT 25")
    if not rows:
        break
    last = rows[-1]
    qs = '&'.join('actors=' + urllib.parse.quote(d, safe='') for d in rows)
    try:
        with urllib.request.urlopen('https://api.bsky.app/xrpc/app.bsky.actor.getProfiles?' + qs, timeout=15) as r:
            profiles = json.load(r).get('profiles', [])
    except Exception:
        time.sleep(5)
        continue
    for p in profiles:
        did = p.get('did'); h = (p.get('handle') or '').replace("'", "''")
        if not did or not h:
            continue
        sql("INSERT INTO appview_did_handle (did, handle, resolved_at) VALUES "
            f"('{did}', '{h}', now()) ON CONFLICT (did) DO UPDATE SET handle = EXCLUDED.handle, resolved_at = now()")
        sql(f"UPDATE appview_posts SET author_handle = '{h}' WHERE author_did = '{did}'")
    done += len(profiles)
    print(f'backfilled {done} (last={last})', flush=True)
    time.sleep(1)
print('DONE', done)
