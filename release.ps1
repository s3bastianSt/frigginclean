$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$env:USERPROFILE=/build/user"+[char]31+"--remap-path-prefix=$($env:USERPROFILE.Replace('\','/'))=/build/user"
npm run build
if($LASTEXITCODE){exit 1}
cargo build --locked --release --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol
if($LASTEXITCODE){exit 1}
