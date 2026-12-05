#!/bin/zsh
# Animated GIF in templates PHP vs Rust: temporarily adds tools/upload/animation.gif (tools/image-animation-seed.php),
# compares $IsAnimated, RemoveAnimation and manipulations (tools/image-compare.sh) and the frame count of variants,
# then restores the DB and public/assets to their original state.
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
$MYSQLDUMP --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
rsync -a --exclude _tinymce $SS_PHP/public/assets/ $T/assets/
id=$(SS_DATABASE_NAME=$TEST_DB $PHPDIR/php -c "$INI" tools/image-animation-seed.php $ROOT/tools/upload/animation.gif)
cat > $T/cases <<CASES
$id|Live|\$Image.IsAnimated|\$Image.Width x \$Image.Height|\$Image.ScaleWidth(200)|\$Image.Fill(80,80)
----
$id|Live|\$Image.RemoveAnimation|\$Image.RemoveAnimation(2)|\$Image.RemoveAnimation('50%')|\$Image.RemoveAnimation.IsAnimated
----
$id|Live|\$Image.RemoveAnimation(1).ScaleWidth(100)|\$Image.FitMax(100,100).IsAnimated|\$Image.Pad(300,300)
CASES
tools/image-compare.sh $T/cases
# the frame count of every GIF variant must match (PHP in public/assets; the Rust image-compare store is deleted, hence again)
mkdir -p $T/store/Uploads; cp $SS_PHP/public/assets/Uploads/animation.gif $T/store/Uploads/
python3 - $T/cases <<'PY' | while IFS='|' read -r tpl; do printf '%s' "$tpl" | SS_RUST_ASSETS_PATH=$T/store SS_BASE_PATH=$SS_PHP SS_DATABASE_NAME=$TEST_DB ./target/release/ss-rust image-tpl $id Live > /dev/null; done
import sys
for c in open(sys.argv[1]).read().split('\n----\n'):
    print(c.strip().split('|', 2)[2])
PY
python3 -I - $SS_PHP/public/assets/Uploads $T/store/Uploads <<'PY'
import os, sys
from PIL import Image
a, b = sys.argv[1:3]
ok = bad = 0
for n in sorted(os.listdir(b)):
    if not n.startswith('animation__'):
        continue
    fa, fb = (Image.open(os.path.join(d, n)) for d in (a, b))
    na, nb = getattr(fa, 'n_frames', 1), getattr(fb, 'n_frames', 1)
    if na == nb:
        ok += 1
    else:
        bad += 1
        print('FRAMES DIFF', n, na, nb)
print(f'FRAMES: OK {ok}, DIFF {bad}')
PY
$MYSQL $TEST_DB < $T/base.sql 2>/dev/null
rsync -a --delete --exclude _tinymce $T/assets/ $SS_PHP/public/assets/
rm -rf $T
