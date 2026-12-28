# Installs Keela from a release, after checking what it downloaded against its checksum.

# The copy in a release names that release here.
$stamp = ''

# Pasted into a terminal, it leaves no functions, variables, or settings there.
& {
    $ErrorActionPreference = 'Stop'

    # Windows PowerShell draws a progress bar that takes longer than the download itself.
    $ProgressPreference = 'SilentlyContinue'

    function Show-Usage {
        @(
            'Usage: install.ps1'
            'Install Keela from a release, or replace an installed one.'
            ''
            'Environment:'
            '  KEELA_VERSION       Another version than the latest, such as 0.1.0'
            '  KEELA_PREFIX        Where its bin folder is, instead of %LOCALAPPDATA%\Programs\Keela'
            '  KEELA_RELEASE_BASE  Another address of the release files, https:// or file://'
            '  KEELA_KEEP_PATH     Set to 1 to leave your PATH as it is'
        ) | Write-Output
    }

    function Stop-Install([string] $Message) {
        [Console]::Error.WriteLine("[ERROR] $Message")

        # Without a file it runs in the terminal of whoever pasted it, which an exit would close.
        if ($PSCommandPath) { exit 2 }

        throw 'Keela was not installed.'
    }

    function Write-Install([string] $Message) {
        Write-Output "[INFO] $Message"
    }

    function Get-Processor {
        # An x64 PowerShell on an ARM computer sees an x64 processor everywhere but here.
        $machine = 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment'
        $names = @($env:PROCESSOR_ARCHITEW6432, $env:PROCESSOR_ARCHITECTURE)

        try {
            $names += (Get-ItemProperty -LiteralPath $machine).PROCESSOR_ARCHITECTURE
        } catch {
            # Without it, the variables have to be enough.
        }

        if ($names -contains 'ARM64') { return 'aarch64' }
        if ($names -contains 'AMD64') { return 'x86_64' }

        Stop-Install 'Keela has no build for this processor. It runs on x64 and ARM64.'
    }

    function Test-Version([string] $Version) {
        if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[0-9]+)?\z') {
            Stop-Install "'$Version' is no version of Keela. Use one such as 0.1.0."
        }
    }

    function Get-ReleaseFile([string] $Name) {
        $target = Join-Path $folder $Name

        if ($base.StartsWith('file://')) {
            Copy-Item -LiteralPath ([Uri]"$base/$Name").LocalPath $target
        } else {
            Invoke-WebRequest -UseBasicParsing -TimeoutSec 300 "$base/$Name" -OutFile $target
        }
    }

    # A new Windows runs no scripts, and the commands for checksums and archives are scripts there. What
    # .NET has works everywhere.
    function Get-Checksum([string] $File) {
        $algorithm = [Security.Cryptography.SHA256]::Create()
        $stream = [IO.File]::OpenRead($File)

        try {
            return [BitConverter]::ToString($algorithm.ComputeHash($stream)) -replace '-', ''
        } finally {
            $stream.Dispose()
            $algorithm.Dispose()
        }
    }

    # Nobody loses another program that has the same name.
    function Test-Installed([string] $Keela) {
        if (-not (Test-Path -LiteralPath $Keela)) {
            foreach ($name in 'keela-runtime.exe', 'keela-plugins') {
                $other = Join-Path $bin $name

                if (Test-Path -LiteralPath $other) {
                    Stop-Install "$other has no Keela beside it. Remove it, or choose another KEELA_PREFIX."
                }
            }

            return
        }

        $answer = try { [string](& $Keela version) } catch { '' }

        if ($answer -notmatch '^keela [0-9]') {
            Stop-Install "$Keela does not answer as Keela. Remove it, or choose another KEELA_PREFIX."
        }
    }

    # Everything is copied before anything gets its name, so a full disk leaves what was there. A folder
    # cannot be replaced at once, so the old one steps aside first. Keela itself comes last, and cannot be
    # replaced while it runs.
    function Install-Programs {
        $keela = Join-Path $bin 'keela.exe'
        $runtime = Join-Path $bin 'keela-runtime.exe'
        $plugins = Join-Path $bin 'keela-plugins'
        $new = Join-Path $bin ".keela.exe.$PID.new"
        $newRuntime = Join-Path $bin ".keela-runtime.exe.$PID.new"
        $newPlugins = Join-Path $bin ".keela-plugins.$PID.new"
        $oldRuntime = Join-Path $bin ".keela-runtime.exe.$PID.old"
        $oldPlugins = Join-Path $bin ".keela-plugins.$PID.old"
        $isPlaced = $false
        $failure = $null

        try {
            Copy-Item -LiteralPath (Join-Path $unpacked 'keela.exe') $new
            Copy-Item -LiteralPath (Join-Path $unpacked 'keela-runtime.exe') $newRuntime
            Copy-Item -Recurse -LiteralPath (Join-Path $unpacked 'keela-plugins') $newPlugins

            if (Test-Path -LiteralPath $runtime) { Copy-Item -LiteralPath $runtime $oldRuntime }
            if (Test-Path -LiteralPath $plugins) { Move-Item -LiteralPath $plugins $oldPlugins }

            Move-Item -LiteralPath $newPlugins $plugins
            Move-Item -Force -LiteralPath $newRuntime $runtime
            Move-Item -Force -LiteralPath $new $keela
            $isPlaced = $true
        } catch {
            $failure = $_
        } finally {
            # Ctrl-C gets here, too. An old Keela that is still in use gets what belongs to it back.
            if (-not $isPlaced -and (Test-Path -LiteralPath $keela)) {
                # Until the new one took its place, the real one is untouched, and this copy can be half of it.
                if (Test-Path -LiteralPath $newRuntime) {
                    Remove-Item -Force -ErrorAction SilentlyContinue -LiteralPath $oldRuntime
                } elseif (Test-Path -LiteralPath $oldRuntime) {
                    Move-Item -Force -ErrorAction SilentlyContinue -LiteralPath $oldRuntime $runtime
                }

                if (Test-Path -LiteralPath $oldPlugins) {
                    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue -LiteralPath $plugins
                    Move-Item -ErrorAction SilentlyContinue -LiteralPath $oldPlugins $plugins
                }
            }

            $left = @($new, $newRuntime, $newPlugins)

            if ($isPlaced) { $left += $oldRuntime, $oldPlugins }
            if (-not (Test-Path -LiteralPath $keela)) { $left += $runtime, $plugins }

            foreach ($path in $left) {
                Remove-Item -Recurse -Force -ErrorAction SilentlyContinue -LiteralPath $path
            }
        }

        if ($failure) {
            Stop-Install "Cannot write to $bin. Close every program that uses Keela, then try again. $failure"
        }
    }

    function Add-ToPath {
        if ($env:KEELA_KEEP_PATH) { return }

        # The raw value keeps parts such as %USERPROFILE%\bin as they are.
        $settings = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey('Environment')

        try {
            $path = [string]$settings.GetValue('Path', '', 'DoNotExpandEnvironmentNames')

            if (($path -split ';') -notcontains $bin) {
                $parts = @($path, $bin) | Where-Object { $_ }
                $settings.SetValue('Path', ($parts -join ';'), 'ExpandString')

                # Changing any variable through .NET tells Windows to read all of them again.
                [Environment]::SetEnvironmentVariable('KEELA_PATH_REFRESH', '1', 'User')
                [Environment]::SetEnvironmentVariable('KEELA_PATH_REFRESH', $null, 'User')
                Write-Install "Added $bin to your PATH. New terminals find Keela there."
            }
        } finally {
            $settings.Close()
        }

        if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$env:Path;$bin" }
    }

    if ($args.Count -eq 1 -and $args[0] -in '--help', '-h') {
        Show-Usage
        exit 0
    }

    if ($args.Count -gt 0) {
        Show-Usage
        exit 2
    }

    $system = "windows-$(Get-Processor)"
    $prefix = if ($env:KEELA_PREFIX) { $env:KEELA_PREFIX } else { Join-Path $env:LOCALAPPDATA 'Programs\Keela' }

    # It goes into PATH, where a path that depends on the folder would find other programs.
    if ($prefix -notmatch '^([A-Za-z]:[\\/]|\\\\)') {
        Stop-Install "KEELA_PREFIX has to be a full path, and '$prefix' is not."
    }

    $bin = Join-Path $prefix 'bin'
    $releases = 'https://github.com/krabblab/keela/releases'

    $version = if ($env:KEELA_VERSION) { $env:KEELA_VERSION -replace '^v', '' } else { $stamp }

    if ($version) { Test-Version $version }

    $base = if ($env:KEELA_RELEASE_BASE) {
        $env:KEELA_RELEASE_BASE.TrimEnd('/')
    } elseif ($version) {
        "$releases/download/v$version"
    } else {
        "$releases/latest/download"
    }

    if ($base -notmatch '^(https|file)://') {
        Stop-Install 'KEELA_RELEASE_BASE must begin with https:// or file://.'
    }

    Test-Installed (Join-Path $bin 'keela.exe')

    $folder = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    New-Item -ItemType Directory -Path $folder | Out-Null

    try {
        try { Get-ReleaseFile 'SHA256SUMS' } catch {
            Stop-Install "Cannot download $base/SHA256SUMS. Check the connection, and the version if you chose one."
        }

        $checksums = @{}

        foreach ($line in Get-Content -LiteralPath (Join-Path $folder 'SHA256SUMS')) {
            $expected, $name = $line -split '  ', 2
            $checksums[$name] = $expected
        }

        # The latest release says itself which version it is.
        if (-not $version) {
            $found = $checksums.Keys | Where-Object { $_ -match "^keela-v(.+)-$system\.zip\z" } | Select-Object -First 1

            if (-not $found) { Stop-Install "This release has no Keela for $system." }

            $version = $found -replace '^keela-v', '' -replace "-$system\.zip\z", ''
            Test-Version $version
        }

        $archive = "keela-v$version-$system.zip"
        $expected = $checksums[$archive]

        if (-not $expected) { Stop-Install "This release has no $archive." }

        Write-Install "Downloading $archive."
        try { Get-ReleaseFile $archive } catch { Stop-Install "Cannot download $base/$archive." }

        $packed = Join-Path $folder $archive

        if ((Get-Checksum $packed) -ne $expected) {
            Stop-Install "$archive is not the file that was released, so nothing was installed. Try again."
        }

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        [IO.Compression.ZipFile]::ExtractToDirectory($packed, $folder)
        New-Item -ItemType Directory -Force -Path $bin | Out-Null

        $unpacked = Join-Path $folder "keela-v$version-$system"

        $replaces = Test-Path -LiteralPath (Join-Path $bin 'keela.exe')

        Install-Programs

        Write-Install "Installed Keela $version in $bin."
        if ($replaces) { Write-Install 'See which plugins have a new version with: keela target list' }
        Add-ToPath
    } finally {
        Remove-Item -Recurse -Force -LiteralPath $folder
    }
} @args
