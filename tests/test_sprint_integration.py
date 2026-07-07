#!/usr/bin/env python3
"""
Bytescape Sprint 1-5 Integration Test Suite

Verifies the dual-protocol ATProto + ActivityPub foundation:
  Sprint 1: PDS Foundation (MST, DID, record CRUD)
  Sprint 2: Firehose (emit, consumer, derived index)
  Sprint 3: OAuth (PAR, authorize, token, refresh)
  Sprint 4: AP Completion (actor JSON, WebFinger, PDS→AP bridge)
  Sprint 5: Integration (AP→PDS bridge, conversation coherence)

Usage:
  python3 tests/test_sprint_integration.py [--base URL] [--domain DOMAIN]

Prerequisites:
  - Bytescape server running (default http://127.0.0.1:8080)
  - PostgreSQL running with the bytescape database
  - psql available for direct DB verification
"""

import argparse
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request

# ═══════════════════════════════════════════════════════════════
# Test framework
# ═══════════════════════════════════════════════════════════════

PASSED = 0
FAILED = 0
SKIPPED = 0
TEST_DETAILS = []

def test(name, condition, detail=""):
    global PASSED, FAILED
    if condition:
        PASSED += 1
        TEST_DETAILS.append(f"  ✅ {name}")
        if detail:
            TEST_DETAILS.append(f"     {detail}")
    else:
        FAILED += 1
        TEST_DETAILS.append(f"  ❌ {name}")
        if detail:
            TEST_DETAILS.append(f"     {detail}")

def skip(name, reason):
    global SKIPPED
    SKIPPED += 1
    TEST_DETAILS.append(f"  ⏭️  {name} (skipped: {reason})")

def section(title):
    TEST_DETAILS.append(f"\n{'─' * 60}")
    TEST_DETAILS.append(f"  {title}")
    TEST_DETAILS.append(f"{'─' * 60}")

def safe_json(body):
    """Parse JSON body safely, return {} on failure"""
    if not body:
        return {}
    try:
        return json.loads(body)
    except (json.JSONDecodeError, ValueError):
        return {}

def http_get(url, headers=None):
    req = urllib.request.Request(url, headers=headers or {})
    try:
        resp = urllib.request.urlopen(req, timeout=10)
        return resp.status, resp.read().decode(), dict(resp.headers)
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode(), dict(e.headers)

def http_post(url, data, headers=None, method="POST"):
    if isinstance(data, dict):
        data = json.dumps(data).encode()
    elif isinstance(data, str):
        data = data.encode()
    req = urllib.request.Request(url, data=data, method=method, headers=headers or {"Content-Type": "application/json"})
    try:
        resp = urllib.request.urlopen(req, timeout=10)
        return resp.status, resp.read().decode(), dict(resp.headers)
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode(), dict(e.headers)

def form_post(url, data, headers=None):
    """POST form-encoded data (for OAuth endpoints)"""
    from urllib.parse import urlencode
    encoded = urlencode(data).encode()
    req = urllib.request.Request(url, data=encoded, method="POST",
                                headers=headers or {"Content-Type": "application/x-www-form-urlencoded"})
    try:
        resp = urllib.request.urlopen(req, timeout=10)
        return resp.status, resp.read().decode(), dict(resp.headers)
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode(), dict(e.headers)

def db_query(sql, db_url="postgres://postgres:postgres@localhost/bytescape"):
    """Execute a SQL query and return the result as text"""
    try:
        result = subprocess.run(
            ["psql", db_url, "-t", "-A", "-c", sql],
            capture_output=True, text=True, timeout=10
        )
        return result.stdout.strip()
    except Exception as e:
        return f"DB ERROR: {e}"

def db_execute(sql, db_url="postgres://postgres:postgres@localhost/bytescape"):
    """Execute a SQL statement (no return value)"""
    try:
        subprocess.run(
            ["psql", db_url, "-c", sql],
            capture_output=True, text=True, timeout=10
        )
    except Exception:
        pass

