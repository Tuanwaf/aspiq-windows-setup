# KomorebiControl

Starts, stops and restarts komorebi, whkd and YASB together. It's installed at
`C:\Program Files\KomorebiControl\KomorebiControl.exe` and run as admin by the scheduled
tasks `\Komorebi\Start` (on demand; no logon trigger), `\Komorebi\Stop` and `\Komorebi\Restart`. Run with no
arguments, it opens a small window with Restart and Stop buttons.

YASB is started through Explorer so it runs unelevated. Start and Restart start YASB only after
komorebi answers (checked with komorebic.exe; komorebic-no-console always exits 0). YASB has no
Run key of its own: starting it while komorebi is still starting locked both up at logon. If
komorebi doesn't answer within 20 s, /start stops everything and starts once more.

Launched by Task Scheduler, komorebi often isn't allowed to take focus and exits at once with
"failed call to AllowSetForegroundWindow" (at logon something sets the session's foreground lock
timeout to 2147483647, so it never expires). Start therefore sets that timeout to 0 first, and if
komorebi still exits it takes focus with an invisible 1x1 tool window, calls
AllowSetForegroundWindow(ASFW_ANY) and relaunches, up to 6 times. whkd starts only after komorebi
runs, so the watchdog doesn't fire a Restart in the meantime. Each attempt (foreground window,
lock timeout, idle time) is in %LOCALAPPDATA%\KomorebiControl\control.log.

Build (no admin needed):

    C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize /win32icon:kc.ico /r:System.Windows.Forms.dll /r:System.Drawing.dll /out:KomorebiControl.exe KomorebiControl.cs

## KomorebiWatchdog

`KomorebiWatchdog.cs` runs unelevated at logon (HKCU Run key `KomorebiWatchdog`, exe in
`%LOCALAPPDATA%\Programs\KomorebiWatchdog`). At logon it starts komorebi (unelevated), whkd and
then YASB itself, using the same focus handling as /start: a program started by Explorer at
logon may take focus, one started by Task Scheduler may not, and MSI Center's PowerModeWatcher
(AI Engine) held the foreground at logon so every Task Scheduler start failed. Its steps go to
watchdog.log, komorebi's output to %LOCALAPPDATA%\KomorebiControl\komorebi.log. Every 10 s it runs `komorebic state`; if komorebi
is running but misses 3 answers in a row (5 s timeout each), it runs `\Komorebi\Restart`, then
waits 60 s. If komorebi isn't running it does nothing, so Stop still works. It logs to
`watchdog.log` next to the exe. Build (no admin needed):

    C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize /win32icon:kc.ico /r:System.Windows.Forms.dll /r:System.Drawing.dll /out:"%LOCALAPPDATA%\Programs\KomorebiWatchdog\KomorebiWatchdog.exe" KomorebiWatchdog.cs

## Install

Install, as admin: copy KomorebiControl.exe over the one in Program Files. setup-admin.ps1
(`-User <machine>\<user>`) installs it and registers the tasks from scratch.
