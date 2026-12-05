import json
import os
import time
import urllib.request
import urllib.error
import uuid

BASE = os.environ.get("SMOKE_BASE", "http://127.0.0.1:8050/api")
results = []


def call(method, path, token=None, body=None, raw=None, ctype="application/json", base=None):
    url = (base or BASE) + path
    data = None
    headers = {}
    if raw is not None:
        data = raw
        headers["Content-Type"] = ctype
    elif body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            payload = r.read()
            try:
                return r.status, json.loads(payload)
            except Exception:
                return r.status, payload[:200]
    except urllib.error.HTTPError as e:
        payload = e.read()
        try:
            return e.code, json.loads(payload)
        except Exception:
            return e.code, payload[:200]


def check(name, cond, detail=""):
    results.append((name, bool(cond), detail))
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else f"  -> {detail}"))


def login(username):
    status, body = call("POST", "/auth/ldap/login", body={"username": username, "password": "devpass"})
    return status, body


def multipart(fields, files):
    boundary = "----cadence" + uuid.uuid4().hex
    parts = []
    for k, v in fields.items():
        parts.append(f"--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n".encode())
    for k, (fname, content, ctype) in files.items():
        parts.append(
            f"--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"; filename=\"{fname}\"\r\nContent-Type: {ctype}\r\n\r\n".encode()
            + content
            + b"\r\n"
        )
    parts.append(f"--{boundary}--\r\n".encode())
    return b"".join(parts), f"multipart/form-data; boundary={boundary}"


status, body = call("GET", "/auth/ldap/config")
check("ldap config enabled", status == 200 and body.get("enabled") is True, body)

status, body = login("admin@jswshakti.in")
check("admin dev login", status == 200 and body.get("role") == "admin" and body.get("token"), body)
admin = body.get("token")

status, body = call("GET", "/me", token=admin)
check("GET /me", status == 200 and body.get("role") == "admin", body)

status, body = call("GET", "/users", token=admin)
check("GET /users (admin)", status == 200 and len(body.get("users", [])) >= 1, body)

status, body = call("GET", "/qa-forms", token=admin)
check("seeded QA forms", status == 200 and len(body) == 3, status)

status, body = call("GET", "/dashboard", token=admin)
check(
    "dashboard kpis",
    status == 200 and body["kpis"]["evaluated"] == 5 and body["kpis"]["articles"] == 4,
    body.get("kpis") if status == 200 else body,
)

status, body = call("GET", "/kb/articles", token=admin)
check("seeded articles", status == 200 and len(body) == 4, status)
status, body = call("GET", "/kb/categories", token=admin)
check("kb categories", status == 200 and "Refunds" in body, body)
status, body = call("GET", "/kb/articles/kb-refund", token=admin)
check("article detail + view count", status == 200 and body.get("views", 0) >= 1, status)

status, body = call("GET", "/public/kb", base=BASE)
check("public kb hides non self-service", status == 200 and len(body) == 3, len(body) if status == 200 else body)

status, body = call("GET", "/qa-ops/policies", token=admin)
check("default sampling policy", status == 200 and body and body[0]["id"] == "policy-monthly-coverage", status)

status, body = call("POST", "/qa-ops/sample", token=admin, body={"policy_id": "policy-monthly-coverage"})
check("run sampling creates assignments", status == 200 and body["created"] >= 1, body)
first_assignment = body["assignments"][0]["id"] if status == 200 and body.get("assignments") else None

if first_assignment:
    status, body = call("PATCH", f"/qa-ops/assignments/{first_assignment}", token=admin,
                        body={"status": "completed", "outcome": "confirmed", "note": "looks fine"})
    check("complete assignment (SLA)", status == 200 and body.get("sla") == "met", body)

status, body = call("GET", "/qa-ops/overview", token=admin)
check("qa overview coverage", status == 200 and body["kpis"]["assigned"] >= 1, body["kpis"] if status == 200 else body)

status, body = call("POST", "/qa-ops/sample", token=admin, body={"policy_id": "policy-monthly-coverage"})
check("sampling does not re-assign", status == 200 and body["created"] == 0, body.get("created") if status == 200 else body)

payload, ctype = multipart(
    {"channel": "voice", "form_id": "form-voice", "agent_name": "Priya Sharma",
     "customer_name": "Test Customer", "transcript": "Agent: This call may be recorded. Customer: I need a refund."},
    {},
)
status, body = call("POST", "/interactions", token=admin, raw=payload, ctype=ctype)
iid = body.get("id") if status == 200 else None
check("create interaction", status == 200 and iid, body)

