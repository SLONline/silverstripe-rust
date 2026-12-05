#!/usr/bin/env python3
"""Sample files for tools/mime-compare.sh: for each allowed extension (File.allowed_extensions) a small file in
the real format, plus mismatches (content of a different type than the extension) and text variants.
Usage: python3 tools/mime-corpus.py <directory>"""
import io, os, struct, sys, zipfile, gzip, tarfile, zlib

out = sys.argv[1]
os.makedirs(out, exist_ok=True)

def w(name, data):
    with open(os.path.join(out, name), 'wb') as f:
        f.write(data if isinstance(data, bytes) else data.encode())

def png():
    def chunk(t, d):
        return struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d) & 0xffffffff)
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', 1, 1, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(b'\x00\x00\x00\x00')) + chunk(b'IEND', b'')

JPEG = bytes.fromhex('ffd8ffe000104a46494600010100000100010000ffdb004300') + bytes(64) + bytes.fromhex('ffc0000b080001000101011100ffc4001f0000010501010101010100000000000000000102030405060708090a0bffda0008010100003f00d2cf20ffd9')
GIF = b'GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;'
BMP = b'BM' + struct.pack('<IHHI', 58, 0, 0, 54) + struct.pack('<IiiHHIIiiII', 40, 1, 1, 1, 24, 0, 4, 2835, 2835, 0, 0) + b'\x00\x00\xff\x00'
TIFF = b'II*\x00\x08\x00\x00\x00' + struct.pack('<H', 0) + b'\x00\x00\x00\x00'
ICO = struct.pack('<HHH', 0, 1, 1) + struct.pack('<BBBBHHII', 1, 1, 0, 0, 1, 32, 40, 22) + bytes(40)
WEBP = b'RIFF' + struct.pack('<I', 26) + b'WEBPVP8L' + struct.pack('<I', 13) + b'\x2f\x00\x00\x00\x00' + bytes(8)
PDF = b'%PDF-1.4\n1 0 obj<</Type/Catalog>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n'
WAV = b'RIFF' + struct.pack('<I', 36) + b'WAVEfmt ' + struct.pack('<IHHIIHH', 16, 1, 1, 8000, 8000, 1, 8) + b'data' + struct.pack('<I', 0)
AVI = b'RIFF' + struct.pack('<I', 4 + 12) + b'AVI LIST' + struct.pack('<I', 4) + b'hdrl'
MP3 = b'ID3\x03\x00\x00\x00\x00\x00\x00' + b'\xff\xfb\x90\x00' + bytes(400)
OGG = b'OggS\x00\x02' + bytes(20) + b'\x01\x1e\x01vorbis' + bytes(40)
OGV = b'OggS\x00\x02' + bytes(20) + b'\x01\x2a\x80theora' + bytes(40)
FLV = b'FLV\x01\x05\x00\x00\x00\x09\x00\x00\x00\x00'
MID = b'MThd\x00\x00\x00\x06\x00\x00\x00\x01\x00\x60MTrk\x00\x00\x00\x04\x00\xff\x2f\x00'
MKV = bytes.fromhex('1a45dfa3') + b'\x9f\x42\x86\x81\x01\x42\xf7\x81\x01\x42\xf2\x81\x04\x42\xf3\x81\x08\x42\x82\x88matroska\x42\x87\x81\x04\x42\x85\x81\x02'
WEBM = bytes.fromhex('1a45dfa3') + b'\x9f\x42\x86\x81\x01\x42\xf7\x81\x01\x42\xf2\x81\x04\x42\xf3\x81\x08\x42\x82\x84webm\x42\x87\x81\x04\x42\x85\x81\x02'
def ftyp(brand, compat=b'isommp41'):
    box = b'ftyp' + brand + b'\x00\x00\x02\x00' + compat
    return struct.pack('>I', len(box) + 4) + box + struct.pack('>I', 8) + b'free'
MP4 = ftyp(b'isom'); M4A = ftyp(b'M4A ', b'M4A mp42isom'); M4V = ftyp(b'M4V ', b'M4V mp42isom'); MOV = ftyp(b'qt  ', b'qt  ')
MPEG = b'\x00\x00\x01\xba\x44\x00\x04\x00\x04\x01\x01\x89\xc3\xf8' + bytes(32)
ASF = bytes.fromhex('3026b2758e66cf11a6d900aa0062ce6c') + bytes(30)
AU = b'.snd' + struct.pack('>IIIII', 24, 0, 2, 8000, 1)
RA = b'.ra\xfd\x00\x04' + bytes(30)
RM = b'.RMF\x00\x00\x00\x12\x00\x00' + bytes(30)
BZ2 = __import__('bz2').compress(b'hello world\n')
GZ = gzip.compress(b'hello world\n', mtime=0)
SEVENZ = b"7z\xbc\xaf'\x1c\x00\x04" + bytes(24)
RAR = b'Rar!\x1a\x07\x00' + bytes(20)
CAB = b'MSCF\x00\x00\x00\x00' + bytes(30)
ARJ = b'\x60\xea' + bytes(40)
ACE = bytes(7) + b'**ACE**' + bytes(20)
DMG = bytes(512)
PCX = b'\x0a\x05\x01\x08' + bytes(124)
HQX = b'(This file must be converted with BinHex 4.0)\n:' + b'a' * 64 + b'\n'
SIT = b'SIT!\x00\x01' + bytes(20) + b'rLau' + bytes(20)
CDF = bytes.fromhex('d0cf11e0a1b11ae1') + bytes(504)
KML = '<?xml version="1.0" encoding="UTF-8"?>\n<kml xmlns="http://www.opengis.net/kml/2.2"><Placemark><name>x</name></Placemark></kml>\n'
RTF = '{\\rtf1\\ansi\\deff0 {\\fonttbl {\\f0 Times;}}\\f0 Hello}\n'