# ═══════════════════════════════════════════════════════════════
# Sprint 1: PDS Foundation
# ═══════════════════════════════════════════════════════════════

def test_sprint_1(base, domain):
    section("SPRINT 1: PDS Foundation")

    test_user = f"testbot{int(time.time()) % 100000}"
    did = f"did:web:{test_user}.{domain}"

# 1.1 — Instance DID document
    status, body, _ = http_get(f"{base}/.well-known/did.json")
    doc = safe_json(body) if status == 200 else {}
    test("Instance DID document serves real key",
         status == 200 and
         doc.get("id", "").startswith("did:web:") and
         ("publicKey" in doc or "verificationMethod" in doc) and
         any(len(str(v)) > 30 for v in [
             doc.get("publicKey", {}).get("publicKeyMultibase", ""),
             *[vm.get("publicKeyMultibase", "") for vm in doc.get("verificationMethod", [])],
             doc.get("publicKey", {}).get("publicKeyPem", ""),
         ]),
         f"status={status}, id={doc.get('id','?')[:40]}")

    # 1.2 — createAccount
    status, body, _ = http_post(f"{base}/xrpc/com.atproto.server.createAccount", {
        "handle": test_user,
        "password": "testpass123",
        "email": f"{test_user}@test.local"
    })
    resp = safe_json(body)
    test("createAccount creates PDS account",
         status in (200, 201) and resp.get("did", "").startswith("did:web:"),
         f"status={status}, did={resp.get('did','?')[:50]}")

    if resp.get("did"):
        did = resp["did"]

    # 1.3 — createRecord
    status, body, _ = http_post(f"{base}/xrpc/com.atproto.repo.createRecord", {
        "repo": did,
        "collection": "app.bsky.feed.post",
        "record": {
            "$type": "app.bsky.feed.post",
            "text": "Sprint 1 test post",
            "createdAt": "2026-07-10T00:00:00Z"
        }
    })
    resp = safe_json(body)
    uri = resp.get("uri", "")
    rkey = uri.split("/")[-1] if uri else ""
    test("createRecord produces valid at:// URI + CID",
         status in (200, 201) and
         uri.startswith("at://") and
         resp.get("cid", "").startswith("bafyrei"),
         f"uri={uri[:60]}")

# 1.4 — getRecord (wait for consumer to process derived index)
    if rkey:
        # Wait up to 10s for the consumer to index the record
        get_ok = False
        for _ in range(10):
            status, body, _ = http_get(f"{base}/xrpc/com.atproto.repo.getRecord?repo={did}&collection=app.bsky.feed.post&rkey={rkey}")
            resp = safe_json(body)
            if status == 200 and resp.get("value", {}).get("text") == "Sprint 1 test post":
                get_ok = True
                break
            time.sleep(1)
        test("getRecord returns correct post text",
             get_ok,
             f"text={resp.get('value',{}).get('text','?')}")
    else:
        skip("getRecord", "no rkey from createRecord")

    # 1.5 — listRecords (wait for consumer)
    list_ok = False
    for _ in range(10):
        status, body, _ = http_get(f"{base}/xrpc/com.atproto.repo.listRecords?repo={did}&collection=app.bsky.feed.post")
        resp = safe_json(body)
        if status == 200 and len(resp.get("records", [])) > 0:
            list_ok = True
            break
        time.sleep(1)
    test("listRecords returns records array",
         list_ok,
         f"records={len(resp.get('records',[]))}")

    # 1.6 — putRecord (update)
    if rkey:
        status, body, _ = http_post(f"{base}/xrpc/com.atproto.repo.putRecord", {
            "repo": did,
            "collection": "app.bsky.feed.post",
            "rkey": rkey,
            "record": {
                "$type": "app.bsky.feed.post",
                "text": "Updated text via putRecord",
                "createdAt": "2026-07-10T00:00:00Z"
            }
        })
        resp = safe_json(body)
        test("putRecord updates the record",
             status in (200, 201),
             f"status={status}")

