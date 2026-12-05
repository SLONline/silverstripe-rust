#!/usr/bin/env python3
"""Local HTTP server for CheckExternalLinksTask: responds with the status from the path (/404 → 404, /301 → 301 with Location).
Usage: tools/http-status-mock.py <port>"""
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class H(BaseHTTPRequestHandler):
    def do_GET(self):
        seg = self.path.strip('/').split('/')[0].split('?')[0]
        code = int(seg) if seg.isdigit() and 100 <= int(seg) <= 599 else 200
        self.send_response(code)
        if 300 <= code < 400:
            self.send_header('Location', '/200')
        self.send_header('Content-Length', '2')
        self.end_headers()
        self.wfile.write(b'ok')

    do_HEAD = do_GET

    def log_message(self, *a):
        pass


ThreadingHTTPServer(('127.0.0.1', int(sys.argv[1])), H).serve_forever()