if iid:
    scored = None
    for _ in range(20):
        time.sleep(0.4)
        s, b = call("GET", f"/interactions/{iid}", token=admin)
        if s == 200 and b.get("status") == "scored":
            scored = b
            break
    check("interaction scored", scored is not None and "overall_score" in (scored or {}),
          (scored or {}).get("status"))

status, body = call("POST", "/kb/articles", token=admin, body={
    "title": "Test article", "category": "Refunds", "summary": "s", "content": "c",
    "tags": ["t"], "review_note": "created in smoke test"})
aid = body.get("id") if status == 200 else None
check("create article draft", status == 200 and body.get("status") == "draft" and body.get("version") == 1, body)

if aid:
    s1, b1 = call("POST", f"/kb/articles/{aid}/submit", token=admin, body={})
    check("submit for review", s1 == 200 and b1.get("status") == "in_review", b1)
    s2, b2 = call("POST", f"/kb/articles/{aid}/approve", token=admin, body={})
    check("approve article", s2 == 200 and b2.get("status") == "approved", b2)
    s3, b3 = call("POST", f"/kb/articles/{aid}/publish", token=admin, body={})
    check("publish article", s3 == 200 and b3.get("status") == "published", b3)
    s4, b4 = call("POST", f"/kb/articles/{aid}/feedback", token=admin, body={"helpful": True})
    check("article feedback", s4 == 200 and b4.get("helpful_count") == 1, b4)
    s5, b5 = call("GET", f"/kb/articles/{aid}/versions", token=admin)
    check("article version snapshots", s5 == 200 and len(b5) >= 2, len(b5) if s5 == 200 else b5)
    s6, b6 = call("GET", f"/kb/articles/{aid}/audit", token=admin)
    check("article audit trail", s6 == 200 and len(b6) >= 4, len(b6) if s6 == 200 else b6)
    s7, b7 = call("POST", f"/kb/articles/{aid}/archive", token=admin, body={})
    check("archive article", s7 == 200 and b7.get("status") == "archived", b7)

status, body = call("GET", "/trees", token=admin)
tree_id = body[0]["id"] if status == 200 and body else None
check("seeded decision tree", status == 200 and tree_id == "tree-refund", status)

status, body = call("POST", "/trees/generate", token=admin, body={"title": "Test", "sop": "Take a refund request and verify the customer before refunding."})
check("generate tree", status == 200 and body.get("nodes"), body.get("detail") if status != 200 else "ok")

status, body = call("GET", "/courses", token=admin)
check("seeded course", status == 200 and body and body[0]["id"] == "course-onboarding", status)
status, body = call("POST", "/courses/course-onboarding/attempt", token=admin, body={"answers": [1, 1, 0, 2]})
check("course attempt scoring", status == 200 and body.get("score") == 100 and body.get("passed") is True, body)

status, body = call("POST", "/coaching", token=admin, body={"agent_name": "Priya Sharma", "focus": "Tone", "action_items": [{"text": "Listen back"}, {"text": "Practice"}]})
coaching_id = body.get("id") if status == 200 else None
check("create coaching", status == 200, body)
if coaching_id:
    status, body = call("PATCH", f"/coaching/{coaching_id}/items/0", token=admin, body={"done": True})
    check("toggle coaching item", status == 200 and body["action_items"][0]["done"] is True, body)

status, body = call("POST", "/calibrations", token=admin, body={"interaction_id": "sample-1", "participant_ids": ["ldap_x"]})
check("calibration rejects unknown participant", status == 400, body)
status, me_id = call("GET", "/me", token=admin)
status, body = call("POST", "/calibrations", token=admin,
                    body={"interaction_id": "sample-1", "participant_ids": [me_id["user_id"]]})
cal_id = body.get("id") if status == 200 else None
check("create calibration", status == 200 and cal_id, body)
if cal_id:
    crit = [{"id": c["id"], "score": (100 if c["type"] == "binary" else c["ai_score"]), "note": ""}
            for c in body["criteria"]]
    status, body = call("POST", f"/calibrations/{cal_id}/score", token=admin, body={"criteria": crit})
    check("calibration scoring", status == 200 and body.get("submitted") is True, body)
    status, body = call("POST", f"/calibrations/{cal_id}/close", token=admin,
                        body={"criteria": crit, "note": "agreed", "apply_to_interaction": False})
    check("close calibration", status == 200 and body.get("status") == "closed", body)

status, body = call("GET", "/digest/preview", token=admin)
check("digest preview", status == 200 and "stats" in body and "html" in body, status)
status, body = call("GET", "/digest/logs", token=admin)
check("digest logs", status == 200, status)
status, body = call("GET", "/integrations", token=admin)
check("integrations config", status == 200 and body["ldap"]["enabled"] is True and "smtp" in body, body)

