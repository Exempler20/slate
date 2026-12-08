# Slate memory health check.
# Reads the same counters Windows uses for page offlining. Run as administrator.
$ErrorActionPreference = 'SilentlyContinue'

$os = Get-CimInstance Win32_OperatingSystem
$boot = $os.LastBootUpTime
$uptime = (Get-Date) - $boot

Write-Host "Slate memory check"
Write-Host ("Boot:   {0}" -f $boot)
Write-Host ("Uptime: {0:d2}h {1:d2}m" -f [int]$uptime.TotalHours, $uptime.Minutes)
Write-Host ""

Write-Host "Modules"
Get-CimInstance Win32_PhysicalMemory | ForEach-Object {
    Write-Host ("  {0}  {1} GB  {2} MT/s  {3}" -f `
        $_.DeviceLocator, [int]($_.Capacity / 1GB), $_.Speed, $_.PartNumber)
}
Get-CimInstance Win32_PhysicalMemoryArray | ForEach-Object {
    $mode = switch ($_.MemoryErrorCorrection) {
        3 { 'none' } 4 { 'parity' } 5 { 'single-bit ECC' } 6 { 'multi-bit ECC' } 7 { 'CRC' }
        default { "code $($_.MemoryErrorCorrection)" }
    }
    Write-Host ("  correction: {0}" -f $mode)
}
Write-Host ""

$wheaAll = @(Get-WinEvent -FilterHashtable @{
    LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-WHEA'; Id = 31
})
$wheaBoot = @($wheaAll | Where-Object { $_.TimeCreated -ge $boot })

function Show-Whea($events, $label) {
    if ($events.Count -eq 0) {
        Write-Host ("{0}: none" -f $label)
        return
    }
    $mb = [math]::Round($events.Count * 4096 / 1MB, 1)
    $first = ($events | Select-Object -Last 1).TimeCreated
    $last = ($events | Select-Object -First 1).TimeCreated
    Write-Host ("{0}: {1} pages ({2} MB) retired" -f $label, $events.Count, $mb)
    Write-Host ("  window: {0:yyyy-MM-dd HH:mm:ss} .. {1:yyyy-MM-dd HH:mm:ss}" -f $first, $last)
}

Show-Whea $wheaBoot "This boot"
Show-Whea $wheaAll "Whole log"
Write-Host ""

$crashes = @(Get-WinEvent -FilterHashtable @{
    LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-Power'; Id = 41
})
if ($crashes.Count -gt 0) {
    Write-Host ("Unexpected shutdowns in log: {0}" -f $crashes.Count)
    $crashes | Select-Object -First 3 | ForEach-Object {
        $xml = [xml]$_.ToXml()
        $code = ($xml.Event.EventData.Data | Where-Object Name -eq 'BugcheckCode').'#text'
        Write-Host ("  {0:yyyy-MM-dd HH:mm}  bugcheck {1}" -f $_.TimeCreated, $code)
    }
} else {
    Write-Host "Unexpected shutdowns in log: none"
}
Write-Host ""

if ($wheaBoot.Count -gt 0) {
    Write-Host "VERDICT: corrected memory errors this boot."
    Write-Host "The bad pages return after every reboot. Run MemTest86 per module."
} elseif ($wheaAll.Count -gt 0) {
    Write-Host "VERDICT: historical corrected memory errors (previous boot)."
    Write-Host "The fault is still in the machine. Run MemTest86 per module."
} else {
    Write-Host "VERDICT: no memory page retirements found."
    Write-Host "If input lag still grows, test DWM refresh before blaming RAM."
}
