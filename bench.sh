#!/bin/zsh
# Benchmark PHP (:8080) vs Rust (:8081): req/s, p50/p99 latency, RSS memory.
# Usage: ./bench.sh [duration_s] [concurrency] [url...]
DUR=${1:-15}; C=${2:-16}; shift 2 2>/dev/null
URLS=(${@:-/ /about-us /contact-us /nonexistent})
rss() { ps -axo rss=,command= | grep -E "$1" | grep -v grep | awk '{s+=$1} END {printf "%.1f", s/1024}'; }
for u in $URLS; do
  for side in php rust; do
    if [ $side = php ]; then url="http://127.0.0.1:8080$u"; H=(); else url="http://127.0.0.1:8081$u"; H=(-H "Host: 127.0.0.1:8080"); fi
    oha -z 2s -c $C --no-tui --output-format quiet $H $url >/dev/null 2>&1   # warmup
    j=$(oha -z ${DUR}s -c $C --no-tui --output-format json $H $url 2>/dev/null)
    echo $j | python3 -c "
import json,sys; d=json.load(sys.stdin); s=d['summary']; p=d['latencyPercentiles']
codes=d.get('statusCodeDistribution',{})
print('%-5s %-12s rps=%8.1f  p50=%6.2fms  p99=%6.2fms  ok=%.3f codes=%s' % ('$side','$u', s['requestsPerSec'], p['p50']*1000, p['p99']*1000, s['successRate'], codes))"
  done
done
echo "RSS PHP  (php-cgi + nginx): $(rss 'php-cgi|nginx: (master|worker)') MB"
echo "RSS Rust (ss-rust, ref :8081):  $(rss 'target/release/ss-rust|out/ss-rust-ref') MB"
