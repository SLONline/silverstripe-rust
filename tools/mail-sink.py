#!/usr/bin/env python3
"""Local SMTP server that forwards nothing: stores every message in a directory as NNNN.eml.
Usage: tools/mail-sink.py <port> <directory>  (MAILER_DSN=smtp://127.0.0.1:<port>)"""
import asyncore, os, smtpd, sys, warnings

warnings.filterwarnings("ignore", category=DeprecationWarning)
port, out = int(sys.argv[1]), sys.argv[2]
os.makedirs(out, exist_ok=True)


class Sink(smtpd.SMTPServer):
    def process_message(self, peer, mailfrom, rcpttos, data, **kw):
        n = len([f for f in os.listdir(out) if f.endswith(".eml")]) + 1
        if isinstance(data, str):
            data = data.encode()
        with open(os.path.join(out, "%04d.eml" % n), "wb") as f:
            f.write(b"X-Envelope-From: " + mailfrom.encode() + b"\r\n")
            f.write(b"X-Envelope-To: " + ",".join(rcpttos).encode() + b"\r\n")
            f.write(data)
        return None


Sink(("127.0.0.1", port), None, decode_data=False)
asyncore.loop()
