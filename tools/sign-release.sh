#!/bin/bash
# Sign + notarize the darwin binaries of a published release, re-upload them,
# and print the new sha256 values for the homebrew-tap formula.
#
# Maintainer-only: needs the Developer ID cert in the local keychain, a
# notarytool keychain profile, and gh auth. CI builds stay unsigned; this
# runs locally after the release workflow finishes.
#
# Usage: tools/sign-release.sh v0.1.1 "Developer ID Application: ..." notarize-profile
set -euo pipefail

TAG="${1:?usage: sign-release.sh <tag> <signing-identity> <notarytool-profile>}"
IDENTITY="${2:?signing identity required}"
PROFILE="${3:?notarytool keychain profile required}"
REPO="random1st/granola-cli"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
cd "$WORK"

for t in aarch64-apple-darwin x86_64-apple-darwin; do
  mkdir "$t"
  gh release download "$TAG" -R "$REPO" -p "granola-$t.tar.gz"
  tar xzf "granola-$t.tar.gz" -C "$t"
  codesign --force --sign "$IDENTITY" --options runtime --timestamp "$t/granola"
  (cd "$t" && zip -q "../notarize-$t.zip" granola)
  xcrun notarytool submit "notarize-$t.zip" --keychain-profile "$PROFILE" --wait
  tar czf "granola-$t.tar.gz" -C "$t" granola LICENSE README.md
done

gh release download "$TAG" -R "$REPO" -p SHA256SUMS -O SHA256SUMS.old
grep -v apple-darwin SHA256SUMS.old > SHA256SUMS
shasum -a 256 granola-*apple-darwin.tar.gz >> SHA256SUMS
sort -k2 SHA256SUMS -o SHA256SUMS

gh release upload "$TAG" -R "$REPO" --clobber \
  granola-aarch64-apple-darwin.tar.gz granola-x86_64-apple-darwin.tar.gz SHA256SUMS

echo
echo "Done. Update Formula/granola-cli.rb in random1st/homebrew-tap:"
grep apple-darwin SHA256SUMS
