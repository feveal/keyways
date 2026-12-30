#!/usr/bin/env bash
# Empaqueta keyways-<version>.zip para instalar en SolidCraft
set -euo pipefail
cd "$(dirname "$0")"

# Lee la versión directamente desde package/plugin.json (al no usar make_manifest.py)
VERSION=$(python3 -c "import json; print(json.load(open('package/plugin.json'))['version'])")
export VERSION

cargo test --quiet
cargo build --release --target wasm32-unknown-unknown

# Convierte el binario estándar a WebAssembly Component Model
"$HOME/.cargo/bin/wasm-tools" component new target/wasm32-unknown-unknown/release/keyways.wasm -o package/keyways.wasm
"$HOME/.cargo/bin/wasm-tools" validate package/keyways.wasm

rm -f "keyways-$VERSION.zip"

python3 - <<'PY'
import os, zipfile

v = os.environ["VERSION"]
with zipfile.ZipFile(f"keyways-{v}.zip", "w", zipfile.ZIP_DEFLATED) as z:
    z.write("package/plugin.json", f"keyways-{v}/plugin.json")
    z.write("package/keyways.wasm", f"keyways-{v}/keyways.wasm")
    z.write("icons/keyway.svg", f"keyways-{v}/icons/keyway.svg")
    if os.path.exists("LICENSE"):
        z.write("LICENSE", f"keyways-{v}/LICENSE")
PY
echo "built keyways-$VERSION.zip"
