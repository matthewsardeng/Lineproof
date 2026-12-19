$ErrorActionPreference = 'Stop'

$BinaryPath = Join-Path $PSScriptRoot '..\..\target\release\lineproofd.exe'
$DataDir = Join-Path $env:LOCALAPPDATA 'Lineproof'
$DbPath = Join-Path $DataDir 'lineproof.db'
$TokenPath = Join-Path $DataDir 'lan-token'

New-Item -ItemType Directory -Force -Path $DataDir | Out-Null

$ResolvedBinary = (Resolve-Path -Path $BinaryPath).Path
$Arguments = "run --db `"$DbPath`" --listen 127.0.0.1:7420 --token-file `"$TokenPath`""
$Action = New-ScheduledTaskAction -Execute $ResolvedBinary -Argument $Arguments
$Trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$Settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)

Register-ScheduledTask -TaskName 'LineproofDaemon' -Action $Action -Trigger $Trigger -Settings $Settings -Force | Out-Null
Write-Output "Registered user-level scheduled task 'LineproofDaemon' for $ResolvedBinary"
