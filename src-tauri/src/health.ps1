$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$task=Get-ScheduledTask -TaskPath '\Microsoft\Windows\Defrag\' -TaskName ScheduledDefrag -ErrorAction SilentlyContinue
$maintenance=$null
if($task){$maintenance=[string]$task.State}
$logical=@(Get-Disk -ErrorAction SilentlyContinue)
$disks=@(foreach($d in Get-PhysicalDisk -ErrorAction SilentlyContinue){
 $row=Read-Counters $d
 $disk=@($logical | Where-Object {([string]$_.FriendlyName).Trim() -eq ([string]$d.FriendlyName).Trim() -and $_.Size -eq $d.Size})
 $parts=@(if($disk.Count -eq 1){
 foreach($part in Get-Partition -DiskNumber $disk[0].Number -ErrorAction SilentlyContinue){
 $vol=$part | Get-Volume -ErrorAction SilentlyContinue
 $root=$null
 if([string]$part.DriveLetter -match '^[A-Z]$'){$root="$($part.DriveLetter):\"}
 @{hidden=[bool]$part.IsHidden;gpt=([string]$part.GptType).Trim("{}");root=$root;number=$part.PartitionNumber;kind=$part.Type;size=$part.Size;free=$vol.SizeRemaining;format=$vol.FileSystem;label=$vol.FileSystemLabel}
 }
 })
 $letters=@($parts | Where-Object root | ForEach-Object {$_.root.TrimEnd('\')})
 $extent=$null
 if($disk.Count -eq 1){$extent=$disk[0].LargestFreeExtent}
 $row.largestFree=$extent
 $row.parts=$parts
 $row.kind=[string]$d.MediaType
 $row.bus=[string]$d.BusType
 $row.health=[string]$d.HealthStatus
 $row.letters=$letters -join ' '
 $row
})
$gpu=@(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | ForEach-Object { @{name=$_.Name;driver=$_.DriverVersion} })
$temps=@()
$tool=Join-Path ([Environment]::SystemDirectory) 'nvidia-smi.exe'
if(Test-Path -LiteralPath $tool){
 try{$temps=@(& $tool --query-gpu=name,temperature.gpu,utilization.gpu --format=csv,noheader,nounits 2>$null | ForEach-Object {
 $parts=$_ -split ', '
 if($parts.Length -eq 3){@{name=$parts[0];temp=$parts[1];load=$parts[2]}}
 })}catch{}
}
$ram=@(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue | ForEach-Object {@{slot="$($_.BankLabel) / $($_.DeviceLocator)";maker=([string]$_.Manufacturer).Trim();model=([string]$_.PartNumber).Trim();capacity=$_.Capacity;speed=$_.ConfiguredClockSpeed}})
$l1=$null
$cache=@(Get-CimInstance Win32_CacheMemory -ErrorAction SilentlyContinue | Where-Object Level -eq 3)
if($cache.Count){$l1=($cache | Measure-Object InstalledSize -Sum).Sum}
$cpu=@(Get-CimInstance Win32_Processor -ErrorAction SilentlyContinue | ForEach-Object {
 @{model=$_.Name.Trim();cores=$_.NumberOfCores;threads=$_.NumberOfLogicalProcessors;l2=$_.L2CacheSize;l3=$_.L3CacheSize}
})
$board=Get-CimInstance Win32_BaseBoard -ErrorAction SilentlyContinue | Select-Object -First 1
$bios=Get-CimInstance Win32_BIOS -ErrorAction SilentlyContinue | Select-Object -First 1
$date=$null
if($bios.ReleaseDate){$date=$bios.ReleaseDate.ToString('yyyy-MM-dd')}
@{l1=$l1;maintenance=$maintenance;cpu=$cpu;board=@{maker=$board.Manufacturer;model=$board.Product;bios=$bios.SMBIOSBIOSVersion;date=$date};disks=$disks;gpu=$gpu;temps=$temps;ram=$ram} | ConvertTo-Json -Depth 5 -Compress
