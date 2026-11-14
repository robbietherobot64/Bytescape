-- ap_delivery_queue FIFO ordering: the worker used to claim due rows ordered
-- by (next_attempt_at, id) where id = gen_random_uuid(), so rows inserted in
-- the same instant (e.g. a rapid Like → Undo) were claimed in random order —
-- an Undo could leapfrog its Like and get dropped as unresolvable upstream.
-- A monotonic BIGSERIAL restores insertion order within a due batch; retries
-- keep using next_attempt_at for their due time and simply come later in the
-- sequence (stable, never starving new rows for long).
ALTER TABLE ap_delivery_queue
    ADD COLUMN IF NOT EXISTS seq BIGSERIAL;

-- Backfill ordering for existing rows so old rows keep their creation order.
UPDATE ap_delivery_queue q
SET seq = s.rn
FROM (
    SELECT id, row_number() OVER (ORDER BY created_at, id) AS rn
    FROM ap_delivery_queue
) s
WHERE q.id = s.id AND q.seq IS DISTINCT FROM s.rn;

-- Claim scan: due rows in insertion order.
CREATE INDEX IF NOT EXISTS idx_ap_delivery_queue_due_seq
    ON ap_delivery_queue (seq) WHERE status = 'pending';
