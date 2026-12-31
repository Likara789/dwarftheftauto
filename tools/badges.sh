#!/bin/sh
# Redraw the commit pace badges. Run right before committing: it counts the commit you are about to make.
cd "$(dirname "$0")/.." || exit 1
times=$( (date +%s; git log --format=%ct) )

pace() { # stdin: timestamps, newest first
    awk 'NR==1{a=$1} {b=$1} END{
        if (NR<2) { print "n/a"; exit }
        s=int((a-b)/(NR-1)+0.5)
        if (s<60) printf "%ds", s
        else if (s<3600) printf "%dm %02ds", s/60, s%60
        else if (s<86400) printf "%dh %02dm", s/3600, s%3600/60
        else printf "%dd %02dh", s/86400, s%86400/3600 }'
}
badge() { # file label value colour
    l=$((${#2} * 7 + 12)); r=$((${#3} * 7 + 12)); w=$((l + r))
    cat > "docs/$1.svg" <<SVG
<svg xmlns="http://www.w3.org/2000/svg" width="$w" height="20" role="img" aria-label="$2: $3"><title>$2: $3</title><clipPath id="c"><rect width="$w" height="20" rx="3"/></clipPath><g clip-path="url(#c)"><rect width="$l" height="20" fill="#444"/><rect x="$l" width="$r" height="20" fill="$4"/></g><g fill="#fff" text-anchor="middle" font-family="Verdana,DejaVu Sans,sans-serif" font-size="11"><text x="$((l / 2))" y="14" textLength="$((l - 12))">$2</text><text x="$((l + r / 2))" y="14" textLength="$((r - 12))">$3</text></g></svg>
SVG
}
all=$(echo "$times" | pace)
ten=$(echo "$times" | head -10 | pace)
badge pace-all "avg between commits" "$all" "#6b4a8a"
badge pace-10 "last 10 commits" "$ten" "#b87a00"
echo "all: $all, last 10: $ten"