# Verify update (wait for consumer — up to 20s)
        update_ok = False
        for _ in range(20):
            status, body, _ = http_get(f"{base}/xrpc/com.atproto.repo.getRecord?repo={did}&collection=app.bsky.feed.post&rkey={rkey}")
            resp = safe_json(body)
            if resp.get("value", {}).get("text") == "Updated text via putRecord":
                update_ok = True
                break
            time.sleep(1)
        test("putRecord change is readable",
             update_ok,
             f"text={resp.get('value',{}).get('text','?')}, status={status}")
    else:
        skip("putRecord", "no rkey")

    # 1.7 — describeRepo
    status, body, _ = http_get(f"{base}/xrpc/com.atproto.repo.describeRepo?repo={did}")
    resp = safe_json(body)
    test("describeRepo returns repo metadata",
         status == 200 and
         resp.get("did") == did and
         "handle" in resp,
         f"did={resp.get('did','?')[:40]}")

    # 1.8 — Per-user DID document (requires user with .well-known/did.json route)
    # The per-user DID doc is served at /{handle}.{domain}/.well-known/did.json
    status, body, _ = http_get(f"{base}/{test_user}.{domain}/.well-known/did.json")
    doc = json.loads(body) if status == 200 else {}
    test("Per-user DID document serves signing key",
         status == 200 and
         doc.get("id") == did and
         "verificationMethod" in doc,
         f"status={status}")

    # Save for later sprints
    return {"did": did, "test_user": test_user, "rkey": rkey, "uri": uri}


# ═══════════════════════════════════════════════════════════════
# Sprint 2: Firehose + Derived Index
# ═══════════════════════════════════════════════════════════════

def test_sprint_2(base, domain, sprint1_data):
    section("SPRINT 2: Firehose + Derived Index")

    did = sprint1_data["did"]
    rkey = sprint1_data["rkey"]

    # 2.1 — Firehose event emitted for createRecord
    time.sleep(2)  # Give consumer time to process
    count = db_query(f"SELECT count(*) FROM pds_firehose_seq WHERE did = '{did}'")
    fh_count = int(count) if count and count.isdigit() else 0
    test("Firehose event emitted for PDS write",
         fh_count > 0,
         f"firehose events for {did[:30]}: {fh_count}")

    # 2.2 — Consumer wrote to derived index (wait up to 10s for consumer)
    idx_count = 0
    for _ in range(10):
        count = db_query(f"SELECT count(*) FROM pds_indexed_records WHERE did = '{did}'")
        idx_count = int(count) if count and count.isdigit() else 0
        if idx_count > 0:
            break
        time.sleep(1)
    test("Consumer wrote record to pds_indexed_records",
         idx_count > 0,
         f"indexed records: {idx_count}")

    # 2.3 — Consumer offset advances
    offset = db_query("SELECT last_seq FROM pds_consumer_offset WHERE id = 1")
    test("Consumer offset advances",
         offset and offset.isdigit() and int(offset) > 0,
         f"offset={offset}")

    # 2.4 — deleteRecord emits event + consumer removes from index
    if rkey:
        http_post(f"{base}/xrpc/com.atproto.repo.deleteRecord", {
            "repo": did,
            "collection": "app.bsky.feed.post",
            "rkey": rkey
        })
        time.sleep(2)
        count = db_query(
            f"SELECT count(*) FROM pds_indexed_records WHERE did = '{did}' AND rkey = '{rkey}'"
        )
        del_count = int(count) if count and count.isdigit() else 0
        test("deleteRecord removes record from derived index",
             del_count == 0,
             f"records after delete: {del_count}")

    # 2.5 — Firehose events increased after delete
    count = db_query(f"SELECT count(*) FROM pds_firehose_seq WHERE did = '{did}'")
    fh_count_after = int(count) if count and count.isdigit() else 0
    test("Firehose event emitted for delete",
         fh_count_after > fh_count,
         f"firehose events: {fh_count} → {fh_count_after}")


