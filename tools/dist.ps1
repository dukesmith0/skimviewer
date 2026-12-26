# What people download, from a finished `just build`: both installers, the portable zip and their SHA-256, in target/dist.
#   tools/dist.ps1          everything
#   tools/dist.ps1 -Setup   once: gets the tools that make the installers. Needs the network
param([switch]$Setup)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$icons = "$root\assets\skimviewer-icons"
$wix = "$root\benchmarks\results\tools\wix"
$inno = "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
$innoVersion = '6.7.3'
$innoSum = '9C73C3BAE7ED48D44112A0F48E66742C00090BDB5BEF71D9D3C056C66E97B732'
# WiX 5 is the last version that is free for everybody. These packages run without .NET.
$packages = @{
    'WixToolset.Sdk/5.0.2'       = 'E0F1F6003BABB38772E5791B0F41705DD324C74DCED9DA5F6E67D20A411867D8'
    'WixToolset.UI.wixext/5.0.2' = '5EF2C707614B9F70B6BBADD2D4ABCB4124EFEE215E9B16BFBC80113079A604C7'
}
function Invoke-Tool { & $args[0] $args[1..99]; if ($LASTEXITCODE) { throw "$($args[0]) failed" } }

if ($Setup) {
    $ProgressPreference = 'SilentlyContinue' # drawing it takes longer than the download
    if ((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1' -ErrorAction SilentlyContinue).DisplayVersion -ne $innoVersion) {
        $file = "$env:TEMP\innosetup-$innoVersion.exe"
        Invoke-WebRequest "https://github.com/jrsoftware/issrc/releases/download/is-$($innoVersion.Replace('.', '_'))/innosetup-$innoVersion.exe" -OutFile $file -UseBasicParsing
        if ((Get-FileHash $file).Hash -ne $innoSum) { throw 'Inno Setup is not the file that was checked' }
        $done = Start-Process $file '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER' -Wait -PassThru
        if ($done.ExitCode) { throw "Inno Setup does not install: $($done.ExitCode)" }
        Remove-Item $file
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    foreach ($package in $packages.Keys) {
        $folder = "$wix\$(Split-Path $package)"
        if (Test-Path $folder) { continue }
        $file = New-TemporaryFile
        Invoke-WebRequest "https://www.nuget.org/api/v2/package/$package" -OutFile $file -UseBasicParsing
        if ((Get-FileHash $file).Hash -ne $packages[$package]) { throw "$package is not the file that was checked" }
        [IO.Compression.ZipFile]::ExtractToDirectory($file, $folder)
        Remove-Item $file
    }
    return
}

$version = (Select-String "$root\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$dist = "$root\target\dist"
$app = "$dist\SkimViewer"
if (Test-Path $dist) { Remove-Item $dist -Recurse }
New-Item "$app\kernel" -ItemType Directory | Out-Null
Copy-Item "$root\target\release\skimviewer.exe", "$root\target\release\skimview.exe", "$root\target\release\skimview-update.exe", "$root\target\release\skimview_thumbnail.dll" $app
Copy-Item "$root\target\kernel\skimview-kernel.exe", "$root\target\kernel\*.dll" "$app\kernel"
Copy-Item "$icons\windows\step-file.ico", "$icons\windows\stl-file.ico" $app
Copy-Item "$root\LICENSE" "$app\LICENSE.txt"
Invoke-Tool python "$root\tools\notices.py" $app
Invoke-Tool python "$root\tools\notices_check.py"
Invoke-Tool python "$root\tools\dist_check.py" $app

# The pictures at the side and at the top of the MSI's pages: the logo as it is, on the grey of a window
Add-Type -AssemblyName System.Drawing
foreach ($picture in @(@('dialog', 493, 312, 'wizard-large-164x314', 0), @('banner', 493, 58, 'wizard-small-55', 436))) {
    $name, $width, $height, $logo, $x = $picture
    $bitmap = New-Object Drawing.Bitmap $width, $height, ([Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    $image = [Drawing.Image]::FromFile("$icons\installer\$logo.bmp")
    $graphics.Clear([Drawing.SystemColors]::Control)
    $graphics.DrawImage($image, (New-Object Drawing.Rectangle $x, 0, $image.Width, $image.Height))
    $bitmap.Save("$dist\$name.bmp", [Drawing.Imaging.ImageFormat]::Bmp)
    $graphics.Dispose(); $image.Dispose(); $bitmap.Dispose()
}

Invoke-Tool $inno /Qp "/DVersion=$version" "$root\installer\skimviewer.iss"
Invoke-Tool "$wix\WixToolset.Sdk\tools\net472\x64\wix.exe" build "$root\installer\skimviewer.wxs" -arch x64 -pdbtype none -o "$dist\SkimViewer.msi" `
    -ext "$wix\WixToolset.UI.wixext\wixext5\WixToolset.UI.wixext.dll" -d "Version=$version" -d "Dist=$app" -d "Icons=$icons" -d "Pictures=$dist"
Invoke-Tool "$env:SystemRoot\System32\tar.exe" -a -c -f "$dist\SkimViewer-portable.zip" -C $dist SkimViewer
Remove-Item "$dist\*.bmp"
$downloads = Get-ChildItem $dist -File
# With Unix line ends, or `sha256sum -c` finds no file
[IO.File]::WriteAllText("$dist\SHA256SUMS.txt", -join ($downloads | ForEach-Object { "$((Get-FileHash $_.FullName).Hash.ToLower())  $($_.Name)`n" }))
$downloads | ForEach-Object { '{0}  {1:N1} MB' -f $_.Name, ($_.Length / 1MB) }
