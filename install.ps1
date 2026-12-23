# Installs stm32mx for this user. No administrator rights needed.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'  # makes the download fast in Windows PowerShell
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor 3072
$dir = Join-Path $env:LOCALAPPDATA 'Programs\stm32mx'
$exe = Join-Path $dir 'stm32mx.exe'
New-Item -ItemType Directory -Force $dir | Out-Null
$base = 'https://github.com/Boughzala-ayoub/stm32cubemx-cli/releases/latest/download/stm32mx-windows-x64.exe'
Invoke-WebRequest -UseBasicParsing $base -OutFile "$exe.new"
$want = ((Invoke-WebRequest -UseBasicParsing "$base.sha256").Content | ForEach-Object { if ($_ -is [byte]) { [char]$_ } else { $_ } }) -join ''
if ((Get-FileHash "$exe.new" -Algorithm SHA256).Hash -ne $want.Trim().Split(' ')[0]) { throw 'The download is damaged. Please run the command again.' }
Move-Item -Force "$exe.new" $exe
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if (";$path;" -notlike "*;$dir;*") { [Environment]::SetEnvironmentVariable('Path', (@($path, $dir) | Where-Object { $_ }) -join ';', 'User') }
& $exe install
