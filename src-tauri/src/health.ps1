$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$disks=@(foreach($d in Get-PhysicalDisk -ErrorAction SilentlyContinue){
 $counter=$null
 try{$counter=$d | Get-StorageReliabilityCounter -ErrorAction Stop}catch{}
 $letters=@(Get-Partition -DiskNumber $d.DeviceId -ErrorAction SilentlyContinue | Where-Object DriveLetter | ForEach-Object {"$($_.DriveLetter):"})
 [ordered]@{name=$d.FriendlyName;health=[string]$d.HealthStatus;kind=[string]$d.MediaType;bus=[string]$d.BusType;size=$d.Size;letters=($letters -join ' ');temperature=$counter.Temperature;wear=$counter.Wear;hours=$counter.PowerOnHours;readErrors=$counter.ReadErrorsUncorrected;writeErrors=$counter.WriteErrorsUncorrected}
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
$ram=@(Get-CimInstance Win32_PhysicalMemory -ErrorAction SilentlyContinue | ForEach-Object {@{slot=$_.DeviceLocator;capacity=$_.Capacity;speed=$_.ConfiguredClockSpeed}})
@{disks=$disks;gpu=$gpu;temps=$temps;ram=$ram} | ConvertTo-Json -Depth 5 -Compress
