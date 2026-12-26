# Builds kernel/ with MSVC and copies the DLLs it needs beside the executable.
#   -Setup   once: builds the part of OCCT that the kernel uses into the environment. Needs the network
param([Parameter(Mandatory)][string]$Env, [switch]$Setup)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$out = Join-Path $root 'target/kernel'
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$env:PATH = "$(Split-Path $vswhere);$env:PATH" # vcvars64.bat looks for it here
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'MSVC build tools were not found' }
# One compiler for all of us, whatever else is installed: a kernel that differs in one byte converts every file again
cmd /c "`"$vs\VC\Auxiliary\Build\vcvars64.bat`" -vcvars_ver=14.44 >nul && set" | ForEach-Object {
    if ($_ -match '^([^=]+)=(.*)$') { Set-Item "env:$($matches[1])" $matches[2] }
}
if ($env:VCToolsVersion -notlike '14.44.*') { throw 'MSVC 14.44 is missing. Add "MSVC v143 - VS 2022 C++ x64/x86 build tools" in the Visual Studio Installer' }
$env:PATH = "$Env\Library\bin;$env:PATH"

if ($Setup) {
    # The ready-made package of conda-forge needs FreeImage, which has known holes that nobody closes, and 23 more DLLs for
    # pictures and fonts. None of that is needed to read a STEP file.
    $version = '8.0.2'
    $sum = '4B3ECAA559CD4F772A8A763668CA692BF79A36B05C41E8871139EB8D4625DE9C'
    $work = Join-Path $env:TEMP "skimview-occt-$version"
    if (Test-Path $work) { Remove-Item $work -Recurse -Force }
    New-Item $work -ItemType Directory | Out-Null
    $ProgressPreference = 'SilentlyContinue' # drawing it takes longer than the download
    Invoke-WebRequest "https://github.com/Open-Cascade-SAS/OCCT/archive/refs/tags/V$($version.Replace('.', '_')).tar.gz" -OutFile "$work\occt.tar.gz" -UseBasicParsing
    if ((Get-FileHash "$work\occt.tar.gz").Hash -ne $sum) { throw 'OCCT is not the file that was checked' }
    & "$env:SystemRoot\System32\tar.exe" -xzf "$work\occt.tar.gz" -C $work --strip-components 1
    if ($LASTEXITCODE) { exit 1 }
    $env:LDFLAGS = '/Brepro'
    # Not /guard:cf and /CETCOMPAT: together they make loading about 24 % slower. /Ob3 makes it as fast as the package of conda-forge
    $fast = '-DCMAKE_CXX_FLAGS_RELEASE=/MD /O2 /Ob3 /DNDEBUG'
    $off = 'BUILD_MODULE_FoundationClasses', 'BUILD_MODULE_ModelingData', 'BUILD_MODULE_ModelingAlgorithms', 'BUILD_MODULE_Visualization',
        'BUILD_MODULE_ApplicationFramework', 'BUILD_MODULE_DataExchange', 'BUILD_MODULE_Draw',
        'USE_FREETYPE', 'USE_FREEIMAGE', 'USE_OPENGL', 'USE_GLES2', 'USE_D3D', 'USE_TK', 'USE_TBB', 'USE_RAPIDJSON', 'BUILD_RELEASE_DISABLE_EXCEPTIONS'
    cmake -S $work -B "$work\build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INTERPROCEDURAL_OPTIMIZATION=ON -DBUILD_USE_PCH=ON $fast "-DCMAKE_INSTALL_PREFIX=$Env/occt" `
        -DINSTALL_DIR_LAYOUT=Unix '-DBUILD_ADDITIONAL_TOOLKITS=TKDESTEP TKMesh' ($off | ForEach-Object { "-D$_=OFF" })
    if ($LASTEXITCODE) { exit 1 }
    if (Test-Path "$Env\occt") { Remove-Item "$Env\occt" -Recurse -Force }
    cmake --build "$work\build" --target install
    if ($LASTEXITCODE) { exit 1 }
    Remove-Item $work -Recurse -Force
    return
}

cmake -S "$root/kernel" -B "$out/build" -G Ninja -DCMAKE_BUILD_TYPE=Release "-DCMAKE_PREFIX_PATH=$Env/occt;$Env/Library" --log-level=WARNING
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
        if ($name -notlike '*.dll' -or $seen[$name]) { continue }
        $dll = "$Env\occt\bin\$name", "$Env\Library\bin\$name" | Where-Object { Test-Path $_ } | Select-Object -First 1
        if (-not $dll) { continue }
        $seen[$name] = $true
        $queue.Enqueue($dll)
        $copy = Join-Path $out $name
        if (-not (Test-Path $copy) -or (Get-Item $copy).LastWriteTime -ne (Get-Item $dll).LastWriteTime) { Copy-Item $dll $out -Force }
    }
}
Get-ChildItem "$out/*.dll" | Where-Object { -not $seen[$_.Name] } | Remove-Item # from an earlier build
"kernel ready: MSVC $env:VCToolsVersion, $($seen.Count) DLLs, {0:N0} MB" -f ((Get-ChildItem $out -File | Measure-Object Length -Sum).Sum / 1MB)
