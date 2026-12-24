#Requires -Version 7.0
param([Parameter(Mandatory)][string]$Web, [string]$WasmOpt = 'wasm-opt')
$ErrorActionPreference = 'Stop'
$inputFile = (Resolve-Path (Join-Path $Web 'crabtime_bg.wasm')).Path
$version = & $WasmOpt --version
if ($LASTEXITCODE -or $version -notmatch '^wasm-opt version 131\b') {
    throw 'Use Binaryen wasm-opt 131 for reproducible web packaging.'
}
$output = "$inputFile.$([guid]::NewGuid().ToString('N')).tmp"
try {
    & $WasmOpt $inputFile -Oz --all-features --strip-debug --strip-producers -o $output
    if ($LASTEXITCODE) { throw 'Web optimization failed.' }
    & node -e "if (!WebAssembly.validate(require('node:fs').readFileSync(process.argv[1]))) process.exit(1)" $output
    if ($LASTEXITCODE) { throw 'Optimized module failed WebAssembly validation.' }
    $old = (Get-Item $inputFile).Length
    $new = (Get-Item $output).Length
    if ($new -ge $old) { throw 'Optimized file is not smaller.' }
    [IO.File]::Move($output, $inputFile, $true)
    "WebAssembly: $old -> $new bytes"
} finally {
    if (Test-Path $output) { Remove-Item -LiteralPath $output }
}
