# Junta en un ZIP lo que se descarga: el programa, los archivos de Visual C++ y las licencias.
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$salida = Join-Path $raiz 'target\paquete'
$version = [regex]::Match((Get-Content "$raiz\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
if (Test-Path $salida) { Remove-Item $salida -Recurse -Force }
$carpeta = Join-Path $salida 'TintaVoz'
New-Item -ItemType Directory -Force "$carpeta\docs" | Out-Null

$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory |
    Sort-Object { [version]$_.Parent.Parent.Name } | Select-Object -Last 1
if (-not $crt) { throw 'No encuentro los archivos redistribuibles de Visual C++.' }
foreach ($dll in 'msvcp140', 'msvcp140_1', 'vcruntime140', 'vcruntime140_1') { Copy-Item "$($crt.FullName)\$dll.dll" $carpeta }

Copy-Item "$raiz\target\release\tintavoz.exe", "$raiz\README.md", "$raiz\PRIVACIDAD.md", "$raiz\LICENSE", "$PSScriptRoot\LEEME.txt", "$PSScriptRoot\LICENCIAS-BIBLIOTECAS.txt" $carpeta
Copy-Item "$raiz\docs\ventana.jpg", "$raiz\docs\archivo.jpg" "$carpeta\docs"

$zip = Join-Path $salida "TintaVoz-$version-windows-x64.zip"
Compress-Archive $carpeta $zip
Remove-Item $carpeta -Recurse -Force
$huella = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$salida\SHA256SUMS.txt", "$huella  $(Split-Path $zip -Leaf)`n")
"$huella  $zip"
