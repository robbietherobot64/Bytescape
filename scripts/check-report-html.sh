#!/usr/bin/env bash
# Guard for issue #91: report.html's inline script MUST parse before it ships.
# A malformed script (the shipped IIFE was never closed) fails to parse, the
# submit handler never registers, and clicking Transmit just does a native
# form GET — the form "does not submit" with zero visible JS error to the
# user. node's parser is the gate; exit non-zero blocks the deploy.
set -euo pipefail
cd "$(dirname "$0")/.."

exec node -e '
const fs = require("fs");
const html = fs.readFileSync("deploy/report.html", "utf8");
const blocks = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].map(m => m[1]);
if (!blocks.length) {
  console.error("check-report-html: deploy/report.html has no inline <script> block");
  process.exit(1);
}
for (const [i, src] of blocks.entries()) {
  try {
    new Function(src);
  } catch (e) {
    console.error("check-report-html: inline script #" + (i + 1) + " does not parse: " + e.message);
    process.exit(1);
  }
}
console.log("check-report-html: OK (" + blocks.length + " script block(s) parse)");
'
