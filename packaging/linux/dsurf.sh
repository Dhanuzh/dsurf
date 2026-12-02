#!/bin/sh
# Launcher: run the bundled dsurf with its own copy of CEF.
here="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$here${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$here/dsurf" "$@"
