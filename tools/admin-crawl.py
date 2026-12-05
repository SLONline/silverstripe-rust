#!/usr/bin/env python3
"""Crawl /admin (GET) as both admin and editor: from every page take the links and data-*url attributes
under admin/, fetch each URL from PHP and Rust with the same role and compare the status and (masked) body; also
try the ajax variant `X-Pjax: CurrentForm` for every page. Writes nothing (GET only, no logout/delete).

Usage: tools/admin-crawl.py <jars> <output> [max URLs per role]
  <jars> – directory with cookie jars ap/ar/ep/er (JARS=<jars> CASES=/dev/null tools/cms-compare.sh)
Output: <output>/report.txt (PHP status, Rust status, body match, role, URL) and the bodies of differences.
"""
import hashlib
import html
import os
import re
import sys
import urllib.error
import urllib.request
from collections import deque

PHP = os.environ["PHP_URL"]
RS = os.environ["RS_URL"]
HOST = os.environ["PHP_HOST"]
UA = os.environ.get("CURL_UA", "curl")
jars_dir, out_dir = sys.argv[1], sys.argv[2]
limit = int(sys.argv[3]) if len(sys.argv) > 3 else 300
os.makedirs(out_dir, exist_ok=True)

SKIP = re.compile(r"logout|/delete|doDelete|/archive$|unpublish|publish$|/revert|/rollback|/restore|batchactions/|/export|/printable|\.(js|css|png|jpe?g|gif|svg|woff2?)(\?|$)", re.I)
URL_ATTR = re.compile(r'''(?:href|data-url[\w-]*|data-schema-url|data-[\w-]*-url)\s*=\s*["']([^"']+)["']''', re.I)
MASKS = [
    (re.compile(r"[0-9a-f]{40}"), "TOKEN"),
    (re.compile(r"SudoModePasswordField-[0-9a-f]{13}"), "SudoModePasswordField-X"),
    (re.compile(r"PHPSESSID=[0-9a-f]{32}"), "PHPSESSID=X"),
    (re.compile(r"[0-9]{2}\\?/[0-9]{2}\\?/[0-9]{4} [0-9]{2}:[0-9]{2}:[0-9]{2}"), "DATETIME"),
    (re.compile(r"Printed at [^<]*"), "Printed at X"),
    (re.compile(r"export-[0-9-]{16}\.csv"), "export-X.csv"),
    (re.compile(r"edit/show/-[0-9]+"), "edit/show/-RANDOM"),
]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


def opener(jar_file):
    """the session cookie of a curl cookie jar, sent as a Cookie header (curl marks HttpOnly cookies
    as "#HttpOnly_<domain>"; the session cookie stays fixed while crawling)"""
    cookies = []
    with open(jar_file) as f:
        for line in f:
            line = line.rstrip("\n")
            if line.startswith("#HttpOnly_"):
                line = line[len("#HttpOnly_"):]
            elif line.startswith("#") or not line.strip():
                continue
            parts = line.split("\t")
            if len(parts) >= 7:
                cookies.append(f"{parts[5]}={parts[6]}")
    op = urllib.request.build_opener(NoRedirect())
    op.cookie = "; ".join(cookies)
    return op


def fetch(op, base, path, headers):
    # session-manager binds the login session to the User-Agent of the login (curl)
    req = urllib.request.Request(base + path, headers={"Host": HOST, "Cookie": op.cookie, "User-Agent": UA, **headers})
    try:
        with op.open(req, timeout=60) as r:
            return r.status, r.read().decode("utf-8", "replace"), r.headers.get("Location", "")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace"), e.headers.get("Location", "")
    except Exception as e:  # timeout, reset
        return 0, str(e), ""


def mask(s):
    for rx, rep in MASKS:
        s = rx.sub(rep, s)
    return s


def links(body):
    out = set()
    for m in URL_ATTR.finditer(body.replace("\\/", "/")):
        u = html.unescape(m.group(1)).strip()
        u = re.sub(r"^https?://[^/]+", "", u)
        if u.startswith("admin/"):
            u = "/" + u
        if not u.startswith("/admin") or "%s" in u or "{" in u or "#" == u[:1]:
            continue
        u = u.split("#")[0]
        if SKIP.search(u):
            continue
        out.add(u)
    return out


report = open(os.path.join(out_dir, "report.txt"), "w")
n_diff = 0
for role in ("admin", "editor"):
    op_p, op_r = opener(os.path.join(jars_dir, role[0] + "p")), opener(os.path.join(jars_dir, role[0] + "r"))
    seen, queue = set(), deque(["/admin/pages", "/admin/assets", "/admin/security", "/admin/reports", "/admin/settings",
                               "/admin/archive", "/admin/myprofile", "/admin"])
    count = 0
    while queue and count < limit:
        path = queue.popleft()
        if path in seen:
            continue
        seen.add(path)
        for variant, hdrs in (("full", {}), ("pjax", {"X-Requested-With": "XMLHttpRequest", "X-Pjax": "CurrentForm"})):
            count += 1
            sp, bp, lp = fetch(op_p, PHP, path, hdrs)
            sr, br, lr = fetch(op_r, RS, path, hdrs)
            mp, mr = mask(bp), mask(br)
            same = sp == sr and mp == mr and re.sub(r"^https?://[^/]+", "", lp) == re.sub(r"^https?://[^/]+", "", lr)
            flag = "OK  " if same else "DIFF"
            report.write(f"{flag} {sp:3} {sr:3} {role:6} {variant:4} {path}\n")
            report.flush()
            if not same:
                n_diff += 1
                h = hashlib.md5(f"{role}{variant}{path}".encode()).hexdigest()[:8]
                with open(os.path.join(out_dir, f"{h}.php"), "w") as f:
                    f.write(f"{path} {role} {variant} {sp} {lp}\n{mp}")
                with open(os.path.join(out_dir, f"{h}.rs"), "w") as f:
                    f.write(f"{path} {role} {variant} {sr} {lr}\n{mr}")
            if variant == "full" and sp == 200:
                for u in sorted(links(bp)):
                    if u not in seen:
                        queue.append(u)
report.close()
print(f"admin-crawl: differences {n_diff}")
