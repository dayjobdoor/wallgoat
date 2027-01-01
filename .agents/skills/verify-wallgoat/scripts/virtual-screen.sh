#!/bin/sh
# `verify.py check` on Linux without a desktop: a virtual screen, a window manager and a D-Bus.
exec xvfb-run --auto-servernum --server-args='-screen 0 1280x800x24' dbus-run-session -- sh -c '
	openbox &
	"$0/verify.py" check
' "$(dirname "$0")"
