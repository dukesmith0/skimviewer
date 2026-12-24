# Registers the thumbnail DLL of this folder for the signed-in user, or removes it. The installer does the same.
#   tools/thumbnails.ps1 on | off
param([Parameter(Mandatory)][ValidateSet("on", "off")][string]$State)
$ErrorActionPreference = "Stop"
$id = "{56E19C19-E431-45F8-A846-761EAC2D0D19}" # the one in crates/thumbnail/src/lib.rs
$classes = "HKCU:\Software\Classes"
$places = ".stl", ".step", ".stp" | ForEach-Object { "$classes\SystemFileAssociations\$_\ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}" }

# Only what is ours. Another program may have put its own thumbnails there.
foreach ($place in $places) {
    if ((Test-Path $place) -and (Get-ItemProperty $place)."(default)" -eq $id) { Remove-Item $place -Recurse }
}
if (Test-Path "$classes\CLSID\$id") { Remove-Item "$classes\CLSID\$id" -Recurse }

if ($State -eq "on") {
    $dll = Join-Path (Split-Path $PSScriptRoot) "target\release\skimview_thumbnail.dll"
    if (-not (Test-Path $dll)) { throw "$dll is missing. Run: just build" }
    New-Item "$classes\CLSID\$id\InprocServer32" -Value $dll -Force | Out-Null
    New-ItemProperty "$classes\CLSID\$id\InprocServer32" -Name ThreadingModel -Value Apartment | Out-Null
    foreach ($place in $places) {
        if (Test-Path $place) { Write-Output "left alone, belongs to another program: $place" } else { New-Item $place -Value $id -Force | Out-Null }
    }
}
Add-Type -Namespace Skim -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int what, uint how, System.IntPtr a, System.IntPtr b);'
[Skim.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero) # file types have changed
Write-Output "Explorer thumbnails are $State"
