#!/bin/sh
# What CI does on Linux, on any computer with Docker: the Rust checks, then the real app on a
# virtual screen. The first run takes long, later ones keep what they built in a volume.
set -eu
cd "$(dirname "$0")/../../../.."

docker build --quiet --tag wallgoat-linux --file - .github <<'END'
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y sudo ca-certificates curl python3
COPY linux-deps.sh /
RUN /linux-deps.sh xvfb xauth openbox dbus x11-utils imagemagick
RUN useradd --create-home dev && install --directory --owner dev /wallgoat
USER dev
WORKDIR /wallgoat
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --quiet --default-toolchain none
ENV PATH=/home/dev/.cargo/bin:$PATH CARGO_TARGET_DIR=/home/dev/target
END

# Only the evidence gets out. Not through a shared folder: on Linux the user in the container has
# another ID and may not write there.
evidence=$PWD/src-tauri/target/verify/linux
rm -rf "$evidence"
mkdir -p "$evidence"
docker rm --force wallgoat-check >/dev/null 2>&1 || true
trap '
	docker cp wallgoat-check:/wallgoat/src-tauri/target/verify/. "$evidence" >/dev/null 2>&1 || true
	docker rm --force wallgoat-check >/dev/null 2>&1 || true
' EXIT

# A copy of the files that git knows, so nothing else from this computer gets in.
# Without the variable, tar on the Mac adds a `._` file next to each one.
git ls-files -z --cached --others --exclude-standard | COPYFILE_DISABLE=1 tar --null --files-from - -cf - |
	docker run --name wallgoat-check --interactive --init --volume wallgoat-linux:/home/dev wallgoat-linux bash -euc '
		tar -xf -
		rustup toolchain install
		cd src-tauri
		cargo fmt --check
		cargo clippy --locked --all-targets -- -D warnings
		cargo test --locked
		cd ..
		.agents/skills/verify-wallgoat/scripts/virtual-screen.sh
	'
