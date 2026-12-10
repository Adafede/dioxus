#!/usr/bin/env bash
# Every `.rs` file in the workspace carries both AGPL SPDX headers, on lines 1
# and 2.
#
# `target/` is build output -- not source. The copyright line is checked as a prefix
# rather than an exact string because each crate names its own project: the
# licence has to be identical everywhere, the copyright holder may not be.
set -euo pipefail

missing=0
copyright_re='^// SPDX-FileCopyrightText: Contributors to the .+$'
while IFS= read -r f; do
  line1=""
  line2=""
  {
    IFS= read -r line1 || true
    IFS= read -r line2 || true
  } <"$f"
  if [[ "$line1" != '// SPDX-License-Identifier: AGPL-3.0-only' ]] \
     || [[ ! "$line2" =~ $copyright_re ]]; then
    echo "missing or misplaced SPDX header: $f" >&2
    missing=1
  fi
done < <(find . \( -name target -o -name .git \) -prune -o -name '*.rs' -print)
exit "$missing"
