# cpu, memory and redraws of demo runs, one after another so no window covers another
param([string]$Stock, [string]$Themed, [string]$Profiles, [string[]]$Names = @('stock', 'none', 'default', 'still', 'Hazy'), [int]$Warm = 14, [int]$Sample = 22)

foreach($name in $Names) {
    $exe = if($name -eq 'stock') { $Stock } else { $Themed }
    $data = "$Profiles\cost-$name"
    if(Test-Path $data) {
        Remove-Item -Recurse -Force $data
    }
    Copy-Item -Recurse "$Profiles\demo-$name" $data
    $env:RUST_LOG = 'spotifast=info'
    $process = Start-Process $exe -ArgumentList @('--demo', '--demo-data', $data, '--demo-page', 'playlist:pl1') -PassThru -RedirectStandardError "$data.log"
    Start-Sleep $Warm
    $process.Refresh()
    $before = $process.TotalProcessorTime.TotalMilliseconds
    Start-Sleep $Sample
    $process.Refresh()
    $cpu = ($process.TotalProcessorTime.TotalMilliseconds - $before) / ($Sample * 10)
    "{0,-12} cpu {1,5:N2}% of one core, private {2:N1} MB, working set {3:N1} MB" -f $name, $cpu, ($process.PrivateMemorySize64 / 1MB), ($process.WorkingSet64 / 1MB)
    Stop-Process -Id $process.Id
    $process.WaitForExit()
    Select-String -Path "$data.log" -Pattern 'spice cost: (.*)' | Select-Object -Last 2 | ForEach-Object { "    " + $_.Matches[0].Groups[1].Value }
}
