#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

# Back up package.json so napi pre-publish's optionalDependencies edit is reverted on exit
PKG_BACKUP=$(mktemp)
cp package.json "$PKG_BACKUP"
cleanup() {
  mv "$PKG_BACKUP" package.json
  rm -rf artifacts npm
}
trap cleanup EXIT

echo "1/4 Building Rust (release) and TypeScript..."
pnpm build-rs-prod
pnpm build-ts

echo "2/4 Running type and integration tests..."
pnpm test-all

echo "3/4 Staging native platform package..."
rm -rf artifacts npm
mkdir -p artifacts
cp ./*.node artifacts/
npx napi create-npm-dirs
npx napi artifacts
npx napi pre-publish -t npm --no-gh-release

echo "4/4 Publishing main package to npm..."
pnpm publish --access public

echo "Done!"