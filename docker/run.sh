#!/usr/bin/env bash
# Build and run the containerized safety harness. Nothing outside the container
# is touched.
set -euo pipefail
cd "$(dirname "$0")/.."
docker build -f docker/Dockerfile -t devdiskclean-harness .
docker run --rm --network none devdiskclean-harness
