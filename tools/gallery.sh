# gallery.sh <page> <name...>: one screenshot of each test profile, four at a time
page=$1; shift
export DELAY=${DELAY:-9000}
printf '%s\n' "$@" | xargs -P 4 -I{} bash "$(dirname "$0")/shot.sh" {}-${page%%:*} demo-{} $page