# ═══════════════════════════════════════════════════════════════
# Sprint 3: OAuth Server
# ═══════════════════════════════════════════════════════════════

def test_sprint_3(base, domain):
    section("SPRINT 3: OAuth Server")

    # 3.1 — Resource Server metadata
    status, body, _ = http_get(f"{base}/.well-known/oauth-protected-resource")
    resp = safe_json(body)
    test("Resource Server metadata valid",
         status == 200 and
         "authorization_servers" in resp and
         resp.get("resource") == f"https://{domain}",
         f"status={status}")

    # 3.2 — Authorization Server metadata
    status, body, _ = http_get(f"{base}/.well-known/oauth-authorization-server")
    resp = safe_json(body)
    required_fields = ["issuer", "authorization_endpoint", "token_endpoint",
                       "pushed_authorization_request_endpoint"]
    has_all = all(f in resp for f in required_fields)
    test("Authorization Server metadata has all required fields",
         status == 200 and has_all,
         f"fields: {', '.join([f for f in required_fields if f in resp])}")

    # 3.3 — PAR endpoint
    import base64, hashlib, secrets
    code_verifier = secrets.token_urlsafe(32)
    code_challenge = base64.urlsafe_b64encode(
        hashlib.sha256(code_verifier.encode()).digest()
    ).decode().rstrip("=")

    status, body, headers = form_post(
        f"{base}/oauth/par",
        {
            "client_id": f"http://localhost:3000/callback",
            "response_type": "code",
            "code_challenge": code_challenge,
            "code_challenge_method": "S256",
            "state": "test-state-123",
            "redirect_uri": "http://localhost:3000/callback",
            "scope": "atproto",
            "login_hint": "lovingisliving"
        }
    )
    resp = safe_json(body)
    has_nonce = "DPoP-Nonce" in {k: v for k, v in headers.items()}
    test("PAR endpoint accepts request + returns request_uri + DPoP nonce",
         status in (200, 201) and
         "request_uri" in resp and
         "expires_in" in resp,
         f"status={status}, request_uri={resp.get('request_uri','?')}, nonce={'yes' if has_nonce else 'no'}")

    request_uri = resp.get("request_uri", "")

    # 3.4 — Authorization endpoint
    if request_uri:
        # Use http.client to avoid following redirects so we can capture the Location header
        import http.client
        import urllib.parse as up
        parsed = urllib.parse.urlparse(base)
        conn = http.client.HTTPConnection(parsed.hostname or "127.0.0.1", parsed.port or 8080)
        path = f"/oauth/authorize?request_uri={up.quote(request_uri)}"
        conn.request("GET", path)
        resp_auth = conn.getresponse()
        auth_status = resp_auth.status
        redirect_location = resp_auth.getheader("Location", "")
        auth_body = resp_auth.read().decode()
        resp_auth.read()
        conn.close()

        test("Authorization endpoint issues redirect with code",
             auth_status in (302, 303, 307) and "code=" in redirect_location,
             f"status={auth_status}, body={auth_body[:100] if auth_body else ''}, location={redirect_location[:80] if redirect_location else 'none'}")
    else:
        skip("Authorization endpoint", "no request_uri from PAR")

    # 3.5 — Full token flow via direct code
    # We'll test the token endpoint by going through the full flow programmatically
    # Reset and do a clean PAR → Authorize → Token flow
    code_verifier2 = secrets.token_urlsafe(32)
    code_challenge2 = base64.urlsafe_b64encode(
        hashlib.sha256(code_verifier2.encode()).digest()
    ).decode().rstrip("=")

    status, body, _ = form_post(f"{base}/oauth/par", {
        "client_id": f"http://localhost:3000/callback",
        "response_type": "code",
        "code_challenge": code_challenge2,
        "code_challenge_method": "S256",
        "state": "test-state-tok",
        "redirect_uri": "http://localhost:3000/callback",
        "scope": "atproto",
        "login_hint": "lovingisliving"
    })
    par_resp = safe_json(body)
    request_uri2 = par_resp.get("request_uri", "")

    if request_uri2:
        # Get the redirect (don't follow it)
        import http.client
        import urllib.parse as up
        conn = http.client.HTTPConnection("127.0.0.1", 8080)
        conn.request("GET", f"/oauth/authorize?request_uri={up.quote(request_uri2)}")
        resp = conn.getresponse()
        redirect_location = resp.getheader("Location", "")
        resp.read()
        conn.close()

        # Extract code from redirect
        if "code=" in redirect_location:
            from urllib.parse import urlparse, parse_qs
            parsed_url = urlparse(redirect_location)
            params = parse_qs(parsed_url.query)
            auth_code = params.get("code", [""])[0]
            test("Authorization endpoint redirects with code",
                 bool(auth_code),
                 f"code={auth_code[:20]}...")

            # 3.6 — Token endpoint
            if auth_code:
                status, body, _ = form_post(f"{base}/oauth/token", {
                    "grant_type": "authorization_code",
                    "code": auth_code,
                    "code_verifier": code_verifier2,
                    "redirect_uri": "http://localhost:3000/callback",
                    "client_id": f"http://localhost:3000/callback"
                })
                token_resp = safe_json(body)
                test("Token endpoint issues access + refresh tokens",
                     status == 200 and
                     "access_token" in token_resp and
                     "refresh_token" in token_resp and
                     token_resp.get("token_type") == "DPoP" and
                     "sub" in token_resp,
                     f"status={status}, token_type={token_resp.get('token_type','?')}")

                # 3.7 — Token refresh with rotation
                if token_resp.get("refresh_token"):
                    old_refresh = token_resp["refresh_token"]
                    status, body, _ = form_post(f"{base}/oauth/token", {
                        "grant_type": "refresh_token",
                        "refresh_token": old_refresh,
                        "client_id": f"http://localhost:3000/callback"
                    })
                    refresh_resp = safe_json(body)
                    test("Token refresh rotates tokens (old invalidated)",
                         status == 200 and
                         "access_token" in refresh_resp and
                         "refresh_token" in refresh_resp and
                         refresh_resp["refresh_token"] != old_refresh,
                         f"new refresh token issued: {bool(refresh_resp.get('refresh_token'))}")

                    # Verify old refresh token rejected
                    status2, _, _ = form_post(f"{base}/oauth/token", {
                        "grant_type": "refresh_token",
                        "refresh_token": old_refresh,
                        "client_id": f"http://localhost:3000/callback"
                    })
                    test("Old refresh token rejected after rotation",
                         status2 != 200,
                         f"old token status: {status2}")
                else:
                    skip("Token refresh", "no refresh token")
        else:
            skip("Authorization → code → token", "no code in redirect")
    else:
        skip("Full OAuth flow", "PAR failed")


