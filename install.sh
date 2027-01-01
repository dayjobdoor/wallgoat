#!/bin/sh
# Installs the newest Wallgoat on macOS or Linux:
#   curl -fsSL https://raw.githubusercontent.com/dayjobdoor/wallgoat/main/install.sh | sh
set -eu

files=https://github.com/dayjobdoor/wallgoat/releases/latest/download

fail() {
	echo "wallgoat: $1" >&2
	exit 1
}

download() { # <file>
	echo "Downloading $1"
	curl -fL --proto '=https' --retry 3 --progress-bar -o "$folder/$1" "$files/$1" || fail "cannot download $1"
}

as_root() {
	if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi
}

mac() {
	version=$(sw_vers -productVersion)
	major=${version%%.*}
	rest=${version#*.}
	if [ "$major" -lt 13 ] || { [ "$major" = 13 ] && [ "${rest%%.*}" -lt 3 ]; }; then
		fail "needs macOS 13.3 or newer, this is $version"
	fi
	# The same file as an update takes. It needs no disk image to be mounted.
	download wallgoat-macos-universal.app.tar.gz
	tar -xzf "$folder/wallgoat-macos-universal.app.tar.gz" -C "$folder"
	codesign --verify --deep --strict "$folder/Wallgoat.app" || fail "the download is damaged"
	target=/Applications
	if [ ! -w "$target" ]; then
		target=$HOME/Applications
		mkdir -p "$target"
	fi
	if pgrep -qx wallgoat && [ -d "$target/Wallgoat.app" ]; then
		"$target/Wallgoat.app/Contents/MacOS/wallgoat" quit || true
		sleep 2
	fi
	# The old one goes only once the new one is there, for example on a full disk.
	rm -rf "$target/Wallgoat.app.new"
	mv "$folder/Wallgoat.app" "$target/Wallgoat.app.new"
	rm -rf "$target/Wallgoat.app"
	mv "$target/Wallgoat.app.new" "$target/Wallgoat.app"
	echo "Installed $target/Wallgoat.app"
	echo "Start it with: open '$target/Wallgoat.app'"
}

linux() {
	case $(uname -r) in
		*[Mm]icrosoft*) fail "this is Linux inside Windows. Install the Windows version: https://github.com/dayjobdoor/wallgoat#install" ;;
	esac
	# Of the system that builds the files, the oldest that can run them.
	glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null || true)
	glibc=${glibc#glibc }
	major=${glibc%%.*}
	minor=${glibc#*.}
	if [ -z "$glibc" ] || [ "$major" -lt 2 ] || { [ "$major" = 2 ] && [ "${minor%%.*}" -lt 39 ]; }; then
		fail "needs glibc 2.39 or newer, as in Ubuntu 24.04, Debian 13 and Fedora 40. This system has ${glibc:-none}"
	fi
	case $(uname -m) in
		x86_64) arch=x64 ;;
		aarch64) arch=arm64 ;;
		*) fail "there is no file for $(uname -m)" ;;
	esac
	if { command -v apt-get || command -v dnf; } >/dev/null && [ "$(id -u)" != 0 ] && ! command -v sudo >/dev/null; then
		fail "needs sudo to install a package. Run this as root, or take the AppImage: $files/wallgoat-linux-$arch.AppImage"
	fi
	if command -v apt-get >/dev/null; then
		download "wallgoat-linux-$arch.deb"
		# apt reads the file as a user of its own.
		chmod 755 "$folder"
		# An old list names packages that the servers no longer have.
		as_root apt-get update
		as_root apt-get install -y "$folder/wallgoat-linux-$arch.deb"
	elif command -v dnf >/dev/null; then
		download "wallgoat-linux-$arch.rpm"
		as_root dnf install -y "$folder/wallgoat-linux-$arch.rpm"
	else
		download "wallgoat-linux-$arch.AppImage"
		mkdir -p "$HOME/.local/bin"
		chmod +x "$folder/wallgoat-linux-$arch.AppImage"
		mv "$folder/wallgoat-linux-$arch.AppImage" "$HOME/.local/bin/wallgoat"
		echo "Installed $HOME/.local/bin/wallgoat"
		return
	fi
	echo "Installed. Start Wallgoat from the menu of your desktop, or with: wallgoat"
}

# In a function, so a download of this script that breaks off runs nothing.
main() {
	folder=$(mktemp -d)
	trap 'rm -rf "$folder"' EXIT
	case $(uname -s) in
		Darwin) mac ;;
		Linux) linux ;;
		*) fail "this script is for macOS and Linux. For Windows, see https://github.com/dayjobdoor/wallgoat#install" ;;
	esac
}

main
