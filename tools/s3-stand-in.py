#!/usr/bin/env python3
"""A local stand-in for the part of the S3 API scripts/publish-world.sh uses, for its test
(tools/test-publish-world.sh). Standard library only; never for real data.

    s3-stand-in.py PORT DIR BUCKET ACCESS_KEY SECRET_KEY REGION

- Path-style requests to /BUCKET/KEY and /BUCKET?list-type=2: the SigV4 signature is
  checked (AWS4-HMAC-SHA256, the key and region given), and on PUT the
  x-amz-content-sha256 header against the body. PUT keeps the body, its Cache-Control and
  its MD5 as the ETag. Listings come five keys a page, so paging is exercised (DIR/page
  holds another page size, if present); ETags are quoted as Scaleway quotes them (&#34;).
- /public/KEY: anyone reads (GET), with the Cache-Control and ETag it was put with.
- The objects are kept under DIR; PUTs are logged in order to DIR/put.log.
- DIR/damage holds a key (if present): that object is read back with one byte changed.
"""
import hashlib
import hmac
import json
import os
import sys
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT, DIR, BUCKET, ACCESS, SECRET, REGION = sys.argv[1:7]
PORT = int(PORT)
PAGE = 5
STORE = os.path.join(DIR, "objects")
os.makedirs(STORE, exist_ok=True)


def path_of(key):
    p = os.path.normpath(os.path.join(STORE, key))
    if not p.startswith(STORE + os.sep):
        raise ValueError(key)
    return p


def sign_ok(h, method, raw_path, raw_query):
    auth = h.get("Authorization", "")
    if not auth.startswith("AWS4-HMAC-SHA256 "):
        return "no SigV4 Authorization"
    fields = dict(f.strip().split("=", 1) for f in auth[len("AWS4-HMAC-SHA256 "):].split(","))
    cred = fields["Credential"].split("/")
    if cred[0] != ACCESS or cred[2] != REGION or cred[3] != "s3":
        return "wrong credential scope %s" % fields["Credential"]
    signed = fields["SignedHeaders"].split(";")
    for need in ("host", "x-amz-date", "x-amz-content-sha256"):
        if need not in signed:
            return "%s not signed" % need
    q = []
    for part in [p for p in raw_query.split("&") if p]:
        k, _, v = part.partition("=")
        k, v = urllib.parse.unquote(k), urllib.parse.unquote(v)
        q.append((urllib.parse.quote(k, safe="-_.~"), urllib.parse.quote(v, safe="-_.~")))
    canonical = "\n".join([
        method,
        raw_path,
        "&".join("%s=%s" % kv for kv in sorted(q)),
        "".join("%s:%s\n" % (n, " ".join((h.get(n) or "").split())) for n in signed),
        ";".join(signed),
        h.get("x-amz-content-sha256", ""),
    ])
    date = h.get("x-amz-date", "")
    scope = "/".join(cred[1:])
    to_sign = "\n".join(["AWS4-HMAC-SHA256", date, scope, hashlib.sha256(canonical.encode()).hexdigest()])
    k = ("AWS4" + SECRET).encode()
    for part in cred[1:]:
        k = hmac.new(k, part.encode(), hashlib.sha256).digest()
    want = hmac.new(k, to_sign.encode(), hashlib.sha256).hexdigest()
    return None if hmac.compare_digest(want, fields["Signature"]) else "signature mismatch"


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def reply(self, code, body=b"", headers=()):
        self.send_response(code)
        for k, v in headers:
            self.send_header(k, v)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def split(self):
        raw_path, _, raw_query = self.path.partition("?")
        return raw_path, raw_query

    def authorised(self, method, body=None):
        raw_path, raw_query = self.split()
        why = sign_ok(self.headers, method, raw_path, raw_query)
        if why is None and body is not None and hashlib.sha256(body).hexdigest() != self.headers.get("x-amz-content-sha256"):
            why = "x-amz-content-sha256 is not the body's"
        if why:
            self.reply(403, ("<Error><Code>AccessDenied</Code><Message>%s</Message></Error>" % why).encode())
            return False
        return True

    def do_PUT(self):
        n = int(self.headers.get("Content-Length", "0"))
        body = self.rfile.read(n)
        raw_path, _ = self.split()
        if not raw_path.startswith("/%s/" % BUCKET):
            return self.reply(404)
        if not self.authorised("PUT", body):
            return
        key = urllib.parse.unquote(raw_path[len(BUCKET) + 2:])
        p = path_of(key)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(body)
        with open(p + ".meta", "w") as f:
            json.dump({"cache_control": self.headers.get("Cache-Control", ""), "etag": hashlib.md5(body).hexdigest(), "class": self.headers.get("x-amz-storage-class", "STANDARD")}, f)
        with open(os.path.join(DIR, "put.log"), "a") as f:
            f.write(key + "\n")
        self.reply(200, headers=[("ETag", '"%s"' % hashlib.md5(body).hexdigest())])

    def do_GET(self):
        raw_path, raw_query = self.split()
        if raw_path.startswith("/public/"):
            key = urllib.parse.unquote(raw_path[len("/public/"):])
            p = path_of(key)
            if not os.path.isfile(p):
                return self.reply(404)
            body = bytearray(open(p, "rb").read())
            meta = json.load(open(p + ".meta"))
            damage = os.path.join(DIR, "damage")
            if os.path.isfile(damage) and open(damage).read().strip() == key and body:
                body[len(body) // 2] ^= 1
            return self.reply(200, bytes(body), [("Cache-Control", meta["cache_control"]), ("ETag", '"%s"' % meta["etag"])])
        if raw_path not in ("/%s" % BUCKET, "/%s/" % BUCKET):
            return self.reply(404)
        if not self.authorised("GET"):
            return
        q = dict(urllib.parse.parse_qsl(raw_query))
        if q.get("list-type") != "2":
            return self.reply(400)
        keys = []
        for root, _, files in os.walk(STORE):
            for name in files:
                if not name.endswith(".meta"):
                    keys.append(os.path.relpath(os.path.join(root, name), STORE).replace(os.sep, "/"))
        keys = sorted(k for k in keys if k.startswith(q.get("prefix", "")))
        start = int(q.get("continuation-token", "0") or 0)
        size = int(open(os.path.join(DIR, "page")).read()) if os.path.isfile(os.path.join(DIR, "page")) else PAGE
        page = keys[start:start + size]
        items = []
        for k in page:
            p = path_of(k)
            meta = json.load(open(p + ".meta"))
            items.append("<Contents><Key>%s</Key><LastModified>2026-12-20T00:00:00.000Z</LastModified><ETag>&#34;%s&#34;</ETag><Size>%d</Size><StorageClass>STANDARD</StorageClass></Contents>" % (k, meta["etag"], os.path.getsize(p)))
        more = start + size < len(keys)
        xml = '<?xml version="1.0" encoding="UTF-8"?>\n<ListBucketResult><Name>%s</Name><KeyCount>%d</KeyCount><IsTruncated>%s</IsTruncated>%s%s</ListBucketResult>' % (
            BUCKET, len(page), "true" if more else "false", "".join(items),
            "<NextContinuationToken>%d</NextContinuationToken>" % (start + size) if more else "")
        self.reply(200, xml.encode(), [("Content-Type", "application/xml")])


ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
