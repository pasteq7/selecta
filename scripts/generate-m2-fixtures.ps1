param([string]$Ffmpeg = 'C:\ProgramData\chocolatey\bin\ffmpeg.exe', [string]$Mac = '')
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
$dest = Join-Path (Get-Location) '.local/m2-fixtures'
New-Item -ItemType Directory -Force $dest | Out-Null
if (!(Test-Path -LiteralPath $Ffmpeg)) { throw 'An explicit test-only FFmpeg encoder is required.' }
$formats = @(@('wav','pcm_s16le'),@('mp3','libmp3lame'),@('flac','flac'),@('m4a','aac'),@('ogg','libvorbis'),@('opus','libopus'),@('aac','aac'))
foreach ($format in $formats) {
    & $Ffmpeg -hide_banner -loglevel error -y -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=8' -af 'volume=0.05' -ac 2 -c:a $format[1] -metadata title="Generated $($format[0])" -metadata artist='Selecta M2 fixtures' -metadata album='Transport checks' -metadata REPLAYGAIN_TRACK_GAIN='-6.00 dB' -metadata REPLAYGAIN_ALBUM_GAIN='-3.00 dB' (Join-Path $dest "tone.$($format[0])")
    if ($LASTEXITCODE -ne 0) { throw "Encoder failed for $($format[0])" }
}
& $Ffmpeg -hide_banner -loglevel error -y -f lavfi -i 'sine=frequency=880:sample_rate=44100:duration=2' -af 'volume=0.05' -ac 2 -c:a pcm_s16le (Join-Path $dest 'boundary-44100.wav')
& $Ffmpeg -hide_banner -loglevel error -y -f lavfi -i 'sine=frequency=880:sample_rate=48000:duration=2' -af 'volume=0.05' -ac 2 -c:a pcm_s16le (Join-Path $dest 'boundary-48000.wav')
if ($Mac) {
    & $Mac (Join-Path $dest 'tone.wav') (Join-Path $dest 'tone.ape') -c2000
    if ($LASTEXITCODE -ne 0) { throw 'APE encoding failed' }
}
Get-ChildItem -LiteralPath $dest -File | Get-FileHash | Select-Object Path,Hash | ConvertTo-Json | Set-Content (Join-Path $dest 'hashes.json')
Write-Output $dest
