@if defined NOTEPADDOT_CMD_ACTIVE exit /b 0
@setlocal EnableExtensions EnableDelayedExpansion
@set "CMDCMDLINE="
@set "npLaunch=!CMDCMDLINE!"
@set "npLaunch=!npLaunch:"=!"
@if "!npLaunch:~-1!"==" " set "npLaunch=!npLaunch:~0,-1!"
@if /i not "!npLaunch!"=="cmd" if /i not "!npLaunch!"=="cmd.exe" if /i not "!npLaunch!"=="!SystemRoot!\System32\cmd.exe" if /i not "!npLaunch!"=="!SystemRoot!\SysWOW64\cmd.exe" exit /b 0
@endlocal
@if not exist "%~dp0NotepadDot.exe" exit /b 0
@"%~dp0NotepadDot.exe" --cmd-interactive
@if not errorlevel 1 exit 0
@exit /b 0