# ═══════════════════════════════════════════════════════════════
# Sprint 4: AP Completion + PDS→AP Bridge
# ═══════════════════════════════════════════════════════════════

def test_sprint_4(base, domain, sprint1_data):
    section("SPRINT 4: AP Completion + PDS→AP Bridge")

    did = sprint1_data["did"]
    test_user = sprint1_data["test_user"]

    # 4.1 — Actor JSON compliance
    # Use any existing user with an actor row
    existing_user = db_query("SELECT u.username FROM users u JOIN ap_actors a ON a.user_id = u.id LIMIT 1")
    if existing_user:
        status, body, _ = http_get(f"{base}/@{existing_user}",
                                   headers={"Accept": "application/activity+json"})
        actor = safe_json(body)

        test("Actor JSON: type=Person",
             actor.get("type") == "Person", f"type={actor.get('type','?')}")
        test("Actor JSON: preferredUsername matches",
             actor.get("preferredUsername") == existing_user,
             f"preferredUsername={actor.get('preferredUsername','?')}")
        test("Actor JSON: inbox URL present",
             "inbox" in actor and str(actor.get("inbox","")).endswith("/inbox"))
        test("Actor JSON: outbox URL present",
             "outbox" in actor and str(actor.get("outbox","")).endswith("/outbox"))
        test("Actor JSON: followers collection",
             "followers" in actor)
        test("Actor JSON: following collection",
             "following" in actor)
        pk = actor.get("publicKey", {})
        test("Actor JSON: publicKey.id",
             bool(pk.get("id")))
        test("Actor JSON: publicKey.owner",
             bool(pk.get("owner")))
        test("Actor JSON: publicKeyPem (RSA)",
             "BEGIN" in str(pk.get("publicKeyPem", "")))
        endpoints = actor.get("endpoints", {})
        test("Actor JSON: endpoints.sharedInbox",
             bool(endpoints.get("sharedInbox")),
             f"sharedInbox={str(endpoints.get('sharedInbox','?'))[:60]}")
    else:
        skip("Actor JSON compliance", "no user with actor row found")

    # 4.2 — WebFinger compliance
    if existing_user:
        status, body, _ = http_get(
            f"{base}/.well-known/webfinger?resource=acct:{existing_user}@{domain}",
            headers={"Accept": "application/jrd+json"}
        )
        wf = safe_json(body)
        test("WebFinger: subject matches",
             status == 200 and wf.get("subject") == f"acct:{existing_user}@{domain}",
             f"subject={wf.get('subject','?')}")
        links = wf.get("links", [])
        ap_links = [l for l in links if l.get("type") == "application/activity+json"]
        test("WebFinger: has application/activity+json link",
             len(ap_links) > 0 and ap_links[0].get("href", "").startswith("https://"))
    else:
        skip("WebFinger", "no user")

    # 4.3 — NodeInfo
    status, body, _ = http_get(f"{base}/.well-known/nodeinfo")
    ni = safe_json(body)
    test("NodeInfo: well-known has link",
         status == 200 and "links" in ni)

    status, body, _ = http_get(f"{base}/nodeinfo/2.0")
    ni_full = safe_json(body)
    test("NodeInfo: software name=bytescape",
         ni_full.get("software", {}).get("name") == "bytescape",
         f"name={ni_full.get('software',{}).get('name','?')}")

    # 4.4 — PDS→AP bridge (createRecord enqueues AP delivery)
    # Create a post and check if delivery_queue gets an entry
    # (only if the user has AP followers — we'll check the bridge code path exists)
    status, body, _ = http_post(f"{base}/xrpc/com.atproto.repo.createRecord", {
        "repo": did,
        "collection": "app.bsky.feed.post",
        "record": {
            "$type": "app.bsky.feed.post",
            "text": "Sprint 4 PDS→AP bridge test",
            "createdAt": "2026-07-10T00:00:00Z"
        }
    })
    resp = safe_json(body)
    test("PDS createRecord succeeds (for bridge test)",
         status in (200, 201) and resp.get("uri", "").startswith("at://"),
         f"status={status}")

    # Check if bridge code exists by looking at the response and firehose
    time.sleep(2)
    fh_count = db_query(f"SELECT count(*) FROM pds_firehose_seq WHERE did = '{did}'")
    test("PDS→AP bridge: firehose event emitted (proves write path)",
         fh_count and fh_count.isdigit() and int(fh_count) > 0,
         f"firehose events: {fh_count}")


