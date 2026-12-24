# Builds kernel/ with MSVC and copies the OCCT DLLs it needs beside the executable.
param([Parameter(Mandatory)][string]$Env)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = Join-Path $root 'target/kernel'
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$env:PATH = "$(Split-Path $vswhere);$env:PATH" # vcvars64.bat looks for it here
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'MSVC build tools were not found' }
cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" >nul && set" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') { Set-Item "env:$($matches[1])" $matches[2] }
}
$env:PATH = "$Env\Library\bin;$env:PATH"
cmake -S "$root/kernel" -B "$out/build" -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_PREFIX_PATH=$Env/Library" --log-level=WARNING
if ($LASTEXITCODE) { exit 1 }
cmake --build "$out/build"
if ($LASTEXITCODE) { exit 1 }

# Follow imports from the executable, so only the DLLs in use are shipped
Copy-Item "$out/build/*-kernel.exe" $out -Force
$queue = [Collections.Queue]@((Get-Item "$out/*-kernel.exe").FullName)
$seen = @{}
while ($queue.Count) {
    foreach ($line in (dumpbin /nologo /dependents $queue.Dequeue())) {
        $name = $line.Trim()
        $dll = "$Env\Library\bin\$name"
        if ($name -notlike '*.dll' -or $seen[$name] -or -not (Test-Path $dll)) { continue }
        $seen[$name] = $true
        $queue.Enqueue($dll)
        $copy = Join-Path $out $name
        if (-not (Test-Path $copy) -or (Get-Item $copy).LastWriteTime -ne (Get-Item $dll).LastWriteTime) { Copy-Item $dll $out -Force }
    }
}
"kernel ready: $($seen.Count) DLLs, {0:N0} MB" -f ((Get-ChildItem $out -File | Measure-Object Length -Sum).Sum / 1MB)
