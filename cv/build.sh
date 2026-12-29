#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"
nix shell nixpkgs#rendercv -c rendercv render resume.yaml
cp build/resume.pdf ../blog-static/static/documents/resume.pdf
