# KomorebiControl

Starts, stops and restarts komorebi, whkd and YASB together. It's installed at
`C:\Program Files\KomorebiControl\KomorebiControl.exe` and run as admin by the scheduled
tasks `\Komorebi\Start` (at logon), `\Komorebi\Stop` and `\Komorebi\Restart`. Run with no
arguments, it opens a small window with Restart and Stop buttons.

YASB is started through Explorer so it runs unelevated. Restart starts YASB only after
komorebi answers.

Build (no admin needed):

    C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /target:winexe /optimize /win32icon:kc.ico /r:System.Windows.Forms.dll /r:System.Drawing.dll /out:KomorebiControl.exe KomorebiControl.cs

Install, as admin: copy KomorebiControl.exe over the one in Program Files. setup-admin.ps1
(`-User <machine>\<user>`) installs it and registers the tasks from scratch.
