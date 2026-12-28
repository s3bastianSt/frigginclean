$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
try {
 $tcp=@(Get-NetTCPSetting | Where-Object SettingName -ne Automatic)
 $internet=$tcp | Where-Object SettingName -eq Internet
 $global=Get-NetOffloadGlobalSetting
 $levels=@($tcp | ForEach-Object {[string]$_.AutoTuningLevelLocal} | Sort-Object -Unique)
 $policy=@($tcp | Where-Object {([string]$_.AutoTuningLevelGroupPolicy -ne 'NotConfigured') -or ([string]$_.AutoTuningLevelEffective -ne 'Local')})
 $active=@(Get-NetAdapter | Where-Object Status -eq Up)
 $routes=@(Get-NetRoute -AddressFamily IPv4 | Where-Object DestinationPrefix -eq '0.0.0.0/0')
 $domain=(Get-CimInstance Win32_ComputerSystem).PartOfDomain
 $safe=($domain -eq $false -and $policy.Count -eq 0 -and $internet -and $active.Count -eq 1 -and $active[0].HardwareInterface -and $routes.Count -eq 1 -and $routes[0].InterfaceIndex -eq $active[0].ifIndex -and !(Test-Path 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\TCPIP'))
 $cards=@(foreach($a in $active){
   $idx=$a.ifIndex
   $rss=Get-NetAdapterRss -ErrorAction SilentlyContinue | Where-Object Name -eq $a.Name
   $ip=Get-NetIPInterface -InterfaceIndex $idx -AddressFamily IPv4 -ErrorAction SilentlyContinue
   $dns=Get-DnsClientServerAddress -InterfaceIndex $idx -ErrorAction SilentlyContinue
   $guid=([guid]$a.InterfaceGuid).ToString()
   $config=Get-ItemProperty -LiteralPath "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{$guid}" -ErrorAction SilentlyContinue
   $stat=Get-NetAdapterStatistics -ErrorAction SilentlyContinue | Where-Object Name -eq $a.Name
   [ordered]@{
     id=([guid]$a.InterfaceGuid).ToString(); physical=[bool]$a.HardwareInterface; name=$a.Name; model=$a.InterfaceDescription; speed=$a.LinkSpeed; driver=$a.DriverVersion
     dns4=(($dns | Where-Object AddressFamily -eq 2).ServerAddresses -join ','); automatic=(!$config.NameServer); dnsReady=[bool]$config
     mtu=$ip.NlMtu; dns=(($dns.ServerAddresses | Select-Object -Unique) -join ', ')
     queues=$rss.NumberOfReceiveQueues; rss=$rss.Enabled
     rx=$stat.ReceivedPacketErrors; tx=$stat.OutboundPacketErrors
     dropped=$stat.ReceivedDiscardedPackets
   }
 })
 [ordered]@{
   safe=[bool]$safe; uniform=($levels.Count -eq 1 -and $tcp.Count -ge 5)
   auto=[string]$internet.AutoTuningLevelLocal; source=[string]$internet.AutoTuningLevelEffective
   rss=[string]$global.ReceiveSideScaling; coalescing=[string]$global.ReceiveSegmentCoalescing
   congestion=[string]$internet.CongestionProvider; heuristics=[string]$internet.ScalingHeuristics
   cards=$cards
 } | ConvertTo-Json -Depth 4 -Compress
} catch { [Console]::Error.WriteLine($_.Exception.Message); exit 1 }


