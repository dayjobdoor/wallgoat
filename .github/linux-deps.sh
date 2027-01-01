#!/bin/sh
# Installs what the build needs on Debian and Ubuntu, plus any packages given as arguments.
set -eu
sudo apt-get update
sudo apt-get install -y build-essential curl wget file pkg-config libwebkit2gtk-4.1-dev libgtk-layer-shell-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev "$@"
