param(
  [string]$BaseUrl = 'http://localhost:8080',
  [ValidateRange(1, 86400)][int]$Samples = 12,
  [ValidateRange(1, 3600)][int]$IntervalSeconds = 5,
  [ValidateRange(1, 60)][int]$TimeoutSeconds = 5
)

# Check both the web server and database-backed readiness. Each sample is
# independent so a temporary failure cannot be hidden by a later recovery.
$failed = 0
for ($sample = 1; $sample -le $Samples; $sample++) {
  foreach ($path in @('/', '/health/live', '/health/ready')) {
    try {
      $response = Invoke-WebRequest -UseBasicParsing -Uri ($BaseUrl.TrimEnd('/') + $path) -TimeoutSec $TimeoutSeconds
      if ($response.StatusCode -ne 200) { throw "HTTP $($response.StatusCode)" }
      if ($path -eq '/health/ready' -and ($response.Content | ConvertFrom-Json).status -ne 'ready') {
        throw 'Readiness response did not report ready'
      }
      Write-Output "[$sample/$Samples] $path OK"
    } catch {
      $failed++
      Write-Warning "[$sample/$Samples] $path failed: $($_.Exception.Message)"
    }
  }
  if ($sample -lt $Samples) { Start-Sleep -Seconds $IntervalSeconds }
}
if ($failed -gt 0) { Write-Error "$failed uptime checks failed"; exit 1 }
Write-Output "All $($Samples * 3) uptime checks passed."
