#!/bin/sh
# Builds Rustflix if needed and starts it.
set -e
cd "$(dirname "$0")"
if ! command -v cargo >/dev/null 2>&1; then
    echo "Rust is not installed. Get it from https://rustup.rs and start this file again." >&2
    exit 1
fi
echo "Building Rustflix. The first time takes 10 to 15 minutes."
exec cargo run --release
