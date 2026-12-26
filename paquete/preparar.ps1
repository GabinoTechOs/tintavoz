# Junta en un ZIP lo que se descarga: el programa, los archivos de Visual C++ y las licencias.
. "$PSScriptRoot\comun.ps1"
$salida = Join-Path $raiz 'target\paquete'
if (Test-Path $salida) { Remove-Item $salida -Recurse -Force }
$carpeta = Join-Path $salida 'TintaVoz'
New-Item -ItemType Directory -Force "$carpeta\docs" | Out-Null

Copy-Programa $carpeta
Copy-Item "$raiz\README.md", "$raiz\PRIVACIDAD.md", "$PSScriptRoot\LEEME.txt" $carpeta
Copy-Item "$raiz\docs\ventana.jpg", "$raiz\docs\archivo.jpg" "$carpeta\docs"

$zip = Join-Path $salida "TintaVoz-$version-windows-x64.zip"
Compress-Archive $carpeta $zip
Remove-Item $carpeta -Recurse -Force
$huella = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$salida\SHA256SUMS.txt", "$huella  $(Split-Path $zip -Leaf)`n")
"$huella  $zip"
