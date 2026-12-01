param(
  [string]$Origin = 'http://192.168.0.55:8080',
  [int]$DebugPort = 9227
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
$profile = Join-Path $root '.local\visual-review-profile'
$output = Join-Path $root '.local\visual-review'
New-Item -ItemType Directory -Force -Path $profile,$output | Out-Null
$probe = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, $DebugPort)
try { $probe.Start() } catch { throw "Debug port $DebugPort is already in use; choose another port." } finally { $probe.Stop() }

# This uses a fresh development session and a dedicated browser profile. It does
# not read or change the user's normal browser profile or saved credentials.
$session = New-Object Microsoft.PowerShell.Commands.WebRequestSession
$headers = @{ Origin = $Origin }
$bootstrap = Invoke-RestMethod -Method Post -Uri "$Origin/api/v1/auth/dev/bootstrap" -Headers $headers -WebSession $session -ContentType 'application/json' -Body '{}'
$headers['X-CSRF-Token'] = $bootstrap.csrf_token
$me = Invoke-RestMethod -Uri "$Origin/api/v1/auth/me" -WebSession $session
if (-not $me.dev_mode) { throw 'Visual review requires the fictional development demo.' }
$admin = $me.identities | Where-Object email -eq 'dev.sys@purrsonnel.local' | Select-Object -First 1
if (-not $admin) { throw 'Fictional system administrator is missing.' }
$null = Invoke-RestMethod -Method Post -Uri "$Origin/api/v1/auth/dev/switch" -Headers $headers -WebSession $session -ContentType 'application/json' -Body (@{user_id=$admin.id} | ConvertTo-Json -Compress)
$cookie = $session.Cookies.GetCookies([Uri]$Origin)['purrsonnel_session'].Value

$process = Start-Process -FilePath $edge -WindowStyle Hidden -PassThru -ArgumentList @(
  '--headless=new', '--disable-gpu', '--no-first-run', '--disable-extensions',
  "--remote-debugging-port=$DebugPort", "--user-data-dir=$profile", 'about:blank'
)
$socket = $null
try {
  $targets = $null
  for ($attempt = 0; $attempt -lt 30 -and -not $targets; $attempt++) {
    try { $targets = Invoke-RestMethod "http://127.0.0.1:$DebugPort/json" -TimeoutSec 1 } catch { Start-Sleep -Milliseconds 300 }
  }
  if (-not $targets) { throw 'Browser debugging endpoint did not start.' }
  $target = $targets | Where-Object type -eq 'page' | Select-Object -First 1
  $socket = New-Object System.Net.WebSockets.ClientWebSocket
  $null = $socket.ConnectAsync([Uri]$target.webSocketDebuggerUrl, [Threading.CancellationToken]::None).GetAwaiter().GetResult()
  $script:cdpId = 0
  function Invoke-Cdp([string]$method, [hashtable]$parameters = @{}) {
    $script:cdpId++
    $id = $script:cdpId
    $bytes = [Text.Encoding]::UTF8.GetBytes((@{id=$id;method=$method;params=$parameters} | ConvertTo-Json -Depth 30 -Compress))
    $null = $socket.SendAsync([ArraySegment[byte]]::new($bytes), [Net.WebSockets.WebSocketMessageType]::Text, $true, [Threading.CancellationToken]::None).GetAwaiter().GetResult()
    do {
      $buffer = New-Object byte[] 65536
      $stream = New-Object IO.MemoryStream
      do {
        $part = $socket.ReceiveAsync([ArraySegment[byte]]::new($buffer), [Threading.CancellationToken]::None).GetAwaiter().GetResult()
        $stream.Write($buffer,0,$part.Count)
      } while (-not $part.EndOfMessage)
      $message = [Text.Encoding]::UTF8.GetString($stream.ToArray()) | ConvertFrom-Json
      $stream.Dispose()
    } while ($message.id -ne $id)
    if ($message.error) { throw "$method failed: $($message.error.message)" }
    return $message.result
  }
  $null = Invoke-Cdp 'Network.setCookie' @{name='purrsonnel_session';value=$cookie;url=$Origin;httpOnly=$true;sameSite='Lax'}
  $null = Invoke-Cdp 'Page.enable'
  foreach ($viewport in @(@{name='desktop';width=1440;height=1000},@{name='mobile';width=390;height=844})) {
    $null = Invoke-Cdp 'Emulation.setDeviceMetricsOverride' @{width=$viewport.width;height=$viewport.height;deviceScaleFactor=1;mobile=($viewport.name -eq 'mobile')}
    foreach ($page in @('settings','people','schedules')) {
      $null = Invoke-Cdp 'Page.navigate' @{url="$Origin/$page"}
      Start-Sleep -Seconds 3
      $check = Invoke-Cdp 'Runtime.evaluate' @{expression="JSON.stringify({width:document.documentElement.scrollWidth,viewport:innerWidth,body:document.body.innerText,personWidth:document.querySelector('.people-table .person-cell')?.getBoundingClientRect().width ?? null})";returnByValue=$true}
      $layout = $check.result.value | ConvertFrom-Json
      if ($layout.width -gt $layout.viewport + 1) { throw "$page at $($viewport.name) width has horizontal overflow ($($layout.width) > $($layout.viewport))." }
      if ($layout.body -match 'Settings are available to system administrators|Unable to load|Something went wrong') { throw "$page at $($viewport.name) did not load successfully." }
      if ($page -eq 'people' -and $null -ne $layout.personWidth -and $layout.personWidth -lt 180) { throw "People names are squeezed into a $($layout.personWidth)-pixel column." }
      $shot = Invoke-Cdp 'Page.captureScreenshot' @{format='png';captureBeyondViewport=$false}
      [IO.File]::WriteAllBytes((Join-Path $output "$page-$($viewport.name).png"),[Convert]::FromBase64String($shot.data))
      Write-Output "PASS $page $($viewport.name): no horizontal page overflow"
    }
  }
} finally {
  if ($socket) { $socket.Dispose() }
  if ($process -and -not $process.HasExited) { Stop-Process -Id $process.Id }
}