def zipdata(entries, stored_first=False):
    b = io.BytesIO()
    with zipfile.ZipFile(b, 'w') as z:
        for i, (n, d) in enumerate(entries):
            zi = zipfile.ZipInfo(n, date_time=(2020, 1, 1, 0, 0, 0))
            zi.compress_type = zipfile.ZIP_STORED if (stored_first and i == 0) else zipfile.ZIP_DEFLATED
            z.writestr(zi, d)
    return b.getvalue()

def ooxml(main):
    return zipdata([('[Content_Types].xml', '<?xml version="1.0"?><Types/>'), ('_rels/.rels', '<Relationships/>'), (main, '<x/>')])
DOCX = ooxml('word/document.xml'); XLSX = ooxml('xl/workbook.xml'); PPTX = ooxml('ppt/presentation.xml')
ZIP = zipdata([('a.txt', 'hello')])
PAGES = zipdata([('Index/Document.iwa', 'x'), ('Metadata/Properties.plist', 'x')])
TARB = io.BytesIO()
with tarfile.open(fileobj=TARB, mode='w', format=tarfile.USTAR_FORMAT) as t:
    ti = tarfile.TarInfo('a.txt'); ti.size = 5; ti.mtime = 0; t.addfile(ti, io.BytesIO(b'hello'))
TAR = TARB.getvalue(); TGZ = gzip.compress(TAR, mtime=0)

good = {
    'ace': ACE, 'arc': b'\x1a\x08' + bytes(30), 'arj': ARJ, 'asf': ASF, 'au': AU, 'avi': AVI, 'bmp': BMP, 'brf': 'braille text\n',
    'bz2': BZ2, 'cab': CAB, 'cda': b'RIFF' + struct.pack('<I', 36) + b'CDDAfmt ' + bytes(28), 'csv': 'a,b,c\n1,2,3\n',
    'dmg': DMG, 'doc': CDF, 'docx': DOCX, 'dotx': DOCX, 'flv': FLV, 'gif': GIF, 'gz': GZ, 'hqx': HQX, 'ico': ICO,
    'jpeg': JPEG, 'jpg': JPEG, 'kml': KML, 'm4a': M4A, 'm4v': M4V, 'mid': MID, 'midi': MID, 'mkv': MKV, 'mov': MOV,
    'mp3': MP3, 'mp4': MP4, 'mpa': MP3, 'mpeg': MPEG, 'mpg': MPEG, 'ogg': OGG, 'ogv': OGV, 'pages': PAGES, 'pcx': PCX,
    'pdf': PDF, 'png': png(), 'pps': CDF, 'ppt': CDF, 'pptx': PPTX, 'potx': PPTX, 'ra': RA, 'ram': 'rtsp://example.com/a.rm\n',
    'rm': RM, 'rtf': RTF, 'sit': SIT, 'sitx': b'StuffIt!' + bytes(30), 'tar': TAR, 'tgz': TGZ, 'tif': TIFF, 'tiff': TIFF,
    'txt': 'Hello world.\nSecond line.\n', 'wav': WAV, 'webm': WEBM, 'webp': WEBP, 'wma': ASF, 'wmv': ASF, 'xls': CDF,
    'xlsx': XLSX, 'xltx': XLSX, 'zip': ZIP, 'zipx': ZIP,
}
for ext, data in good.items():
    w(f'ok.{ext}', data)
# mismatches and other variants
w('png-as.jpg', png()); w('txt-as.pdf', 'not a pdf\n'); w('jpg-as.png', JPEG); w('zip-as.docx', ZIP); w('pdf-as.txt', PDF)
w('html.txt', '<!DOCTYPE html>\n<html><head><title>x</title></head><body>x</body></html>\n')
w('utf8.txt', 'Ünïcödé Größe café naïve façade.\n'); w('latin1.txt', 'caf\xe9\n'.encode('latin-1')); w('empty-line.txt', '\n')
w('svg.txt', '<?xml version="1.0"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"></svg>\n')
w('json.txt', '{"a": [1, 2, 3]}\n'); w('xml.txt', '<?xml version="1.0"?>\n<root><a>1</a></root>\n')
w('csv.csv', 'name;age\nAlice;30\nBob;40\n'); w('crlf.txt', 'a\r\nb\r\n'); w('binary.txt', bytes(range(256)))
w('script.txt', '#!/bin/sh\necho hi\n'); w('php.txt', '<?php echo 1;\n'); w('c.txt', '#include <stdio.h>\nint main(void) { return 0; }\n')
w('noext', 'hello'); w('UPPER.PNG', png()); w('unknown.xyz', 'hello\n'); w('gif-as.webp', GIF); w('wav-as.mp3', WAV)
w('mp4-as.mov', MP4); w('mov-as.mp4', MOV); w('ogg-as.mp3', OGG); w('docx-as.zip', DOCX); w('tar-as.gz', TAR)
