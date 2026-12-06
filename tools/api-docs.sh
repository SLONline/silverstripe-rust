#!/bin/zsh
# Builds the API documentation (rustdoc) of every crate and an index page grouped by Composer package, like
# api.silverstripe.org: target/doc/index.html.
#   tools/api-docs.sh            build (cargo doc --workspace --no-deps), then the index
#   tools/api-docs.sh --open     the same, then open the index in a browser
#   JOBS=2 tools/api-docs.sh     limit cargo's parallel jobs
set -e
cd ${0:A:h:h}
cargo doc --workspace --no-deps --lib -j ${JOBS:-4}
python3 tools/api-index.py target/doc
echo "API documentation: $PWD/target/doc/index.html"
[[ $1 == --open ]] && open target/doc/index.html 2>/dev/null || true