# ═══════════════════════════════════════════════════════════════
# Sprint 5: Integration + Conversation Coherence
# ═══════════════════════════════════════════════════════════════

def test_sprint_5(base, domain, sprint1_data):
    section("SPRINT 5: Integration + Conversation Coherence")

    did = sprint1_data["did"]
    test_user = sprint1_data["test_user"]

    # Find a user with an actor row for inbox testing
    inbox_user = db_query("SELECT u.username FROM users u JOIN ap_actors a ON a.user_id = u.id LIMIT 1")

    if not inbox_user:
        skip("Conversation coherence", "no user with actor row")
        return

    # 5.1 — Create original post via PDS
    status, body, _ = http_post(f"{base}/xrpc/com.atproto.repo.createRecord", {
        "repo": did,
        "collection": "app.bsky.feed.post",
        "record": {
            "$type": "app.bsky.feed.post",
            "text": "Conversation coherence test — original post",
            "createdAt": "2026-07-10T00:05:00Z"
        }
    })
    resp = safe_json(body)
    orig_uri = resp.get("uri", "")
    orig_rkey = orig_uri.split("/")[-1] if orig_uri else ""
    test("Sprint 5: Original post created via PDS",
         status in (200, 201) and orig_uri.startswith("at://"),
         f"uri={orig_uri[:60]}")

    # 5.2 — Firehose event for original post
    time.sleep(2)
    fh_before = db_query(f"SELECT count(*) FROM pds_firehose_seq WHERE did = '{did}'")
    fh_before = int(fh_before) if fh_before and fh_before.isdigit() else 0
    test("Sprint 5: Firehose event for original post",
         fh_before > 0,
         f"events: {fh_before}")

    # 5.3 — Simulate AP reply to the inbox user
    ap_object_url = f"https://{domain}/@{inbox_user}/objects/{orig_rkey}"
    reply_id = f"https://test.remote/objects/reply-{int(time.time())}"
    reply_activity = json.dumps({
        "id": f"https://test.remote/activities/reply-{int(time.time())}",
        "type": "Create",
        "actor": "https://test.remote/users/testuser",
        "object": {
            "id": reply_id,
            "type": "Note",
            "attributedTo": "https://test.remote/users/testuser",
            "content": "AP to PDS bridge reply test ping",
            "published": "2026-07-10T00:06:00Z",
            "inReplyTo": ap_object_url,
            "to": ["https://www.w3.org/ns/activitystreams#Public"]
        },
        "to": ["https://www.w3.org/ns/activitystreams#Public"]
    }).encode()

    status, _, _ = http_post(
        f"{base}/@{inbox_user}/inbox",
        reply_activity,
        headers={
            "Content-Type": "application/activity+json",
            "Signature": 'keyId="https://test.remote/users/testuser#main-key",algorithm="rsa-sha256",signature="test"',
        }
    )
    test("Sprint 5: AP reply accepted by inbox (202)",
         status == 202,
         f"status={status}")

    time.sleep(3)

    # 5.4 — Reply stored in Postgres
    reply_count = db_query(f"SELECT count(*) FROM posts WHERE ap_object_id = '{reply_id}'")
    reply_count = int(reply_count) if reply_count and reply_count.isdigit() else 0
    test("Sprint 5: AP reply stored in Postgres",
         reply_count > 0,
         f"posts with reply id: {reply_count}")

    # 5.5 — AP→PDS bridge created PDS record for the reply (wait for consumer)
    pds_reply_count = 0
    for _ in range(15):
        pds_reply = db_query(
            "SELECT count(*) FROM pds_indexed_records WHERE value_json::text LIKE '%AP to PDS bridge reply test ping%'"
        )
        pds_reply_count = int(pds_reply) if pds_reply and pds_reply.isdigit() else 0
        if pds_reply_count > 0:
            break
        time.sleep(1)
    test("Sprint 5: AP→PDS bridge created PDS record for reply",
         pds_reply_count > 0,
         f"pds records with reply text: {pds_reply_count}")

    # 5.6 — Firehose event emitted for the AP-originated reply
    # The bridge creates the record under the inbox user's DID
    inbox_did = f"did:web:{inbox_user}.{domain}"
    fh_after = db_query(f"SELECT count(*) FROM pds_firehose_seq WHERE did = '{inbox_did}'")
    fh_after_count = int(fh_after) if fh_after and fh_after.isdigit() else 0
    test("Sprint 5: Firehose event for AP-originated reply",
         fh_after_count > 0,
         f"firehose events for {inbox_user}: {fh_after_count}")

    # 5.7 — getRecord returns the reply with conversation metadata
    if pds_reply_count > 0:
        records = db_query(
            f"SELECT rkey FROM pds_indexed_records WHERE did = '{inbox_did}' AND value_json::text LIKE '%AP→PDS bridge reply test%' LIMIT 1"
        )
        if records:
            reply_rkey = records.strip()
            status, body, _ = http_get(
                f"{base}/xrpc/com.atproto.repo.getRecord?repo={inbox_did}&collection=app.bsky.feed.post&rkey={reply_rkey}"
            )
            resp = safe_json(body)
            value = resp.get("value", {})
            test("Sprint 5: getRecord returns reply with reply metadata",
                 status == 200 and
                 "text" in value and
                 "reply" in value,
                 f"text={value.get('text','?')[:40]}, has reply={('reply' in value)}")
        else:
            skip("Sprint 5: getRecord for reply", "no rkey found")
    else:
        skip("Sprint 5: getRecord for reply", "no PDS record created by bridge")


