# Smoke-test the actual installer only on an isolated hosted Windows runner.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:TEST_RUNNER -ne 'github-hosted') {
    throw 'This installation test requires a GitHub-hosted runner.'
}
$setup = @(Get-ChildItem -Path dist -Filter 'NotepadDot-*-setup.exe')
if ($setup.Count -ne 1) { throw 'Expected one setup executable' }
$dir = Join-Path $env:RUNNER_TEMP 'NotepadDot test install'
$flags = '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART'
$folders = @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop'))
$shell = New-Object -ComObject WScript.Shell
foreach ($folder in $folders) {
    $old = $shell.CreateShortcut((Join-Path $folder 'Notepad. Markdown.lnk'))
    $old.TargetPath = Join-Path $dir 'NotepadDot.exe'
    $old.Save()
}
$install = Start-Process -FilePath $setup[0].FullName -ArgumentList "$flags /TASKS=fileassoc,desktopicon /DIR=""$dir""" -WindowStyle Hidden -Wait -PassThru
if ($install.ExitCode) { throw "Setup failed ($($install.ExitCode))" }
$exe = Join-Path $dir 'NotepadDot.exe'
foreach ($folder in $folders) {
    $shortcut = Join-Path $folder 'Notepad..lnk'
    if (!(Test-Path -LiteralPath $shortcut) -or $shell.CreateShortcut($shortcut).TargetPath -ne $exe) {
        throw "Invalid Notepad. shortcut in $folder"
    }
    if (Test-Path -LiteralPath (Join-Path $folder 'Notepad. Markdown.lnk')) {
        throw "Leftover Markdown shortcut in $folder"
    }
}
$command = '"{0}" "%1"' -f $exe
$types = Get-Item -LiteralPath 'HKCU:\Software\notepaddot\Capabilities\FileAssociations'
$codeTypes = @('.php','.php8','.phtml','.js','.ts','.py','.html','.css','.sql','.rs')
$supported = Get-Item -LiteralPath 'HKCU:\Software\Classes\Applications\NotepadDot.exe\SupportedTypes'
foreach ($ext in (@('.txt','.md','.log','.ini','.env','.cfg','.json') + $codeTypes)) {
    $id = $types.GetValue($ext)
    if (!$id -or (Get-Item -LiteralPath "HKCU:\Software\Classes\$id\shell\open\command").GetValue('') -ne $command) {
        throw "Incorrect handler for $ext"
    }
}
foreach ($ext in $codeTypes) {
    $openWith = Get-Item -LiteralPath "HKCU:\Software\Classes\$ext\OpenWithProgids"
    if ($openWith.GetValueNames() -notcontains $types.GetValue($ext) -or $supported.GetValueNames() -notcontains $ext) {
        throw "Missing Open with registration for $ext"
    }
}
$base = 'HKCU:\Software\Classes\SystemFileAssociations'
$editOnly = @('.bat','.cmd','.reg')
foreach ($ext in ($editOnly + $codeTypes)) {
    $key = Get-Item -LiteralPath "$base\$ext\shell\notepaddot.edit\command"
    if (($ext -in $editOnly -and $types.GetValue($ext)) -or $key.GetValue('') -ne $command) { throw "Incorrect edit verb for $ext" }
}
Write-Host "Verified $($types.ValueCount) file associations and $(($editOnly + $codeTypes).Count) sampled edit verbs"
$remove = Start-Process -FilePath (Join-Path $dir 'unins000.exe') -ArgumentList $flags -WindowStyle Hidden -Wait -PassThru
if ($remove.ExitCode) { throw "Uninstall failed ($($remove.ExitCode))" }
foreach ($ext in $codeTypes) {
    $with = Get-Item -LiteralPath "HKCU:\Software\Classes\$ext\OpenWithProgids" -ErrorAction SilentlyContinue
    if ($with -and $with.GetValueNames() -contains 'notepaddot.txt') { throw "Leftover Open with registration for $ext" }
}
foreach ($ext in ($editOnly + $codeTypes)) {
    if (Test-Path -LiteralPath "$base\$ext\shell\notepaddot.edit") { throw "Leftover edit verb for $ext" }
}
if (Test-Path -LiteralPath 'HKCU:\Software\notepaddot\Capabilities') { throw 'Leftover capabilities' }
