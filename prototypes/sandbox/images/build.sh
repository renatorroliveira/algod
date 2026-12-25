#!/bin/sh
# Builds both sandbox images.
set -eu
cd "$(dirname "$0")/.."
docker build -q -f images/compile.Dockerfile -t algod-proto-cpp-compile .
docker build -q -f images/run.Dockerfile -t algod-proto-cpp-run .
