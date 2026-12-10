#!/bin/sh
# Launcher: run the bundled dsurf.
here="$(dirname "$(readlink -f "$0")")"
exec "$here/dsurf" "$@"
