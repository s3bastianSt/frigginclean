$ErrorActionPreference='Stop'
try {
 $adapter=@(Get-NetAdapter -Physical | Where-Object {([guid]$_.InterfaceGuid -eq $id) -and $_.Status -eq 'Up'})
 if($adapter.Count -ne 1 -or $env:SESSIONNAME -like 'RDP-*'){exit 4}
 Restart-NetAdapter -InputObject $adapter[0] -Confirm:$false
 for($i=0;$i -lt 15;$i++){
   Start-Sleep -Seconds 1
   if(Get-NetAdapter -Physical | Where-Object {([guid]$_.InterfaceGuid -eq $id) -and $_.Status -eq 'Up'}){exit 0}
 }
 exit 5
} catch {exit 6}
