#!/usr/bin/env bash
set -euo pipefail

# Run from the repository root. Check both directions so orphan translations fail.
for guide in docs/*.md; do
  case "$guide" in
    *.zh-CN.md) other="${guide%.zh-CN.md}.md" ;;
    *) other="${guide%.md}.zh-CN.md" ;;
  esac
  if [[ ! -f "$other" ]] || ! grep -Fq "](${other##*/})" "$guide"; then
    echo "$guide: missing translation or link to $other" >&2
    exit 1
  fi
done

# Only check local inline links in prose. Code samples can contain placeholder URLs.
for page in README.md CONTRIBUTING.md SECURITY.md CODE_OF_CONDUCT.md docs/*.md; do
  awk '
    /^ *```/ { code = !code; next }
    !code {
      while (match($0, /\]\([^)]+\)/)) {
        print substr($0, RSTART + 2, RLENGTH - 3)
        $0 = substr($0, RSTART + RLENGTH)
      }
    }
  ' "$page" | while IFS= read -r link; do
    case "$link" in
      *://*|mailto:*|\#*) continue ;;
    esac
    if [[ ! -e "$(dirname "$page")/${link%%#*}" ]]; then
      echo "$page: broken link to $link" >&2
      exit 1
    fi
  done
done
