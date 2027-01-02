# Run by .github/workflows/windows-test.yml, in a folder with files/ next to it.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Win -Name Dpi -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[Win.Dpi]::SetProcessDPIAware() | Out-Null
New-Item -ItemType Directory -Force out | Out-Null
$app = "$env:LOCALAPPDATA\Programs\Solene"
$exe = "$app\bin\solene.exe"
$bad = @()

function Check($what, $ok) {
    Write-Host "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what"
    if (-not $ok) { $script:bad += $what }
}
function Picture($name) {
    $size = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $picture = New-Object System.Drawing.Bitmap $size.Width, $size.Height
    [System.Drawing.Graphics]::FromImage($picture).CopyFromScreen($size.Location, [System.Drawing.Point]::Empty, $size.Size)
    $picture.Save("$PWD\out\$name.png")
}
function Ours { Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like "$app*" } }
function Main { Get-Process solene -ErrorAction SilentlyContinue | Where-Object MainWindowHandle | Select-Object -First 1 }
function Quit {
    $main = Main
    if ($main) { $main.CloseMainWindow() | Out-Null }
    for ($i = 0; $i -lt 30 -and (Ours); $i++) { Start-Sleep 1 }
}
function Start-Solene([string[]] $arguments) {
    Start-Process $exe -ArgumentList $arguments -RedirectStandardError "out\log-$(Get-Random).txt"
}

# Without the desktop of the runner in the way.
(New-Object -ComObject Shell.Application).MinimizeAll()

$took = Measure-Command { Start-Process files\solene-windows-x86_64-setup.exe /S -Wait }
Write-Host "installing took $([int] $took.TotalSeconds) s"
Check 'installed' (Test-Path $exe)
Check 'in the Start menu' (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Solene.lnk")
Check 'in the list of apps' ((Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Solene).DisplayVersion)

Start-Solene 'https://example.com'
Start-Sleep 25
Picture 'example'
Check 'runs' (Main)
Ours | Group-Object Name | ForEach-Object { Write-Host "     $($_.Count) $($_.Name)" }

Start-Solene 'https://en.wikipedia.org/wiki/Sunset'
Start-Sleep 20
Picture 'wikipedia'
Check 'one Solene' (@(Get-Process solene).Count -eq 1)

Set-Content out\page.html '<title>Here</title><h1>A page on this computer</h1><input autofocus><p><button>Press</button>'
Start-Solene "`"$PWD\out\page.html`""
Start-Sleep 8
[System.Windows.Forms.SendKeys]::SendWait('typed text')
Start-Sleep 2
Picture 'file'

Start-Solene 'https://www.rust-lang.org/'
Start-Sleep 15
Picture 'rust'

# A video, and a download that starts once the video runs.
Set-Content out\video.html @'
<title>Video</title>
<video id=v src="https://interactive-examples.mdn.mozilla.net/media/cc0-videos/flower.webm" autoplay muted loop width=480></video>
<a id=a download="solene-test.txt">file</a>
<script>
a.href = URL.createObjectURL(new Blob(["downloaded"]));
v.ontimeupdate = () => { if (v.currentTime > 2) { v.ontimeupdate = null; document.title = "Video plays"; a.click(); } };
</script>
'@
Start-Solene "`"$PWD\out\video.html`""
Start-Sleep 12
Picture 'video'
Check 'a video plays and a download arrives' (Test-Path "$HOME\Downloads\solene-test.txt")

[System.Windows.Forms.SendKeys]::SendWait('^t')
Start-Sleep 3
Picture 'start'

# Not while Solene runs, and not twice at once.
$setup = Start-Process files\solene-windows-x86_64-setup.exe /S -PassThru
Start-Sleep 8
$second = Start-Process files\solene-windows-x86_64-setup.exe /S -PassThru -Wait
Check 'a second installer goes away' ($second.ExitCode -eq 2)
$setup.WaitForExit()
Check 'the installer leaves a running Solene alone' ($setup.ExitCode -eq 2 -and (Main) -and (Test-Path $exe) -and -not (Test-Path "$app.new"))

Start-Process $exe '--link "https://example.com" --profile-dir C:\other'
Start-Sleep 3
Check 'a link brings no options' (-not (Test-Path C:\other))

Quit
Check 'no process stays' (-not (Ours))
Check 'the extensions of Solene were added' (-not (Select-String -Path out\log-*.txt -Pattern "can't be added" -Quiet))
Ours | ForEach-Object { Write-Host "     $($_.Name)"; Stop-Process $_.ProcessId -Force }

if (Test-Path files\update.json) {
    # A server in the shape of GitHub's addresses with a newer version.
    New-Item -ItemType Directory -Force www\latest\download, www\download\v0.1.1 | Out-Null
    Copy-Item files\update.json, files\update.json.sig www\latest\download
    Copy-Item files\solene-newer.exe www\download\v0.1.1\solene-windows-x86_64-setup.exe
    $server = Start-Process python '-m http.server 8123 --directory www' -PassThru -WindowStyle Hidden -RedirectStandardError out\server.txt
    $env:SOLENE_UPDATE_URL = 'http://127.0.0.1:8123'
    Start-Solene 'https://example.com'
    Start-Sleep 110
    Picture 'update-ready'
    # It is installed after closing, without a question.
    Quit
    for ($i = 0; $i -lt 90 -and (Get-Content "$app\version") -ne '0.1.1'; $i++) { Start-Sleep 1 }
    Check 'updated' ((Get-Content "$app\version") -eq '0.1.1')
    Start-Sleep 10
    Check 'nothing of the old version stays' (-not (Test-Path "$app.old") -and -not (Test-Path "$app.new"))
    Start-Solene '--restarted'
    Start-Sleep 20
    Picture 'updated'
    Quit
    Stop-Process $server.Id
}

Start-Process "$app\uninstall.exe" /S -Wait
Start-Sleep 15
Check 'removed' (-not (Test-Path $app))
Check 'not in the list of apps' (-not (Test-Path HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Solene))
if ($bad) { throw "failed: $($bad -join ', ')" }
