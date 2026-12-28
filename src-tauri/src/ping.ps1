$ErrorActionPreference='Stop'
$ping=New-Object System.Net.NetworkInformation.Ping
try {
 if(!$target){$target='1.1.1.1'}
 if($local){
   $route=Get-NetRoute -AddressFamily IPv4 -DestinationPrefix '0.0.0.0/0' | Sort-Object @{Expression={$_.RouteMetric+$_.InterfaceMetric}} | Select-Object -First 1
   $target=$route.NextHop
   if(!$target -or $target -eq '0.0.0.0'){throw 'No gateway'}
 }
 $label=$target
 $parsed=$null
 if(![IPAddress]::TryParse($target,[ref]$parsed)){
   $addresses=@([Net.Dns]::GetHostAddresses($target) | Sort-Object AddressFamily)
   if(!$addresses.Count){throw 'No address'}
   $target=$addresses[0].IPAddressToString
   $label="$label ($target)"
 }
 $samples=@(for($i=0;$i -lt 6;$i++){
   try{$r=$ping.Send([IPAddress]$target,1000); if($r.Status -eq 'Success'){$r.RoundtripTime}else{-1}}catch{-1}
   if($i -lt 5){Start-Sleep -Milliseconds 250}
 })
 @{target=$label;samples=$samples} | ConvertTo-Json -Compress
} catch {exit 1} finally {$ping.Dispose()}
