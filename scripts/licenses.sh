#!/usr/bin/env bash
# Writes the third-party licence notices that ship with every build into dist-licenses/.
# Needs cargo-about (cargo install cargo-about --locked --features cli) and an installed
# node_modules. Fails if a dependency has a licence that is not on the allow lists
# (about.toml, deny.toml, scripts/npm-licenses.mjs).
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist-licenses
cargo about generate about.hbs --output-file dist-licenses/THIRD-PARTY-RUST.html
node scripts/npm-licenses.mjs dist-licenses/THIRD-PARTY-NPM.txt
ls -lh dist-licenses
