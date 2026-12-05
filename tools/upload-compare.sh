#!/bin/zsh
# UploadField upload action (admin/pages/edit/EditForm/14/field/LinkToFile/upload) PHP vs Rust.
# For each server separately: backs up the DB and the list of files in assets, runs multipart POST cases, captures the responses,
# new File / File_Versions / File_Live rows and new files in assets; then deletes only the new files
# (created in this run) and restores the DB. Finally compares the PHP and Rust outputs.
source ${0:A:h}/env.sh
cd $ROOT
T=$(mktemp -d)
ASSETS=$SS_PHP/public/assets
$MYSQLDUMP --single-transaction $TEST_DB 2>/dev/null > $T/base.sql
tok() { grep -o 'name="SecurityID" value="[0-9a-f]*"' $1 | head -1 | sed 's/.*value="//;s/"//' }
au=$(grep '^SS_DEFAULT_ADMIN_USERNAME=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
ap=$(grep '^SS_DEFAULT_ADMIN_PASSWORD=' $SS_PHP/.env | cut -d= -f2- | tr -d '"')
mkdir -p $T/in
printf 'hello upload\n' > $T/in/rs-upload-probe.txt
mkdir -p $T/in/second; printf 'second content\n' > $T/in/second/rs-upload-probe.txt
printf 'MZ' > $T/in/rs-upload-probe.exe
: > $T/in/rs-upload-empty.txt
python3 -c 'import base64,sys; sys.stdout.buffer.write(base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="))' > $T/in/rs-upload-pixel.png
printf 'name test\n' > "$T/in/Rs Upload_Café (1).TXT"
run() { # $1 = label, $2 = URL
  local U=$2 O=$T/$1 j=$T/$1.jar; mkdir -p $O
  find $ASSETS -type f | LC_ALL=C sort > $O/before
  curl -s -b $j -c $j -H "Host: $PHP_HOST" "$U/Security/login" -o $T/lp
  curl -s -o /dev/null -b $j -c $j -H "Host: $PHP_HOST" --data-urlencode "Email=$au" --data-urlencode "Password=$ap" \
    --data-urlencode "SecurityID=$(tok $T/lp)" --data-urlencode "action_doLogin=Log in" "$U/Security/login/default/LoginForm"
  curl -s -b $j -c $j -H "Host: $PHP_HOST" "$U/admin/pages/edit/show/14" > $T/fp
  local s=$(tok $T/fp) url="$U/admin/pages/edit/EditForm/14/field/LinkToFile/upload" n=0
  up() { n=$((n+1)); curl -s -D $O/h$n -o $O/b$n -b $j -H "Host: $PHP_HOST" -H "X-Requested-With: XMLHttpRequest" "$@" "$url" }
  up -F "Upload=@$T/in/rs-upload-probe.txt" -F "SecurityID=$s"
  up -F "Upload=@$T/in/second/rs-upload-probe.txt" -F "SecurityID=$s"
  up -F "Upload=@$T/in/rs-upload-probe.txt" -F "SecurityID=$s"
  up -F "Upload=@$T/in/rs-upload-probe.exe" -F "SecurityID=$s"
  up -F "Upload=@$T/in/rs-upload-empty.txt" -F "SecurityID=$s"
  up -F "Upload=@$T/in/Rs Upload_Café (1).TXT" -F "SecurityID=$s"
  up -F "Upload=@$T/in/rs-upload-probe.txt" -F "SecurityID=bad"
  up -F "Other=x" -F "SecurityID=$s"
  up -F "SecurityID=$s" -F "Upload=@$T/in/rs-upload-probe.txt;filename="
  up -F "Upload=@$T/in/rs-upload-pixel.png" -F "SecurityID=$s"
  $MYSQL $TEST_DB -e 'SELECT ID,ClassName,Name,Title,ParentID,FileFilename,FileHash,FileVariant,OwnerID,Version,CanViewType,CanEditType,ShowInSearch FROM File WHERE ID > 4 ORDER BY ID;
    SELECT RecordID,Version,ClassName,Name,Title,ParentID,FileFilename,FileHash,WasPublished,WasDeleted,WasDraft,AuthorID,PublisherID FROM File_Versions WHERE RecordID > 4 ORDER BY ID;
    SELECT ID,Version FROM File_Live WHERE ID > 4 ORDER BY ID' 2>/dev/null > $O/db
  find $ASSETS -type f | LC_ALL=C sort > $O/after
  # assets are shared with the other worktrees (error-*.html, _tinymce …): only this test's files
  LC_ALL=C comm -13 $O/before $O/after | grep '/Uploads/' | grep -i 'rs-upload' > $O/new
  while read f; do echo "${f#$ASSETS/} $(shasum $f | cut -c1-40)"; done < $O/new > $O/files
  while read f; do rm -f "$f"; rmdir "${f:h}" 2>/dev/null; done < $O/new
  $MYSQL $TEST_DB < $T/base.sql 2>/dev/null
}
run php $PHP_URL
run rs $RS_URL
norm() { sed -E 's/"(created|lastUpdated|LastEdited|Created)":"[^"]*"/"\1":"T"/g; s/(Last-Modified|Date): .*/\1: X/' $1 }
hdr() { grep -i '^\(content-type\|x-status\|HTTP/\)' $1 | tr -d '\r' | sed 's/HTTP\/1.[01]/HTTP/' | tr 'A-Z' 'a-z' }
fail=0
for i in {1..10}; do
  if diff <(hdr $T/php/h$i) <(hdr $T/rs/h$i) >/dev/null && diff <(norm $T/php/b$i) <(norm $T/rs/b$i) >/dev/null; then echo "OK    #$i $(hdr $T/php/h$i | head -1)"
  else echo "DIFF  #$i"; diff <(hdr $T/php/h$i) <(hdr $T/rs/h$i); diff <(norm $T/php/b$i | head -c 3000) <(norm $T/rs/b$i | head -c 3000); fail=$((fail+1)); fi
done
for k in db files; do
  if diff $T/php/$k $T/rs/$k >/dev/null; then echo "OK    $k"; else echo "DIFF  $k"; diff $T/php/$k $T/rs/$k; fail=$((fail+1)); fi
done
[ -n "$KEEP" ] && echo "outputs: $T" || rm -rf $T
echo "differences: $fail"; [ $fail -eq 0 ]
