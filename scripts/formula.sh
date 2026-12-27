#!/bin/sh
# Writes the two files that tell Homebrew and Scoop where a version of termamp is, and what
# its SHA-256 has to be:
#
#     scripts/formula.sh 0.1.1
#
# dist/termamp.rb is for Homebrew (scripts/tap.sh takes it to the tap), dist/termamp.json for
# Scoop, which reads it from the newest release. It needs the archives' .sha256 files in
# dist/ (scripts/package.sh). The release on GitHub runs it.
set -eu
cd "$(dirname "$0")/../dist"

version=$1
from=https://github.com/vasilgen/termamp/releases/download/v$version
about="Internet radio in the terminal, with a playlist, an equalizer and a globe"

# The archives' SHA-256s. Read before anything is written: if one is missing, it stops here.
sum() { cut -d' ' -f1 "termamp-$1.sha256"; }
mac_arm=$(sum aarch64-apple-darwin.tar.gz)
mac_intel=$(sum x86_64-apple-darwin.tar.gz)
linux_arm=$(sum aarch64-unknown-linux-gnu.tar.gz)
linux_intel=$(sum x86_64-unknown-linux-gnu.tar.gz)
windows=$(sum x86_64-pc-windows-msvc.zip)

cat >termamp.rb <<END
class Termamp < Formula
  desc "$about"
  homepage "https://termamp.com"
  version "$version"
  license "MIT"

  on_macos do
    on_arm do
      url "$from/termamp-aarch64-apple-darwin.tar.gz"
      sha256 "$mac_arm"
    end
    on_intel do
      url "$from/termamp-x86_64-apple-darwin.tar.gz"
      sha256 "$mac_intel"
    end
  end

  on_linux do
    on_arm do
      url "$from/termamp-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "$linux_arm"
    end
    on_intel do
      url "$from/termamp-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "$linux_intel"
    end
  end

  def install
    bin.install "termamp"
    prefix.install "THIRD-PARTY-LICENSES.txt"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/termamp --version")
  end
end
END

cat >termamp.json <<END
{
    "version": "$version",
    "description": "$about",
    "homepage": "https://termamp.com",
    "license": "MIT",
    "suggest": {
        "ffmpeg, for the stations that need it": "main/ffmpeg"
    },
    "architecture": {
        "64bit": {
            "url": "$from/termamp-x86_64-pc-windows-msvc.zip",
            "hash": "$windows"
        }
    },
    "extract_dir": "termamp",
    "bin": "termamp.exe"
}
END
