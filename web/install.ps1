# Installs termamp, internet radio in the terminal, on Windows:
#
#     irm https://termamp.com/install.ps1 | iex
#
# It downloads the newest version from GitHub, checks it, puts one file in
# %LOCALAPPDATA%\Programs\termamp-terminal, and adds that folder to your PATH, so that
# "termamp" starts it. Run it again to update. To remove termamp, delete that folder.
& {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue' # the progress bar makes old PowerShells slow

    $from = 'https://github.com/vasilgen/termamp/releases/latest/download'
    if ($env:TERMAMP_FROM) { $from = $env:TERMAMP_FROM }
    # For 64-bit Intel and AMD; Windows 11 on ARM runs it too.
    $archive = 'termamp-x86_64-pc-windows-msvc.zip'
    $folder = Join-Path $env:LOCALAPPDATA 'Programs\termamp-terminal'

    $scratch = Join-Path ([IO.Path]::GetTempPath()) "termamp-$([guid]::NewGuid())"
    New-Item -ItemType Directory $scratch | Out-Null
    try {
        Write-Host 'Downloading termamp...'
        foreach ($file in $archive, "$archive.sha256") {
            Invoke-WebRequest -UseBasicParsing "$from/$file" -OutFile (Join-Path $scratch $file)
        }
        $right = (Get-Content (Join-Path $scratch "$archive.sha256") -Raw).Split(' ')[0]
        if ((Get-FileHash (Join-Path $scratch $archive) -Algorithm SHA256).Hash -ne $right) {
            throw 'The download is damaged (its SHA-256 is wrong). Try again.'
        }
        Expand-Archive (Join-Path $scratch $archive) $scratch
        New-Item -ItemType Directory -Force $folder | Out-Null
        Copy-Item (Join-Path $scratch 'termamp/termamp.exe') $folder -Force
    } finally {
        Remove-Item $scratch -Recurse -Force
    }

    # Your own PATH, as it's written: %NAMES% in it stay names.
    $path = (Get-Item 'HKCU:\Environment').GetValue('Path', '', 'DoNotExpandEnvironmentNames')
    if ($path.Split(';') -notcontains $folder) {
        $path = (@($path.TrimEnd(';'), $folder) | Where-Object { $_ }) -join ';'
        Set-ItemProperty 'HKCU:\Environment' Path $path -Type ExpandString
        # Setting any variable this way tells the programs that are open; so do that, and undo it.
        [Environment]::SetEnvironmentVariable('TERMAMP_PATH', '1', 'User')
        [Environment]::SetEnvironmentVariable('TERMAMP_PATH', $null, 'User')
    }
    if ($env:Path.Split(';') -notcontains $folder) { $env:Path += ";$folder" }

    Write-Host "$(& (Join-Path $folder 'termamp.exe') --version) is in $folder."
    Write-Host 'Start it with: termamp'
}
