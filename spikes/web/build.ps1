# Builds the spike: the wasm module and its JavaScript bindings into
# page/pkg, and the native tools. Run from spikes/web.
#
#   ./build.ps1
#
# Needs the wasm32 target (rustup target add wasm32-unknown-unknown) and the
# wasm-bindgen command line at exactly the crate's version
# (cargo install wasm-bindgen-cli --version 0.2.130 --locked).
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

cargo build --release -p emberline-web --target wasm32-unknown-unknown
if ($LASTEXITCODE) { exit $LASTEXITCODE }
wasm-bindgen --target web --out-dir page/pkg target/wasm32-unknown-unknown/release/emberline_web.wasm
if ($LASTEXITCODE) { exit $LASTEXITCODE }
cargo build --release -p tools
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$wasm = Get-Item page/pkg/emberline_web_bg.wasm
"page/pkg/emberline_web_bg.wasm: {0:N1} MB" -f ($wasm.Length / 1MB)
