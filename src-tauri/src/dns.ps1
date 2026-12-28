$ErrorActionPreference='Stop'
try {
 $active=@(Get-NetAdapter | Where-Object Status -eq Up)
 if($active.Count -ne 1 -or !$active[0].HardwareInterface -or [guid]$active[0].InterfaceGuid -ne $id -or (Get-CimInstance Win32_ComputerSystem).PartOfDomain -or (Test-Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows NT\DNSClient')){exit 3}
 $idx=$active[0].ifIndex
 function CurrentServers { (Get-DnsClientServerAddress -InterfaceIndex $idx -AddressFamily IPv4).ServerAddresses }
 function IsAutomatic { !((Get-ItemProperty -LiteralPath "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{$id}").NameServer) }
 $old=@(CurrentServers)
 $auto=IsAutomatic
 if(($old -join ',') -ne $expected -or $auto -ne $wasAuto){exit 3}
 function UpdateServers([string[]]$servers){
   $net=[IO.Path]::Combine([Environment]::SystemDirectory,'netsh.exe')
   if(!$servers.Count){
     & $net interface ipv4 set dnsservers "name=$idx" source=dhcp
     if($LASTEXITCODE -or !(IsAutomatic)){throw 'Automatic DNS failed'}
     return
   }
   & $net interface ipv4 set dnsservers "name=$idx" source=static "address=$($servers[0])" validate=no
   if($LASTEXITCODE){throw 'Set failed'}
   for($i=1;$i -lt $servers.Count;$i++){
     & $net interface ipv4 add dnsservers "name=$idx" "address=$($servers[$i])" "index=$($i+1)" validate=no
     if($LASTEXITCODE){throw 'Add failed'}
   }
   if(((CurrentServers) -join ',') -ne ($servers -join ',')){throw 'Verification failed'}
 }
 if(!$auto -and !$old.Count){exit 3}
 try {UpdateServers $newServers} catch {
   try{if($auto){UpdateServers @()}else{UpdateServers $old}}catch{exit 6}
   exit 5
 }
 exit 0
} catch {exit 4}