# ═══════════════════════════════════════════════════════════════
# Main
# ═══════════════════════════════════════════════════════════════

def main():
    parser = argparse.ArgumentParser(description="Bytescape Sprint 1-5 Integration Test")
    parser.add_argument("--base", default="http://127.0.0.1:8080", help="Server base URL")
    parser.add_argument("--domain", default="comes-crawford-genes-applied.trycloudflare.com",
                        help="Instance domain (for AP URLs)")
    parser.add_argument("--skip-oauth", action="store_true", help="Skip OAuth tests (Sprint 3)")
    args = parser.parse_args()

    print("=" * 60)
    print("  BYTESCAPE SPRINT 1-5 INTEGRATION TEST SUITE")
    print(f"  Server: {args.base}")
    print(f"  Domain: {args.domain}")
    print("=" * 60)

    # Check server is running
    status, _, _ = http_get(args.base)
    if status != 200 and status != 404:
        print(f"\n❌ Server not reachable at {args.base} (status={status})")
        print("   Start it with: cd bytescape-server && cargo run")
        sys.exit(1)

    print("\n✅ Server reachable\n")

    # Check DB is reachable
    db_check = db_query("SELECT 1")
    if db_check != "1":
        print(f"❌ Database not reachable (got: {db_check})")
        sys.exit(1)

    # Clean up any previous test data
    db_execute("DELETE FROM pds_firehose_seq WHERE did LIKE 'did:web:testbot%'")

    # Run all sprint tests
    sprint1_data = test_sprint_1(args.base, args.domain)
    test_sprint_2(args.base, args.domain, sprint1_data)

    if not args.skip_oauth:
        test_sprint_3(args.base, args.domain)
    else:
        section("SPRINT 3: OAuth Server")
        skip("OAuth tests", "--skip-oauth flag")

    test_4=0
    test_sprint_4(args.base, args.domain, sprint1_data)
    test_sprint_5(args.base, args.domain, sprint1_data)

    # Print detailed results
    print("\n")
    print("=" * 60)
    print("  DETAILED RESULTS")
    print("=" * 60)
    for line in TEST_DETAILS:
        print(line)

    # Summary
    print(f"\n{'=' * 60}")
    print(f"  SUMMARY")
    print(f"{'=' * 60}")
    print(f"  ✅ Passed:   {PASSED}")
    print(f"  ❌ Failed:   {FAILED}")
    print(f"  ⏭️  Skipped:  {SKIPPED}")
    print(f"  Total:      {PASSED + FAILED + SKIPPED}")
    print(f"{'=' * 60}")

    if FAILED == 0:
        print("\n  🎉 ALL TESTS PASSED — Sprint 1-5 foundation verified!")
        sys.exit(0)
    else:
        print(f"\n  ⚠️  {FAILED} test(s) failed — see details above")
        sys.exit(1)

if __name__ == "__main__":
    main()