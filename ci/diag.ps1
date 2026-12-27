Get-NetAdapter -IncludeHidden | Where-Object Status -eq Up | Format-Table Name,InterfaceDescription,ifIndex,Virtual,HardwareInterface,LinkSpeed -Auto | Out-String -Width 200 | Write-Host
$url = "https://static.rust-lang.org/dist/rust-1.88.0-x86_64-pc-windows-msvc.msi"
$app = Start-Process target\release\smpm.exe -PassThru
$dl = Start-Process curl.exe "-sL --limit-rate 2M -m 25 -o NUL -w `"curl says: %{size_download} bytes in %{time_total}s = %{speed_download} B/s\n`" $url" -PassThru -NoNewWindow -RedirectStandardOutput curl.txt
Start-Sleep 2
function Snap {
  $o = [ordered]@{ t = [Diagnostics.Stopwatch]::GetTimestamp() / [Diagnostics.Stopwatch]::Frequency }
  foreach ($n in [Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()) { if ($n.OperationalStatus -eq "Up") { $o[$n.Name] = $n.GetIPStatistics().BytesReceived } }
  foreach ($r in Get-NetAdapterStatistics -IncludeHidden) { $o["stat:" + $r.Name] = $r.ReceivedBytes; $o["statUni:" + $r.Name] = $r.ReceivedUnicastBytes }
  $o["netstat-e"] = [double]((netstat -e | Select-String '^Bytes') -split '\s+')[1]
  $o
}
$a = Snap
foreach ($k in 1..5) {
  $c = (Get-Counter '\Network Interface(*)\Bytes Received/sec' -SampleInterval 1 -MaxSamples 2).CounterSamples | Where-Object CookedValue -gt 1000 | ForEach-Object { "$($_.InstanceName)=$([int]($_.CookedValue/1024))" }
  Write-Host "perf KB/s: $c"
}
$b = Snap
$dt = $b.t - $a.t
foreach ($k in $b.Keys) { if ($k -ne "t" -and $a.Contains($k)) { $v = ($b[$k] - $a[$k]) / $dt / 1024; if ($v -gt 1) { Write-Host ("{0,-60} {1,8:N0} KB/s" -f $k, $v) } } }
$dl.WaitForExit(); Get-Content curl.txt | Write-Host
Stop-Process -Id $app.Id -Force
