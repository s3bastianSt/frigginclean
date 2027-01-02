function Read-Counters($d){
 $counter=$null
 $reason="available"
 try{$counter=$d | Get-StorageReliabilityCounter -ErrorAction Stop}
 catch{
  $reason="failed"
  if($_.FullyQualifiedErrorId -match '^MI RESULT 2,' -or $_.CategoryInfo.Category -eq 'PermissionDenied'){$reason="denied"}
 }
 if(!$counter -and $reason -eq "available"){$reason="missing"}
 [ordered]@{device=[string]$d.DeviceId;name=$d.FriendlyName;size=$d.Size;reason=$reason;temperature=$counter.Temperature;wear=$counter.Wear;hours=$counter.PowerOnHours;readErrors=$counter.ReadErrorsUncorrected;writeErrors=$counter.WriteErrorsUncorrected}
}