$ErrorActionPreference='Stop'
$target=Join-Path $PSScriptRoot '..\..\target\ci'
New-Item -ItemType Directory -Path $target -Force | Out-Null
$out=Join-Path $target 'NotepadDotBridge.exe'
$csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
& $csc /nologo /target:winexe /platform:anycpu /optimize+ /codepage:65001 /reference:Microsoft.CSharp.dll "/out:$out" (Join-Path $PSScriptRoot 'Bridge.cs')
if($LASTEXITCODE -ne 0){throw 'Bridge build failed'}
$test=Start-Process -FilePath $out -WindowStyle Hidden -Wait -PassThru -ArgumentList '--self-test'
if ($test.ExitCode -ne 0){throw 'Bridge self-test failed'}
Get-FileHash -LiteralPath $out