status, body = call("GET", "/qa-ops/score-history/sample-1", token=admin)
check("score history endpoint", status == 200, status)

status, body = login("agent.person@jswshakti.in")
agent = body.get("token")
check("non-admin dev login", status == 200 and body.get("role") == "agent", body.get("role"))
status, body = call("GET", "/users", token=agent)
check("agent blocked from /users", status == 403, status)
status, body = call("GET", "/me")
check("unauthenticated /me is 401", status == 401, status)
status, body = call("POST", "/users", token=agent, body={"name": "x", "email": "x@y.z"})
check("agent cannot create users", status == 403, status)
status, body = call("POST", "/users", token=admin, body={"name": "Local Agent", "email": "local.agent@jswshakti.in",
                                                         "role": "agent", "password": "secret123"})
check("admin creates local user", status == 200 and body.get("has_password") is True, body)
created_user = body.get("user_id") if status == 200 else None
if created_user:
    status, body = call("POST", "/auth/ldap/login", body={"username": "local.agent@jswshakti.in", "password": "secret123"})
    check("local password login", status == 200 and body.get("role") == "agent", body)
    status, body = call("DELETE", f"/users/{created_user}", token=admin)
    check("delete local user", status == 200, body)

status, body = call("GET", "/kb/articles/nope", token=admin)
check("unknown article 404", status == 404, status)

# multipart: audio upload path
payload, ctype = multipart({"channel": "voice", "form_id": "form-voice", "agent_name": "Rahul Verma"},
                           {"file": ("call.wav", b"RIFF" + b"\x00" * 2048, "audio/wav")})
status, body = call("POST", "/interactions", token=admin, raw=payload, ctype=ctype)
audio_id = body.get("id") if status == 200 else None
check("upload audio interaction", status == 200 and audio_id and body.get("source") == "audio", body)
if audio_id:
    scored = None
    for _ in range(20):
        time.sleep(0.4)
        s, b = call("GET", f"/interactions/{audio_id}", token=admin)
        if s == 200 and b.get("status") in ("scored", "failed"):
            scored = b
            break
    check("audio interaction transcribed + scored",
          (scored or {}).get("status") == "scored" and (scored or {}).get("segments"),
          (scored or {}).get("status"))

# bulk spreadsheet import
csv_body = "channel,agent_name,transcript\nchat,Anita Desai,Agent: hello\nemail,Rahul Verma,Agent: hi\n".encode()
payload, ctype = multipart({"form_id": "form-chat"}, {"file": ("rows.csv", csv_body, "text/csv")})
status, body = call("POST", "/interactions/bulk-sheet", token=admin, raw=payload, ctype=ctype)
check("bulk CSV import", status == 200 and body.get("created") == 2 and not body.get("errors"), body)

# endpoints that must not answer without a session
for method, path in [("GET", "/qa-forms"), ("GET", "/trees"), ("GET", "/trees/tree-refund"),
                     ("POST", "/trees/tree-refund/run"), ("GET", "/kb/categories")]:
    status, body = call(method, path)
    check(f"{method} {path} needs a login", status == 401, status)

# recordings are kept in object storage and can be played back
status, body = call("GET", f"/interactions/{audio_id}", token=admin)
check("recording stored", status == 200 and body.get("audio_path") and not body.get("audio_error"), body)
status, body = call("GET", f"/interactions/{audio_id}/audio", token=admin)
check("recording plays back", status == 200 and body[:4] == b"RIFF", (status, body))

# audit form: attachments
payload, ctype = multipart({}, {"file": ("Proof \u00e9.PDF", b"%PDF-1.4 proof", "application/pdf")})
status, attachment = call("POST", "/qa-ops/audits/attachments", token=admin, raw=payload, ctype=ctype)
check("attachment upload", status == 200 and attachment.get("file_id", "").endswith(".pdf"), attachment)
status, body = call("GET", f"/qa-ops/audits/attachments/{attachment.get('file_id')}", token=admin)
check("attachment download", status == 200 and body == b"%PDF-1.4 proof", (status, body))
status, _ = call("GET", f"/qa-ops/audits/attachments/{attachment.get('file_id')}", token=agent)
check("agents cannot download attachments", status == 403, status)
status, _ = call("GET", "/qa-ops/audits/attachments/..%2Frecordings%2Fx.wav", token=admin)
check("attachment path traversal refused", status == 404, status)

