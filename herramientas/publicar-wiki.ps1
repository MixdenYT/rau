# Publica la wiki desde Windows (PowerShell), sin necesitar `rau`: sube la copia ya generada que hay en `wiki/`.
# Uso, desde la raíz del repositorio:   powershell -ExecutionPolicy Bypass -File herramientas\publicar-wiki.ps1
# La wiki tiene que existir: si es la primera vez, crea antes una página cualquiera desde la pestaña «Wiki» de GitHub.
$ErrorActionPreference = "Stop"
$repo = if ($env:RAU_REPO) { $env:RAU_REPO } else { "MixdenYT/rau" }
$destino = Join-Path $env:TEMP "rau-wiki"
if (Test-Path $destino) { Remove-Item -Recurse -Force $destino }
git clone -q "https://github.com/$repo.wiki.git" $destino
if ($LASTEXITCODE -ne 0) { throw "no se pudo clonar la wiki: crea la primera página desde la pestaña Wiki de GitHub y vuelve a probar" }
Remove-Item (Join-Path $destino "*.md") -ErrorAction SilentlyContinue
Copy-Item "wiki\*.md" $destino
Push-Location $destino
git add -A
git diff --cached --quiet
if ($LASTEXITCODE -eq 0) {
    Write-Host "la wiki ya está al día"
} else {
    git commit -q -m "Documentación al día con docs/"
    git push -q origin HEAD
    Write-Host "wiki publicada: https://github.com/$repo/wiki"
}
Pop-Location
