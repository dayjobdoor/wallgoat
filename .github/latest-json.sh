#!/bin/sh
# Prints what the updater of the app reads: latest-json.sh <tag> <repository> <folder with the files>
set -eu
tag=$1 repository=$2
cd "$3"

platform() { # <name for the updater> <file>
	jq -n --arg name "$1" --arg url "https://github.com/$repository/releases/download/$tag/$2" \
		--rawfile signature "$2.sig" '{($name): {$url, signature: ($signature | rtrimstr("\n"))}}'
}

# Not a pipe: that would hide a file that is missing.
platforms=$(
	# One file for both kinds of Mac.
	platform darwin-aarch64 wallgoat-macos-universal.app.tar.gz
	platform darwin-x86_64 wallgoat-macos-universal.app.tar.gz
	for arch in x86_64:x64 aarch64:arm64; do
		platform "windows-${arch%:*}" "wallgoat-windows-${arch#*:}.exe"
		for package in deb rpm AppImage; do
			installer=$(echo "$package" | tr '[:upper:]' '[:lower:]')
			platform "linux-${arch%:*}-$installer" "wallgoat-linux-${arch#*:}.$package"
		done
	done
)
echo "$platforms" | jq -s --arg version "${tag#v}" '{$version, platforms: add}'
