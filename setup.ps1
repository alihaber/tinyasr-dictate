param(
    [string]$ModelPack = "tr-az",
    [switch]$ModelsOnly
)

$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$ModelsDir = Join-Path $Root "models"
$UpstreamDir = Join-Path $Root "upstream"
$AppDir = Join-Path $Root "app"
$BaseUrl = "https://raw.githubusercontent.com/dkaraush/tinyasr/main/models"

function Expand-GzipFile {
    param(
        [string]$SourcePath,
        [string]$DestinationPath
    )
    $inStream = [System.IO.File]::OpenRead($SourcePath)
    try {
        $gzipStream = New-Object System.IO.Compression.GZipStream($inStream, [System.IO.Compression.CompressionMode]::Decompress)
        try {
            $outStream = [System.IO.File]::Create($DestinationPath)
            try {
                $gzipStream.CopyTo($outStream)
            } finally {
                $outStream.Dispose()
            }
        } finally {
            $gzipStream.Dispose()
        }
    } finally {
        $inStream.Dispose()
    }
}

function Download-Model {
    param(
        [string]$GzName,
        [string]$OutName
    )
    $outPath = Join-Path $ModelsDir $OutName
    if (Test-Path $outPath) {
        Write-Host "[OK] Zaten mevcut: $OutName"
        return
    }
    $tmpGz = Join-Path $ModelsDir $GzName
    $url = "$BaseUrl/$GzName"
    Write-Host "Indiriliyor: $url"
    Invoke-WebRequest -Uri $url -OutFile $tmpGz -UseBasicParsing
    Write-Host "Aciliyor: $OutName"
    Expand-GzipFile -SourcePath $tmpGz -DestinationPath $outPath
    Remove-Item -Force $tmpGz -ErrorAction SilentlyContinue
    $sizeMb = [Math]::Round((Get-Item $outPath).Length / 1MB, 2)
    Write-Host "[OK] $OutName ($sizeMb MB)"
}

New-Item -ItemType Directory -Force $ModelsDir | Out-Null

# Secilen dil modeli ve yardimci modeller
$packGz = if ($ModelPack.EndsWith(".tzf.gz")) { $ModelPack } else { "$ModelPack.tzf.gz" }
$packOut = $packGz.Substring(0, $packGz.Length - 3)

Download-Model -GzName $packGz -OutName $packOut
Download-Model -GzName "silero_vad.onnx.gz" -OutName "silero_vad.onnx"
Download-Model -GzName "tinypar.tpar.gz" -OutName "tinypar.tpar"

if ($ModelsOnly) {
    Write-Host "Modeller hazir: $ModelsDir"
    exit 0
}

# Upstream kaynak kodunu sadece gereken dosyalarla (sparse-checkout) indir
if (-not (Test-Path (Join-Path $UpstreamDir "Cargo.toml"))) {
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
        throw "git bulunamadi. Lutfen Git for Windows kurun."
    }
    Write-Host "dkaraush/tinyasr kaynak kodu (sparse-checkout) indiriliyor..."
    git clone --filter=blob:none --no-checkout --depth 1 https://github.com/dkaraush/tinyasr.git $UpstreamDir
    git -C $UpstreamDir sparse-checkout init --no-cone
    git -C $UpstreamDir sparse-checkout set /Cargo.toml /LICENSE /README.md /src/ /include/
    git -C $UpstreamDir checkout
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo (Rust) bulunamadi. Lutfen https://rustup.rs/ adresinden Rust kurun."
}

Write-Host "Release derlemesi basliyor..."
cargo build --release --manifest-path (Join-Path $AppDir "Cargo.toml")

Copy-Item -Force (Join-Path $AppDir "target\release\tinyasr-dictate.exe") (Join-Path $Root "tinyasr-dictate.exe")
Copy-Item -Force (Join-Path $AppDir "target\release\tinyasr-cli.exe") (Join-Path $Root "tinyasr-cli.exe")

Write-Host ""
Write-Host "Kurulum tamamlandi!"
Write-Host "  Dikte uygulamasi : $(Join-Path $Root 'tinyasr-dictate.exe')"
Write-Host "  CLI araci        : $(Join-Path $Root 'tinyasr-cli.exe')"
Write-Host "  Modeller         : $ModelsDir"
