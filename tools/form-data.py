#!/usr/bin/env python3
"""Browser-like submission data of a form in an HTML page (stdin): inputs, checked checkboxes/radios,
selected options, textareas; no buttons. Usage: form-data.py FORM_ID [k=v …] – each k=v replaces the
values of k (k= with an empty value removes it when it is followed by nothing: use k=@DROP); +k=v adds a value."""
import sys, urllib.parse
from html.parser import HTMLParser

form_id, overrides = sys.argv[1], sys.argv[2:]

class P(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.depth = 0; self.out = []; self.select = None; self.sel_first = None; self.sel_chosen = False
        self.option = None; self.textarea = None; self.text = ''
    def handle_starttag(self, tag, a):
        a = dict(a)
        if tag == 'form':
            if self.depth: self.depth += 1
            elif a.get('id') == form_id: self.depth = 1
            return
        if not self.depth or 'disabled' in a: 
            if tag == 'select' and self.depth: self.select = None
            return
        n = a.get('name')
        if tag == 'input' and n:
            t = (a.get('type') or 'text').lower()
            if t in ('submit', 'button', 'image', 'reset', 'file'): return
            if t in ('checkbox', 'radio') and 'checked' not in a: return
            self.out.append((n, a.get('value', 'on' if t in ('checkbox', 'radio') else '')))
        elif tag == 'textarea' and n:
            self.textarea = n; self.text = ''
        elif tag == 'select' and n:
            self.select = n; self.sel_first = None; self.sel_chosen = False; self.multi = 'multiple' in a
        elif tag == 'option' and self.select:
            self.option = a; self.text = ''
    def handle_data(self, d):
        if self.textarea is not None or self.option is not None: self.text += d
    def handle_endtag(self, tag):
        if tag == 'form' and self.depth: self.depth -= 1
        elif tag == 'textarea' and self.textarea is not None:
            self.out.append((self.textarea, self.text[1:] if self.text.startswith('\n') else self.text)); self.textarea = None
        elif tag == 'option' and self.option is not None:
            v = self.option.get('value', self.text)
            if self.sel_first is None: self.sel_first = v
            if 'selected' in self.option and (self.multi or not self.sel_chosen):
                self.out.append((self.select, v)); self.sel_chosen = True
            self.option = None
        elif tag == 'select' and self.select:
            if not self.sel_chosen and not self.multi and self.sel_first is not None: self.out.append((self.select, self.sel_first))
            self.select = None

p = P(); p.feed(sys.stdin.read())
data = p.out
for o in overrides:
    # a GridField action button name has an '=' (action_gridFieldAlterAction?StateID=gf_…): its value is after the last one
    k, v = o.rsplit('=', 1) if '?StateID=' in o else o.split('=', 1)
    if k.startswith('+'):
        data.append((k[1:], v)); continue
    data = [(a, b) for a, b in data if a != k]
    if v != '@DROP': data.append((k, v))
print(urllib.parse.urlencode(data))
