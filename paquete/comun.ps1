# Lo que comparten preparar.ps1 (el ZIP) y tienda.ps1 (el paquete de Microsoft Store).
$ErrorActionPreference = 'Stop'
$raiz = Split-Path $PSScriptRoot
$version = [regex]::Match((Get-Content "$raiz\Cargo.toml" -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value

function Copy-Programa($carpeta) {
    $vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
    $crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" -Directory |
        Sort-Object { [version]$_.Parent.Parent.Name } | Select-Object -Last 1
    if (-not $crt) { throw 'No encuentro los archivos redistribuibles de Visual C++.' }
    foreach ($dll in 'msvcp140', 'msvcp140_1', 'vcruntime140', 'vcruntime140_1') { Copy-Item "$($crt.FullName)\$dll.dll" $carpeta }
    Copy-Item "$raiz\target\release\tintavoz.exe", "$raiz\LICENSE", "$PSScriptRoot\LICENCIAS-BIBLIOTECAS.txt" $carpeta
}
