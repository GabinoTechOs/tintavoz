# Crea el MSIX que se sube a Microsoft Store. Va sin firmar: lo firma Microsoft al publicarlo.
# Necesita el programa ya compilado (cargo build --release) y el SDK de Windows.
. "$PSScriptRoot\comun.ps1"
$salida = Join-Path $raiz 'target\tienda'
if (Test-Path $salida) { Remove-Item $salida -Recurse -Force }
$carpeta = Join-Path $salida 'paquete'
New-Item -ItemType Directory -Force $carpeta | Out-Null

function Invoke-Sdk($programa) {
    $dicho = & "$sdk\$programa" @args
    if ($LASTEXITCODE) { throw "$programa ha fallado:`n$($dicho -join "`n")" }
}
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
if (-not $sdk) { throw 'No encuentro el SDK de Windows.' }

# Los tres datos salen de Partner Center > Identidad del producto. Sin ellos, el paquete solo sirve para probar.
# identidad.local.json va primero y no se sube a GitHub, porque lleva el nombre del editor.
$identidad = "$PSScriptRoot\tienda\identidad.local.json"
if (-not (Test-Path $identidad)) { $identidad = "$PSScriptRoot\tienda\identidad.json" }
$quien = Get-Content $identidad -Raw -Encoding UTF8 | ConvertFrom-Json
$puestos = @($quien.nombre, $quien.editor, $quien.editorVisible | Where-Object { $_ }).Count
if ($puestos -notin 0, 3) { throw 'La identidad está a medias: rellena los tres datos.' }
$prueba = $puestos -eq 0
if ($prueba) { $quien = [pscustomobject]@{ nombre = 'TintaVoz.Prueba'; editor = 'CN=TintaVoz Prueba'; editorVisible = 'TintaVoz (prueba)' } }

# La Store no admite versiones que empiecen por 0: 0.2.0 es la 1.2.0.0, y 1.0.0 será la 2.0.0.0.
$v = [version]$version
$numero = "$($v.Major + 1).$($v.Minor).$($v.Build).0"
$manifiesto = Get-Content "$PSScriptRoot\tienda\AppxManifest.xml" -Raw -Encoding UTF8
foreach ($par in @{ NOMBRE = $quien.nombre; EDITOR = $quien.editor; EDITOR_VISIBLE = $quien.editorVisible; VERSION = $numero }.GetEnumerator()) {
    $manifiesto = $manifiesto.Replace("{$($par.Key)}", [Security.SecurityElement]::Escape($par.Value))
}
[IO.File]::WriteAllText("$carpeta\AppxManifest.xml", $manifiesto)

Copy-Programa $carpeta
Push-Location $raiz
try { cargo run --locked --quiet --release --example logos -- "$carpeta\Assets" } finally { Pop-Location }
if ($LASTEXITCODE) { throw 'No se han podido dibujar los iconos.' }

# El índice que dice a Windows qué icono usar en cada tamaño, sin partirlo en paquetes por escala.
$config = "$salida\priconfig.xml"
Invoke-Sdk makepri.exe createconfig /cf $config /dq es-ES /pv 10.0.0 /o
$xml = [xml](Get-Content $config -Raw)
$partir = $xml.SelectSingleNode('/resources/packaging')
if ($partir) { [void]$partir.ParentNode.RemoveChild($partir); $xml.Save($config) }
Invoke-Sdk makepri.exe new /pr $carpeta /cf $config /mn "$carpeta\AppxManifest.xml" /of "$carpeta\resources.pri" /o

$msix = Join-Path $salida "TintaVoz-$version$(if ($prueba) { '-PRUEBA' }).msix"
Invoke-Sdk makeappx.exe pack /d $carpeta /p $msix /o
"$msix (versión $numero)"
if ($prueba) { 'Falta la identidad en paquete\tienda\identidad.local.json: este paquete no se puede subir a la Store.' }
