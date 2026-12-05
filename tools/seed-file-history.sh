#!/bin/zsh
# Test file history for apiHistory (AssetAdmin): versions 3–5 of brochure.pdf (ID 4) written directly into File_Versions
# (title rename, file rename and move, with author), without changing files in assets. Only for a worktree slot DB (ss_rust_wt<N>).
source ${0:A:h}/env.sh
[[ $TEST_DB == ss_rust_wt* ]] || { echo "only for ss_rust_wt<N>"; exit 1; }
n=$("${MYSQL[@]}" -N $TEST_DB -e 'select count(*) from File_Versions where RecordID=4 and Version>2' 2>/dev/null)
[ "$n" != 0 ] && { echo "already seeded"; exit 0; }
cols=$("${MYSQL[@]}" -N $TEST_DB -e "select group_concat(concat('\`',COLUMN_NAME,'\`') order by ORDINAL_POSITION) from information_schema.COLUMNS where TABLE_SCHEMA='$TEST_DB' and TABLE_NAME='File_Versions' and COLUMN_NAME not in ('ID','IsFolder')" 2>/dev/null)
"${MYSQL[@]}" $TEST_DB 2>&1 <<SQL | grep -v Warning
CREATE TEMPORARY TABLE v AS SELECT * FROM File_Versions WHERE RecordID = 4 AND Version = 2;
ALTER TABLE v DROP COLUMN ID, DROP COLUMN IsFolder;
UPDATE v SET Version = 3, WasPublished = 0, AuthorID = 1, Title = 'Brochure 2026', LastEdited = '2026-11-20 10:15:00';
INSERT INTO File_Versions ($cols) SELECT $cols FROM v;
UPDATE v SET Version = 4, AuthorID = 1, Name = 'brochure-2026.pdf', FileFilename = 'Uploads/brochure-2026.pdf', LastEdited = '2026-11-21 09:00:00';
INSERT INTO File_Versions ($cols) SELECT $cols FROM v;
UPDATE v SET Version = 5, WasPublished = 1, AuthorID = 9999, ParentID = 0, Title = 'Brochure', LastEdited = '2026-11-22 08:30:00';
INSERT INTO File_Versions ($cols) SELECT $cols FROM v;
SQL
echo seeded
