#!/usr/bin/env bash
# AETHER build/runtime environment.
# The Rust toolchain lives outside the repo (sandbox has no crates.io access;
# toolchain components were installed from npm tarballs — see README).
export PATH="/opt/rust/bin:${PATH}"
export AETHER_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