# audit form: scoring, agent link and coaching
sections = [
    {"id": "m", "title": "Details", "kind": "metadata", "fields": []},
    {"id": "s", "title": "Quality", "kind": "scoring", "questions": [
        {"id": "a", "parameter": "Greeting", "domain": "Quality", "weight": 1},
        {"id": "b", "parameter": "Accuracy", "domain": "Quality", "weight": 3, "scoring_options": "5:100, 4:80, 1:20, NA:na"},
    ]},
]
status, form = call("POST", "/qa-forms", token=admin, body={"name": "Smoke audit", "form_id": f"SMOKE_{uuid.uuid4().hex[:8]}", "sections": sections})
check("create audit form", status == 200, form)
agent_email = "agent.person@jswshakti.in"


def audit(a, b, **extra):
    return {"Form Id": form["id"], "Agentid": agent_email.upper(), "Agentname": "Agent Person",
            "section_b": {"proof": attachment},
            "section_answers": [{"id": "a", "option": a}, {"id": "b", "option": b, "reason": "SOP Gap"}], **extra}


status, body = call("POST", "/qa-ops/audits", token=admin, body=audit("NA", "NA"))
check("untouched audit rejected", status == 400, body)
status, body = call("POST", "/qa-ops/audits", token=admin, body=audit("Yes", "5", **{"Form Id": "nope"}))
check("unknown form rejected", status == 400, body)
status, body = call("POST", "/qa-ops/audits", token=admin, body=audit(
    "No", "4", **{"Audit Score": "100", "audit_score": 100, "Created By": "Somebody Else", "Audit Id": "forged"}))
check("server calculates the score", status == 200 and body.get("audit_score") == 60 and body.get("Audit Score") == "60", body)
check("identity fields cannot be forged", status == 200 and body["Audit Id"] != "forged" and body["Created By"] != "Somebody Else", body)
check("attachment kept with the audit", status == 200 and body["section_b"]["proof"]["file_id"] == attachment.get("file_id"), body)
audit_id = body.get("id")

status, body = call("GET", f"/interactions/{audit_id}", token=agent)
check("agent sees own audit", status == 200 and body.get("overall_score") == 60 and len(body.get("criteria_results", [])) == 2, body)


def agent_session():
    s, rows = call("GET", "/coaching", token=agent)
    return next((r for r in rows if r.get("interaction_id") == audit_id), None) if s == 200 else None


session = agent_session()
check("agent sees the coaching session", session is not None, session)
check("coaching session is complete", session and all(isinstance(session.get(k), list) for k in ("action_items", "article_ids", "course_ids"))
      and session.get("focus") and session.get("status") == "scheduled", session)
if session:
    status, body = call("PUT", f"/coaching/{session['id']}", token=admin, body=session)
    check("coaching session can be edited", status == 200, body)

status, body = call("PUT", f"/qa-ops/audits/{audit_id}", token=admin, body=audit("Yes", "5", **{"Audit Score": "1"}))
check("audit update rescored", status == 200 and body.get("audit_score") == 100 and body.get("id") == audit_id, body)
status, body = call("GET", f"/interactions/{audit_id}", token=agent)
check("interaction follows the update", status == 200 and body.get("overall_score") == 100, body)

# performance: bottom quartile (BQ) report, team leads and monthly snapshots
status, _ = call("GET", "/performance/bq?form_id=form-voice&month=2026-11", token=agent)
check("agents cannot open the BQ report", status == 403, status)
tag = uuid.uuid4().hex[:6]
status, bq_form = call("POST", "/qa-forms", token=admin, body={"name": "BQ smoke", "form_id": f"BQ_{tag}", "sections": [
    {"id": "s", "title": "Quality", "kind": "scoring", "questions": [
        {"id": "q", "parameter": "Overall", "domain": "Quality", "weight": 1, "scoring_options": "A:100, B:90, C:80, D:70, E:60"}]}]})
check("create BQ form", status == 200, bq_form)


def make_user(name, role, password=None):
    body = {"name": name, "email": f"{name.lower().replace(' ', '.')}.{tag}@jswshakti.in", "role": role}
    if password:
        body["password"] = password
    s, u = call("POST", "/users", token=admin, body=body)
    return u if s == 200 else {}


bq_agents = {letter: make_user(f"BQ {letter}", "agent") for letter in "ABCDEF"}
lead = make_user("BQ Lead", "team_lead", password="Lead-pass-123")
check("BQ users created", all(u.get("user_id") for u in bq_agents.values()) and lead.get("user_id"), lead)
for letter, user in bq_agents.items():
    for _ in range(2 if letter == "F" else 5):
        call("POST", "/qa-ops/audits", token=admin, body={"Form Id": bq_form.get("id"), "Agentid": user.get("email"),
             "Agentname": user.get("name"), "section_answers": [{"id": "q", "option": letter if letter != "F" else "E"}]})
