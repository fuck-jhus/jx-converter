#!/usr/bin/env bash
# Prepara la pantalla del programa: la misma de la web, sin los motores del navegador.
set -euo pipefail
cd "$(dirname "$0")"
rm -rf dist-app && mkdir -p dist-app/vendor
cp ui/index.html ui/app.css ui/app.js ui/engine-app.js ui/icon.svg dist-app/
cp ui/vendor/archivo.woff2 ui/vendor/LICENSE-archivo dist-app/vendor/
