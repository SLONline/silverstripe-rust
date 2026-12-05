# List of public/assets files for comparing writes where PHP (GD) and Rust encode images differently:
# the hash in the path is masked, an image has dimensions, frame count and average quadrant colours (2x2 RGBA) instead of the sha.
# Usage: python3 -I tools/asset-sig.py <assets directory>
#        python3 -I tools/asset-sig.py --cmp <PHP listing> <Rust listing>: match, colours with tolerance ±12
import os, re, sys, hashlib
from PIL import Image
if sys.argv[1] == '--cmp':
    a, b = (open(f).read().split('\n') for f in sys.argv[2:4])
    def same(x, y):
        if x == y:
            return True
        px, py = x.split(' '), y.split(' ')
        if len(px) != 4 or len(py) != 4 or px[:3] != py[:3] or not px[0] == '==':
            return False
        try:
            return all(abs(int(i) - int(j)) <= 12 for i, j in zip(px[3].split(','), py[3].split(',')))
        except ValueError:
            return False
    sys.exit(0 if len(a) == len(b) and all(same(x, y) for x, y in zip(a, b)) else 1)
root = sys.argv[1]
out = []
for d, dirs, files in os.walk(root):
    dirs[:] = [x for x in dirs if not (d == root and x == '_tinymce')]
    for f in files:
        p = os.path.join(d, f)
        rel = './' + os.path.relpath(p, root)
        rel = re.sub(r'/[0-9a-f]{10}/', '/HASH/', rel)
        try:
            with Image.open(p) as im:
                frames = getattr(im, 'n_frames', 1)
                im = im.convert('RGBA')
                sig = ','.join(str(c) for px in im.resize((2, 2), Image.BOX).getdata() for c in px)
                out.append(f'== {rel} {im.width}x{im.height}x{frames} {sig}')
        except Exception:
            out.append(f'== {rel} {hashlib.sha1(open(p, "rb").read()).hexdigest()[:12]}')
print('\n'.join(sorted(out)))