call("POST", "/qa-ops/audits", token=admin, body={"Form Id": bq_form.get("id"), "Agentid": "nobody@example.test",
     "Agentname": "Nobody", "section_answers": [{"id": "q", "option": "A"}]})

status, body = call("PATCH", f"/users/{bq_agents['A']['user_id']}/team-lead", token=admin, body={"team_lead_id": bq_agents["B"]["user_id"]})
check("an agent cannot be a team lead", status == 400, body)
status, body = call("PATCH", f"/users/{lead['user_id']}/team-lead", token=admin, body={"team_lead_id": lead["user_id"]})
check("nobody leads themselves", status == 400, body)
status, _ = call("PATCH", f"/users/{bq_agents['D']['user_id']}/team-lead", token=agent, body={"team_lead_id": lead["user_id"]})
check("only admins set team leads", status == 403, status)
for letter in "DE":
    status, body = call("PATCH", f"/users/{bq_agents[letter]['user_id']}/team-lead", token=admin, body={"team_lead_id": lead["user_id"]})
check("admin sets a team lead", status == 200 and body.get("team_lead_source") == "manual", body)

month = time.strftime("%Y-%m", time.gmtime(time.time() + 330 * 60))
status, report = call("GET", f"/performance/bq?form_id={bq_form.get('id')}&month={month}", token=admin)
ranks = {a["agent_id"]: a for a in report.get("agents", [])} if status == 200 else {}
by = lambda letter: ranks.get(bq_agents[letter]["user_id"], {})
check("BQ report ranks agents", status == 200 and report.get("ranked") == 5 and report.get("bq_count") == 2 and report.get("cutoff") == 70, report)
check("bottom quarter flagged", by("E").get("bq") and by("D").get("bq") and not by("C").get("bq") and by("A").get("rank") == 1, ranks)
check("too few audits not ranked", by("F").get("rank") is None and by("F").get("audits") == 2, by("F"))
check("unlinked audits counted", report.get("unlinked_audits") == 1 and report.get("frozen") is False, report)
status, body = call("POST", "/performance/bq/snapshots", token=admin, body={"form_id": bq_form.get("id"), "month": month})
check("running month cannot be frozen", status == 400, body)

_, lead_login = call("POST", "/auth/ldap/login", body={"username": lead["email"], "password": "Lead-pass-123"})
lead_token = lead_login.get("token")
status, team_report = call("GET", f"/performance/bq?form_id={bq_form.get('id')}&month={month}", token=lead_token)
team_ids = sorted(a["agent_id"] for a in team_report.get("agents", [])) if status == 200 else []
check("team lead sees only their team", status == 200 and team_report.get("scope") == "team"
      and team_ids == sorted([bq_agents["D"]["user_id"], bq_agents["E"]["user_id"]]) and team_report.get("ranked") == 5, team_report)
status, _ = call("POST", "/performance/bq/snapshots", token=lead_token, body={"form_id": bq_form.get("id"), "month": "2026-01"})
check("team leads cannot freeze", status == 403, status)

prev = time.strftime("%Y-%m", time.gmtime(time.time() + 330 * 60 - 40 * 86400))
status, snap = call("POST", "/performance/bq/snapshots", token=admin, body={"form_id": bq_form.get("id"), "month": prev})
check("finished month frozen", status == 200 and snap.get("taken_by_name") and snap.get("trigger") == "manual", snap)
status, body = call("POST", "/performance/bq/snapshots", token=admin, body={"form_id": bq_form.get("id"), "month": prev})
check("month frozen only once", status == 409, body)
status, body = call("GET", f"/performance/bq?form_id={bq_form.get('id')}&month={prev}", token=admin)
check("frozen month served from snapshot", status == 200 and body.get("frozen") is True and body.get("complete_month") is True, body)
status, body = call("GET", "/performance/bq/snapshots", token=admin)
check("snapshots listed", status == 200 and any(r.get("month") == prev for r in body), body)
status, _ = call("POST", "/cron/bq-snapshot")
check("cron needs the secret", status == 401, status)
status, body = call("GET", f"/performance/bq?form_id={bq_form.get('id')}&month=2026-13", token=admin)
check("bad month rejected", status == 400, body)

passed = sum(1 for _, ok, _ in results if ok)
print(f"\n{passed}/{len(results)} checks passed")
