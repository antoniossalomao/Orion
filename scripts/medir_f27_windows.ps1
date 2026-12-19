# F27.02 e F27.03 no Windows: abertura, memória, CPU parado e conexões do Orion.
#
# Roda no PowerShell, sem administrador, com o Orion instalado e FECHADO. O script abre o Orion,
# espera a janela, mede a memória (o orion.exe e os processos do WebView2 e do orion-llama que ele
# abriu), mede a CPU parado e, durante todo o tempo, anota cada conexão TCP desses processos que não
# vai para o próprio computador.
#
# Uso:
#   powershell -ExecutionPolicy Bypass -File scripts\medir_f27_windows.ps1 [-Exe caminho\orion.exe] [-Parado 60] [-Conversa 120]
#
# -Conversa: segundos em que você usa o Orion (mande umas 10 mensagens, abra a Memória, use a voz se
# quiser) enquanto o script mede. Para conferir o modo offline, ponha ORION_OFFLINE=true no .env da
# pasta de dados antes de rodar: no fim, "Conexões para fora" tem que ser 0.
#
# O resultado sai na tela e em orion-f27-<data>.json na pasta atual. Nada é enviado para lugar nenhum.

param(
    [string]$Exe = "$env:LOCALAPPDATA\Programs\Orion\orion.exe",
    [int]$Parado = 60,
    [int]$Conversa = 120
)

$ErrorActionPreference = "Stop"
if (-not (Test-Path $Exe)) { throw "Não achei o Orion em $Exe. Use -Exe com o caminho do orion.exe." }
if (Get-Process -Name orion -ErrorAction SilentlyContinue) { throw "Feche o Orion antes de medir (inclusive na bandeja)." }

function Arvore([int]$RaizPid) {
    # o orion.exe e todos os descendentes (msedgewebview2.exe, orion-llama.exe, orion-island.exe)
    $todos = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name
    $ids = [System.Collections.Generic.HashSet[int]]::new()
    [void]$ids.Add($RaizPid)
    do {
        $antes = $ids.Count
        foreach ($p in $todos) { if ($ids.Contains([int]$p.ParentProcessId)) { [void]$ids.Add([int]$p.ProcessId) } }
    } while ($ids.Count -ne $antes)
    return $ids
}

function Memoria([int]$RaizPid) {
    $ids = Arvore $RaizPid
    $procs = Get-Process -Id @($ids) -ErrorAction SilentlyContinue
    [pscustomobject]@{
        orion_mb   = [math]::Round(((Get-Process -Id $RaizPid).WorkingSet64) / 1MB, 1)
        arvore_mb  = [math]::Round((($procs | Measure-Object WorkingSet64 -Sum).Sum) / 1MB, 1)
        privada_mb = [math]::Round((($procs | Measure-Object PrivateMemorySize64 -Sum).Sum) / 1MB, 1)
        processos  = ($procs | ForEach-Object { $_.ProcessName } | Sort-Object -Unique) -join ", "
    }
}

function CpuParado([int]$RaizPid, [int]$Segundos) {
    $ids = Arvore $RaizPid
    $a = (Get-Process -Id @($ids) -ErrorAction SilentlyContinue | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
    Start-Sleep -Seconds $Segundos
    $b = (Get-Process -Id @($ids) -ErrorAction SilentlyContinue | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
    return [math]::Round(100 * ($b - $a) / $Segundos / [Environment]::ProcessorCount, 2)
}

$fora = [System.Collections.Generic.HashSet[string]]::new()
function AnotarConexoes([int]$RaizPid) {
    foreach ($id in (Arvore $RaizPid)) {
        foreach ($c in (Get-NetTCPConnection -OwningProcess $id -ErrorAction SilentlyContinue)) {
            $r = $c.RemoteAddress
            if ($r -and $r -ne "0.0.0.0" -and $r -ne "::" -and -not $r.StartsWith("127.") -and $r -ne "::1") {
                $nome = (Get-Process -Id $id -ErrorAction SilentlyContinue).ProcessName
                [void]$fora.Add("$nome -> ${r}:$($c.RemotePort)")
            }
        }
    }
}

function Esperar([int]$RaizPid, [int]$Segundos) {
    $fim = (Get-Date).AddSeconds($Segundos)
    while ((Get-Date) -lt $fim) { AnotarConexoes $RaizPid; Start-Sleep -Milliseconds 500 }
}

Write-Host "Abrindo o Orion..."
$relogio = [System.Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process -FilePath $Exe -PassThru
while ($proc.MainWindowHandle -eq 0 -and $relogio.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 50; $proc.Refresh(); AnotarConexoes $proc.Id }
$abertura = [math]::Round($relogio.Elapsed.TotalSeconds, 2)
Write-Host "Janela em $abertura s. Entre com a senha (o tempo de login não conta) e deixe o Orion parado."
Read-Host "Aperte Enter quando a tela principal estiver aberta"

Esperar $proc.Id 10
$memAberto = Memoria $proc.Id
Write-Host "Medindo CPU parado por $Parado s (não mexa no Orion)..."
$cpuAberto = CpuParado $proc.Id $Parado
AnotarConexoes $proc.Id

Write-Host "Agora use o Orion por $Conversa s: mande umas 10 mensagens, abra a Memória e as Configurações."
Esperar $proc.Id $Conversa
$memUso = Memoria $proc.Id

Write-Host "Pare de mexer. Medindo CPU parado de novo por $Parado s..."
$cpuDepois = CpuParado $proc.Id $Parado
AnotarConexoes $proc.Id
$memFim = Memoria $proc.Id

$r = [pscustomobject]@{
    data                  = (Get-Date).ToString("s")
    versao                = (Get-Item $Exe).VersionInfo.ProductVersion
    nucleos               = [Environment]::ProcessorCount
    ram_total_gb          = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
    abertura_janela_s     = $abertura
    memoria_aberto        = $memAberto
    cpu_parado_aberto_pct = $cpuAberto
    memoria_em_uso        = $memUso
    memoria_fim           = $memFim
    cpu_parado_depois_pct = $cpuDepois
    conexoes_para_fora    = @($fora)
}
$arquivo = "orion-f27-$((Get-Date).ToString('yyyyMMdd-HHmm')).json"
$r | ConvertTo-Json -Depth 4 | Set-Content -Encoding UTF8 $arquivo
$r | Format-List
Write-Host "Conexões para fora: $($fora.Count) (no modo offline tem que ser 0). Resultado em $arquivo."
