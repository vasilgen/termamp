#!/bin/sh
# Installs termamp, internet radio in the terminal, on Linux or a Mac:
#
#     curl -fsSL https://termamp.com/install.sh | sh
#
# It downloads the newest version from GitHub, checks it, and puts one file in
# ~/.local/bin (or in the folder TERMAMP_BIN names). Run it again to update. To remove
# termamp, delete that file.
set -eu

# Everything is in here, so that half a download does nothing.
install() {
    from=${TERMAMP_FROM:-https://github.com/vasilgen/termamp/releases/latest/download}
    bin=${TERMAMP_BIN:-$HOME/.local/bin}

    case "$(uname -s) $(uname -m)" in
    "Darwin arm64") system=aarch64-apple-darwin ;;
    "Darwin x86_64") system=x86_64-apple-darwin ;;
    "Linux x86_64") system=x86_64-unknown-linux-gnu ;;
    "Linux aarch64" | "Linux arm64") system=aarch64-unknown-linux-gnu ;;
    *) stop "There's no download for $(uname -s) on $(uname -m). With Rust: cargo install --git https://github.com/vasilgen/termamp termamp" ;;
    esac
    archive=termamp-$system.tar.gz

    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    echo "Downloading termamp..."
    for file in "$archive" "$archive.sha256"; do
        curl -fsSL -o "$folder/$file" "$from/$file" || stop "$from/$file didn't download."
    done
    cd "$folder"
    if command -v sha256sum >/dev/null; then sum=$(sha256sum "$archive"); else sum=$(shasum -a 256 "$archive"); fi
    [ "${sum%% *}" = "$(cut -d' ' -f1 "$archive.sha256")" ] || stop "The download is damaged (its SHA-256 is wrong). Try again."

    tar -xzf "$archive"
    if ! version=$(termamp/termamp --version); then
        [ "${system%linux-gnu}" = "$system" ] || echo "termamp needs ALSA's library, for the sound: libasound2 on Debian (libasound2t64 on new Ubuntus), alsa-lib on Fedora and Arch. It also needs a system from 2022 or newer." >&2
        stop "termamp doesn't start on this computer, so it wasn't installed."
    fi
    mkdir -p "$bin"
    mv -f termamp/termamp "$bin/termamp"

    echo "$version is in $bin."
    case ":$PATH:" in
    *":$bin:"*) echo "Start it with: termamp" ;;
    *)
        echo "Your terminal doesn't look for programs there yet. Run this, and open a new terminal:"
        case "${SHELL:-}" in
        */fish) echo "    fish_add_path $bin" ;;
        */zsh) echo "    echo 'export PATH=\"$bin:\$PATH\"' >> ~/.zshrc" ;;
        *) echo "    echo 'export PATH=\"$bin:\$PATH\"' >> ~/.bashrc" ;;
        esac
        ;;
    esac
}

stop() {
    echo "$1" >&2
    exit 1
}

install
