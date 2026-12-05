#!/usr/bin/env python3
"""Crawl the frontend (GET) as anonymous, editor and admin: all pages from the DB (draft, live and archived
by their latest version) and the links on them, each in the views without a parameter, ?stage=Stage, ?stage=Live and
?archiveDate=<date> (before the first version, in the middle, after the last). Fetch each URL from PHP and Rust with the same
role and compare the status, Location and (masked) body. Writes nothing (no /admin, /Security, files).

Usage: tools/front-crawl.py <jars> <output> [max URLs per role]
  <jars> – directory with cookie jars ap/ar/ep/er (JARS=<jars> CASES=/dev/null tools/cms-compare.sh)
Output: <output>/report.txt (OK/DIFF, PHP status, Rust status, role, URL) and the bodies of differences.
"""
import hashlib
import html
import os
import re
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from collections import deque

PHP = os.environ["PHP_URL"]
RS = os.environ["RS_URL"]
HOST = os.environ["PHP_HOST"]
DB = os.environ["TEST_DB"]
UA = os.environ.get("CURL_UA", "curl")
MYSQL = ["/usr/local/opt/mysql@8.0/bin/mysql", "-uroot", "-proot", "-N", "-B", DB]
jars_dir, out_dir = sys.argv[1], sys.argv[2]
limit = int(sys.argv[3]) if len(sys.argv) > 3 else 2000
os.makedirs(out_dir, exist_ok=True)

SKIP = re.compile(r"^/(admin|Security|dev|_resources|assets|graphql)(/|$)|logout|\.(js|css|png|jpe?g|gif|svg|webp|ico|pdf|zip|txt|xml|woff2?)(\?|$)", re.I)
URL_ATTR = re.compile(r'''(?:href|action)\s*=\s*["']([^"']+)["']''', re.I)
MASKS = [
    (re.compile(r"[0-9a-f]{40}"), "TOKEN"),
    (re.compile(r"PHPSESSID=[0-9a-f]{32}"), "PHPSESSID=X"),
    (re.compile(r"SudoModePasswordField-[0-9a-f]{13}"), "SudoModePasswordField-X"),
]


def sql(q):
    out = subprocess.run(MYSQL + ["-e", q], capture_output=True, text=True).stdout
    return [line.split("\t") for line in out.splitlines() if line]


def page_paths():
    """the Link() path of every page: draft and live rows, and the latest version of an archived one"""
    rows = {}
    for table in ("SiteTree_Live", "SiteTree"):
        for i, seg, parent in sql(f"SELECT ID, URLSegment, ParentID FROM {table}"):
            rows[int(i)] = (seg, int(parent))
    for i, seg, parent in sql(
        "SELECT v.RecordID, v.URLSegment, v.ParentID FROM SiteTree_Versions v JOIN "
        "(SELECT RecordID, MAX(Version) m FROM SiteTree_Versions GROUP BY RecordID) l ON l.RecordID = v.RecordID AND l.m = v.Version"
    ):
        rows.setdefault(int(i), (seg, int(parent)))
    paths = set()
    for i in rows:
        parts, cur, seen = [], i, set()
        while cur and cur in rows and cur not in seen:
            seen.add(cur)
            parts.insert(0, rows[cur][0])
            cur = rows[cur][1]
        paths.add("/" + "/".join(parts))
        paths.add("/" + "/".join(parts) + "/")
    return sorted(paths)


def archive_dates():
    (lo, hi), = sql("SELECT MIN(LastEdited), MAX(LastEdited) FROM SiteTree_Versions")
    mid, = sql(f"SELECT FROM_UNIXTIME((UNIX_TIMESTAMP('{lo}') + UNIX_TIMESTAMP('{hi}')) DIV 2)")[0]
    return ["2000-01-01 00:00:00", mid, hi]


VARIANTS = [""] + ["stage=Stage", "stage=Live"] + [f"archiveDate={urllib.parse.quote(d)}" for d in archive_dates()]


def cookie_header(jar_file):
    """the cookies of a curl jar (curl marks HttpOnly cookies as "#HttpOnly_<domain>")"""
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
    return "; ".join(cookies)


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a, **k):
        return None


OPENER = urllib.request.build_opener(NoRedirect())


def fetch(base, path, cookie):
    headers = {"Host": HOST, "User-Agent": UA}
    if cookie:
        headers["Cookie"] = cookie
    try:
        with OPENER.open(urllib.request.Request(base + path, headers=headers), timeout=60) as r:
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
    for m in URL_ATTR.finditer(body):
        u = html.unescape(m.group(1)).strip()
        u = re.sub(r"^https?://" + re.escape(HOST), "", u)
        if not u.startswith("/") or u.startswith("//"):
            continue
        u = u.split("#")[0]
        if not SKIP.search(u):
            out.add(u)
    return out


def with_variant(path, variant):
    if not variant:
        return path
    return path + ("&" if "?" in path else "?") + variant


# the jars must hold live sessions (a later login of the same member elsewhere ends them)
for role in ("editor", "admin"):
    for base, jar in ((PHP, "p"), (RS, "r")):
        status = fetch(base, "/admin/pages", cookie_header(os.path.join(jars_dir, role[0] + jar)))[0]
        if status != 200:
            sys.exit(f"front-crawl: {role} is not logged in on {base} (/admin/pages {status})")

report = open(os.path.join(out_dir, "report.txt"), "w")
n_diff = 0
seeds = page_paths()
for role in ("anon", "editor", "admin"):
    cookies = ("", "") if role == "anon" else (cookie_header(os.path.join(jars_dir, role[0] + "p")), cookie_header(os.path.join(jars_dir, role[0] + "r")))
    seen, queue, count = set(), deque(["/"] + seeds), 0
    while queue and count < limit:
        path = queue.popleft()
        if path in seen:
            continue
        seen.add(path)
        # the stage variants of a URL that has none of its own
        variants = VARIANTS if not re.search(r"[?&](stage|archiveDate)=", path) else [""]
        for variant in variants:
            url = with_variant(path, variant)
            count += 1
            sp, bp, lp = fetch(PHP, url, cookies[0])
            sr, br, lr = fetch(RS, url, cookies[1])
            same = sp == sr and mask(bp) == mask(br) and re.sub(r"^https?://[^/]+", "", lp) == re.sub(r"^https?://[^/]+", "", lr)
            report.write(f"{'OK  ' if same else 'DIFF'} {sp:3} {sr:3} {role:6} {url}\n")
            report.flush()
            if not same:
                n_diff += 1
                h = hashlib.md5(f"{role}{url}".encode()).hexdigest()[:8]
                with open(os.path.join(out_dir, f"{h}.php"), "w") as f:
                    f.write(f"{url} {role} {sp} {lp}\n{mask(bp)}")
                with open(os.path.join(out_dir, f"{h}.rs"), "w") as f:
                    f.write(f"{url} {role} {sr} {lr}\n{mask(br)}")
            if variant == "" and sp == 200:
                for u in sorted(links(bp)):
                    if u not in seen:
                        queue.append(u)
report.close()
print(f"front-crawl: differences {n_diff}")
