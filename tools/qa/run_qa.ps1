<#
.SYNOPSIS  Runner único dos testes de usuário do Orion (Windows, janela visível).
.EXAMPLE   .\run_qa.ps1 -Area chat,janela -Modo relatorio -Docx C:\chaves.docx
.OUTPUTS   Caminho do JSON de resultado (última linha). Códigos: 0 ok, 1 há falhas, 2 uso/ambiente.
#>
[CmdletBinding()]
param(
    [string[]]$Area = @('todas'),
    [ValidateSet('relatorio', 'corrigir')][string]$Modo = 'relatorio',
    [string]$Docx,
    [string]$Setup,
    [string]$Bin,
    [switch]$Limpar
)
$ErrorActionPreference = 'Stop'
$qa = $PSScriptRoot
$venv = Join-Path $qa '.venv'
if (-not (Test-Path "$venv\Scripts\python.exe")) {
    python -m venv $venv
    if ($LASTEXITCODE -ne 0) { [Console]::Error.WriteLine('falhou ao criar o venv'); exit 2 }
    & "$venv\Scripts\python.exe" -m pip install -q -r "$qa\requirements.txt"
    if ($LASTEXITCODE -ne 0) { Remove-Item -Recurse -Force $venv; [Console]::Error.WriteLine('falhou ao instalar requirements.txt'); exit 2 }
}
# `-Area chat,janela` chega como lista; o qa_run.py espera vírgulas.
$pyArgs = @("$qa\qa_run.py", '--area', ($Area -join ','), '--modo', $Modo)
if ($Docx)  { $pyArgs += @('--docx', $Docx) }
if ($Setup) { $pyArgs += @('--setup', $Setup) }
if ($Bin)   { $pyArgs += @('--bin', $Bin) }
if ($Limpar) { $pyArgs += '--limpar' }
& "$venv\Scripts\python.exe" @pyArgs
exit $LASTEXITCODE
