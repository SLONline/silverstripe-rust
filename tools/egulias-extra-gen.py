#!/usr/bin/env python3
"""Inputs for tools/egulias-extra-compare.sh: random (fixed seed) addresses and Message-IDs built from pieces of various
scripts, digits, special characters and RFC 5322 constructs; one JSON string per line."""
import json, random, sys

random.seed(int(sys.argv[2]) if len(sys.argv) > 2 else 5)
n = int(sys.argv[1]) if len(sys.argv) > 1 else 20000
pieces = [
    'abc', 'john.doe', 'x', 'Test', '123', '٣', '߁', '१२', '０', '𝟘', 'ру', 'х', 'Ελλη', 'α', 'ж', 'ꮓ', 'Ꭺ',
    '日本', 'ひら', 'カタ', 'ｶﾀ', '漢字', 'ㄅㄆ', '한국', 'ไทย', 'עברית', 'عربي', 'ܣܘ', 'ހ', 'ő', 'é', 'ß', 'ﬁ',
    'á', '‍', ' ', '·', '・', '-', '_', '.', '..', '@', '"', '(', ')', '[', ']', '<', '>', ';',
    ':', ',', '\\', ' ', '\t', '\r\n', '\r\n ', "'", '`', '#', '$', '%', '&', '*', '+', '/', '=', '?', '^', '{',
    '|', '}', '~', '!', 'IPv6:', '1.2.3.4', 'example.com', 'sk', 'co.uk', 'xn--', 'localhost', '-x-', 'a' * 63,
    'b' * 70,
]
templates = [
    lambda: rnd(1, 4) + '@' + rnd(1, 4),
    lambda: rnd(1, 3) + '@' + rnd(1, 2) + '.' + rnd(1, 2),
    lambda: '<' + rnd(1, 3) + '@' + rnd(1, 3) + '>',
    lambda: rnd(2, 8),
    lambda: random.choice(['abc', 'john.doe', 'Test', 'x']) + '@' + random.choice(['example.com', 'sk.sk', 'a.b']) + rnd(0, 2),
]

def rnd(a, b):
    return ''.join(random.choice(pieces) for _ in range(random.randint(a, b)))

fixed = ['', '@', 'a@b', 'a@b.c', 'abc@example.com', 'ру@х.ру', 'pаypal@x.com', '日本語ひらがな@x.jp', '漢字abc@x',
         '한국어abc@x', 'Ελληνικάabc@x', 'abc٣@x', 'a1٣@x', '1٣@x', 'a(comment)@b.c', 'a@b(c).d', 'a@[1.2.3.4]',
         '"a b"@c.d', 'a@b;c', 'a@b"c', 'a@b`c', 'a@b<c', 'a@b>c', "a@b'c", 'a@b,c', 'a@b..c', 'a' * 250 + '@b.c']
for s in fixed:
    print(json.dumps(s))
for _ in range(n):
    print(json.dumps(random.choice(templates)()))
