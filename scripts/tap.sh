#!/bin/sh
# Tells Homebrew about the newest release: takes its termamp.rb to the tap,
# github.com/vasilgen/homebrew-tap. Run it after you publish a release on GitHub:
#
#     scripts/tap.sh
#
# It changes the tap on GitHub at once, as you (with gh, GitHub's command). Then
# `brew upgrade` finds the new version.
set -eu

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
gh release download --repo vasilgen/termamp --pattern termamp.rb --dir "$folder"
version=$(sed -n 's/^  version "\(.*\)"$/\1/p' "$folder/termamp.rb")

file=repos/vasilgen/homebrew-tap/contents/Formula/termamp.rb
old=$(gh api "$file" --jq .sha 2>/dev/null) || old= # none the first time
gh api -X PUT "$file" -f message="termamp $version" -f content="$(base64 <"$folder/termamp.rb")" \
    ${old:+-f sha="$old"} --silent
echo "brew install vasilgen/tap/termamp is now version $version."
