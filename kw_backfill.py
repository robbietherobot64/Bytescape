"""Keyword-tag backfill: one INSERT per topic term over the 7-day feed
window (the single-pass giant-alternation scan was too slow). Resumable
via ON CONFLICT DO NOTHING; prints progress per term."""
import subprocess, time, sys
PSQL = ['psql', '-h', '127.0.0.1', '-U', 'postgres', '-d', 'bytescape', '-At', '-c']
def sql(q):
    r = subprocess.run(PSQL + [q], capture_output=True, text=True,
                       env={'PATH': '/usr/bin:/bin', 'PGPASSWORD': open('/opt/bytescape/.pgpw').read().strip()})
    return [l for l in r.stdout.strip().splitlines() if l]
worker, workers = (int(sys.argv[1]), int(sys.argv[2])) if len(sys.argv) > 2 else (0, 1)
terms = sql("SELECT term FROM appview_topic_terms ORDER BY term")
terms = [t for i, t in enumerate(terms) if i % workers == worker]
done = 0
for t in terms:
    e = t.replace("'", "''")
    sql("INSERT INTO appview_post_tags (tag, uri, created_at) "
        f"SELECT DISTINCT 'kw:' || lower('{e}'), uri, created_at FROM appview_posts "
        f"WHERE created_at > now() - interval '7 days' AND text ILIKE '%' || '{e}' || '%' "
        "ON CONFLICT DO NOTHING")
    done += 1
    print(f'{done}/{len(terms)} {t}', flush=True)
print('DONE', done)
