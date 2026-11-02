# JG Reboots - health details readable without administrator rights. Prints one JSON document.
# Every section has its own try/catch: one failing query never loses the rest.
$out = [ordered]@{ schema = 1; kind = 'user'; errors = [ordered]@{} }

function Mask([object]$s) {
  if ($null -eq $s) { return $null }
  $t = ([string]$s).Trim()
  if ($t.Length -eq 0) { return $null }
  if ($t.Length -le 4) { return ('*' * $t.Length) }
  return ('*' * ($t.Length - 4)) + $t.Substring($t.Length - 4)
}
function IsoDate($d) { if ($null -eq $d) { return $null }; try { return ([datetime]$d).ToString('s') } catch { return $null } }
function RegVal([string]$path, [string]$name) {
  try { $p = Get-ItemProperty -LiteralPath $path -Name $name -ErrorAction Stop; return $p.$name } catch { return $null }
}
function Section([string]$name, [scriptblock]$sb) {
  try { $out[$name] = & $sb } catch { $out[$name] = $null; $out.errors[$name] = $_.Exception.Message }
}
function Cim([string]$cls, [string]$ns = 'root/cimv2', [string]$filter = $null) {
  if ($filter) { return @(Get-CimInstance -Namespace $ns -ClassName $cls -Filter $filter -ErrorAction Stop) }
  return @(Get-CimInstance -Namespace $ns -ClassName $cls -ErrorAction Stop)
}
function DecodeU16([object]$arr) {
  if ($null -eq $arr) { return $null }
  $chars = @($arr | Where-Object { $_ -ne 0 } | ForEach-Object { [char][int]$_ })
  if ($chars.Count -eq 0) { return $null }
  return (-join $chars).Trim()
}
$nativeOk = $false
$nativeSrc = @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

namespace JgNative {
  public static class Display {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct DISPLAY_DEVICE {
      public int cb;
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string DeviceName;
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceString;
      public int StateFlags;
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceID;
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string DeviceKey;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct DEVMODE {
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmDeviceName;
      public short dmSpecVersion; public short dmDriverVersion; public short dmSize; public short dmDriverExtra;
      public int dmFields; public int dmPositionX; public int dmPositionY; public int dmDisplayOrientation; public int dmDisplayFixedOutput;
      public short dmColor; public short dmDuplex; public short dmYResolution; public short dmTTOption; public short dmCollate;
      [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string dmFormName;
      public short dmLogPixels; public int dmBitsPerPel; public int dmPelsWidth; public int dmPelsHeight;
      public int dmDisplayFlags; public int dmDisplayFrequency; public int dmICMMethod; public int dmICMIntent;
      public int dmMediaType; public int dmDitherType; public int dmReserved1; public int dmReserved2;
      public int dmPanningWidth; public int dmPanningHeight;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevices(string lpDevice, uint iDevNum, ref DISPLAY_DEVICE dd, uint dwFlags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string lpszDeviceName, int iModeNum, ref DEVMODE dm);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();

    public class Mode {
      public string Device; public string Adapter; public bool Primary;
      public int Width; public int Height; public int RefreshHz; public int BitsPerPixel;
      public int MaxRefreshHzAtThisResolution; public int MaxWidth; public int MaxHeight;
      public List<string> MonitorInterfaceIds = new List<string>();
    }
    static DEVMODE NewMode() { DEVMODE d = new DEVMODE(); d.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE)); return d; }
    static DISPLAY_DEVICE NewDev() { DISPLAY_DEVICE d = new DISPLAY_DEVICE(); d.cb = Marshal.SizeOf(typeof(DISPLAY_DEVICE)); return d; }

    public static List<Mode> GetModes() {
      try { SetProcessDPIAware(); } catch { }
      List<Mode> list = new List<Mode>();
      for (uint i = 0; i < 64; i++) {
        DISPLAY_DEVICE ad = NewDev();
        if (!EnumDisplayDevices(null, i, ref ad, 0)) break;
        if ((ad.StateFlags & 1) == 0) continue; // DISPLAY_DEVICE_ATTACHED_TO_DESKTOP
        DEVMODE dm = NewMode();
        if (!EnumDisplaySettings(ad.DeviceName, -1, ref dm)) continue; // ENUM_CURRENT_SETTINGS
        Mode m = new Mode();
        m.Device = ad.DeviceName; m.Adapter = ad.DeviceString; m.Primary = (ad.StateFlags & 4) != 0;
        m.Width = dm.dmPelsWidth; m.Height = dm.dmPelsHeight; m.RefreshHz = dm.dmDisplayFrequency; m.BitsPerPixel = dm.dmBitsPerPel;
        int maxHz = m.RefreshHz; int mw = 0; int mh = 0;
        for (int k = 0; k < 4000; k++) {
          DEVMODE d2 = NewMode();
          if (!EnumDisplaySettings(ad.DeviceName, k, ref d2)) break;
          if (d2.dmPelsWidth == m.Width && d2.dmPelsHeight == m.Height && d2.dmDisplayFrequency > maxHz) maxHz = d2.dmDisplayFrequency;
          if ((long)d2.dmPelsWidth * d2.dmPelsHeight > (long)mw * mh) { mw = d2.dmPelsWidth; mh = d2.dmPelsHeight; }
        }
        m.MaxRefreshHzAtThisResolution = maxHz; m.MaxWidth = mw; m.MaxHeight = mh;
        for (uint j = 0; j < 16; j++) {
          DISPLAY_DEVICE mon = NewDev();
          if (!EnumDisplayDevices(ad.DeviceName, j, ref mon, 1)) break; // EDD_GET_DEVICE_INTERFACE_NAME
          if (!string.IsNullOrEmpty(mon.DeviceID)) m.MonitorInterfaceIds.Add(mon.DeviceID);
        }
        list.Add(m);
      }
      return list;
    }
  }

  public static class Nvme {
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern SafeFileHandle CreateFile(string lpFileName, uint dwDesiredAccess, uint dwShareMode, IntPtr lpSecurityAttributes, uint dwCreationDisposition, uint dwFlagsAndAttributes, IntPtr hTemplateFile);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool DeviceIoControl(SafeFileHandle hDevice, uint dwIoControlCode, IntPtr lpInBuffer, int nInBufferSize, IntPtr lpOutBuffer, int nOutBufferSize, out int lpBytesReturned, IntPtr lpOverlapped);

    // Devuelve los 512 bytes del log SMART/Health (log page 0x02) o null. access: 0xC0000000 (R/W, admin) o 0 (sin acceso, prueba sin admin).
    public static byte[] HealthLog(int diskNumber, uint access, out int win32Error) {
      win32Error = 0;
      using (SafeFileHandle h = CreateFile(@"\\.\PhysicalDrive" + diskNumber, access, 3, IntPtr.Zero, 3, 0, IntPtr.Zero)) {
        if (h.IsInvalid) { win32Error = Marshal.GetLastWin32Error(); return null; }
        const int hdr = 8, spd = 40, dataLen = 512; int total = hdr + spd + dataLen;
        IntPtr buf = Marshal.AllocHGlobal(total);
        try {
          for (int i = 0; i < total; i++) Marshal.WriteByte(buf, i, 0);
          Marshal.WriteInt32(buf, 0, 50);   // StorageDeviceProtocolSpecificProperty
          Marshal.WriteInt32(buf, 4, 0);    // PropertyStandardQuery
          Marshal.WriteInt32(buf, 8, 3);    // ProtocolTypeNvme
          Marshal.WriteInt32(buf, 12, 2);   // NVMeDataTypeLogPage
          Marshal.WriteInt32(buf, 16, 2);   // NVME_LOG_PAGE_HEALTH_INFO
          Marshal.WriteInt32(buf, 20, 0);   // ProtocolDataRequestSubValue
          Marshal.WriteInt32(buf, 24, spd); // ProtocolDataOffset = sizeof(STORAGE_PROTOCOL_SPECIFIC_DATA)
          Marshal.WriteInt32(buf, 28, dataLen);
          int ret;
          if (!DeviceIoControl(h, 0x002D1400, buf, total, buf, total, out ret, IntPtr.Zero)) { win32Error = Marshal.GetLastWin32Error(); return null; }
          int off = Marshal.ReadInt32(buf, 24); int len = Marshal.ReadInt32(buf, 28);
          if (off <= 0 || len < 512 || hdr + off + 512 > total) { win32Error = -1; return null; }
          byte[] data = new byte[512];
          Marshal.Copy(new IntPtr(buf.ToInt64() + hdr + off), data, 0, 512);
          return data;
        } finally { Marshal.FreeHGlobal(buf); }
      }
    }
  }
}
'@
try {
  if (-not ('JgNative.Nvme' -as [type])) { Add-Type -TypeDefinition $nativeSrc -Language CSharp -ErrorAction Stop }
  $nativeOk = $true
} catch { $out.errors['native'] = $_.Exception.Message }

function U64([byte[]]$b, [int]$o) { return [BitConverter]::ToUInt64($b, $o) }
function Parse-NvmeLog([byte[]]$b) {
  $tK = [int][BitConverter]::ToUInt16($b, 1)
  $sensors = @()
  for ($i = 0; $i -lt 8; $i++) { $k = [int][BitConverter]::ToUInt16($b, 200 + 2 * $i); if ($k -gt 0) { $sensors += ($k - 273) } }
  $duw = U64 $b 48; $dur = U64 $b 32
  return [ordered]@{
    criticalWarning = [int]$b[0]
    temperatureC = $(if ($tK -gt 0) { $tK - 273 } else { $null })
    availableSparePct = [int]$b[3]
    availableSpareThresholdPct = [int]$b[4]
    percentageUsed = [int]$b[5]
    lifeRemainingPct = [math]::Max(0, 100 - [int]$b[5])
    dataUnitsRead = $dur
    dataUnitsWritten = $duw
    tbRead = [math]::Round([double]$dur * 512000 / 1e12, 2)
    tbWritten = [math]::Round([double]$duw * 512000 / 1e12, 2)
    powerCycles = U64 $b 112
    powerOnHours = U64 $b 128
    unsafeShutdowns = U64 $b 144
    mediaErrors = U64 $b 160
    errorLogEntries = U64 $b 176
    warningTempMinutes = [BitConverter]::ToUInt32($b, 192)
    criticalTempMinutes = [BitConverter]::ToUInt32($b, 196)
    sensorsC = $sensors
  }
}
Section 'system' {
  $os = (Cim 'Win32_OperatingSystem')[0]
  $cs = (Cim 'Win32_ComputerSystem')[0]
  $cv = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
  $build = [int](RegVal $cv 'CurrentBuild')
  $boot = $os.LastBootUpTime
  $up = (Get-Date) - $boot
  $hiber = RegVal 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' 'HiberbootEnabled'
  $installUnix = RegVal $cv 'InstallDate'
  $lastUpdate = $null; $lastUpdateTitle = $null; $updSource = $null
  try {
    $sess = New-Object -ComObject Microsoft.Update.Session
    $srch = $sess.CreateUpdateSearcher()
    $n = $srch.GetTotalHistoryCount()
    if ($n -gt 0) {
      $hist = $srch.QueryHistory(0, [math]::Min($n, 100))
      foreach ($e in $hist) {
        if ($e.Operation -eq 1 -and ($e.ResultCode -eq 2 -or $e.ResultCode -eq 3) -and $e.Date) {
          if ($null -eq $lastUpdate -or $e.Date -gt $lastUpdate) { $lastUpdate = $e.Date; $lastUpdateTitle = $e.Title }
        }
      }
      $updSource = 'WUA'
    }
  } catch {}
  if ($null -eq $lastUpdate) {
    try {
      $hf = Get-HotFix -ErrorAction Stop | Where-Object { $_.InstalledOn } | Sort-Object InstalledOn -Descending | Select-Object -First 1
      if ($hf) { $lastUpdate = $hf.InstalledOn; $lastUpdateTitle = $hf.HotFixID; $updSource = 'HotFix' }
    } catch {}
  }
  [ordered]@{
    caption = $os.Caption
    isWindows11 = ($build -ge 22000)
    productNameRegistry = RegVal $cv 'ProductName'
    editionId = RegVal $cv 'EditionID'
    displayVersion = $(if (RegVal $cv 'DisplayVersion') { RegVal $cv 'DisplayVersion' } else { RegVal $cv 'ReleaseId' })
    build = $build
    ubr = RegVal $cv 'UBR'
    fullBuild = ('{0}.{1}' -f $build, (RegVal $cv 'UBR'))
    architecture = $os.OSArchitecture
    installDate = IsoDate $os.InstallDate
    installDateRegistryUnix = $installUnix
    lastBoot = IsoDate $boot
    uptimeHours = [math]::Round($up.TotalHours, 1)
    uptimeDays = [math]::Round($up.TotalDays, 1)
    fastStartupEnabled = $(if ($null -ne $hiber) { [int]$hiber -eq 1 } else { $null })
    lastUpdateInstalled = IsoDate $lastUpdate
    lastUpdateTitle = $lastUpdateTitle
    lastUpdateSource = $updSource
    daysSinceLastUpdate = $(if ($lastUpdate) { [math]::Round(((Get-Date) - [datetime]$lastUpdate).TotalDays, 0) } else { $null })
    manufacturer = $cs.Manufacturer
    model = $cs.Model
    pcSystemType = $cs.PCSystemType
    totalRamBytes = [uint64]$cs.TotalPhysicalMemory
  }
}

# ---------------- PLATFORM (sin admin) ----------------
Section 'platform' {
  $fw = RegVal 'HKLM:\SYSTEM\CurrentControlSet\Control' 'PEFirmwareType'
  $sb = RegVal 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' 'UEFISecureBootEnabled'
  $cpu = (Cim 'Win32_Processor')[0]
  $cs = (Cim 'Win32_ComputerSystem')[0]
  $tpmDev = $null; $tpmVer = $null
  try {
    $tpmDev = @(Cim 'Win32_PnPEntity' 'root/cimv2' "Service='TPM'") | Select-Object -First 1
    if ($tpmDev -and $tpmDev.Name -match '(\d\.\d)\s*$') { $tpmVer = $Matches[1] }
  } catch {}
  $vbs = $null
  try {
    $dg = (Cim 'Win32_DeviceGuard' 'root/Microsoft/Windows/DeviceGuard')[0]
    $vbs = [ordered]@{ vbsStatus = $dg.VirtualizationBasedSecurityStatus; servicesRunning = @($dg.SecurityServicesRunning) }
  } catch {}
  $bl = @()
  try {
    $shell = New-Object -ComObject Shell.Application
    foreach ($ld in (Cim 'Win32_LogicalDisk' 'root/cimv2' 'DriveType=3')) {
      $v = $null
      try { $v = $shell.NameSpace($ld.DeviceID).Self.ExtendedProperty('System.Volume.BitLockerProtection') } catch {}
      $bl += [ordered]@{ drive = $ld.DeviceID; shellProtection = $(if ($null -ne $v) { [int]$v } else { $null }) }
    }
  } catch {}
  $act = $null
  try {
    $lic = @(Cim 'SoftwareLicensingProduct' 'root/cimv2' "ApplicationID='55c92734-d682-4d71-983e-d6ec3f16059f' AND PartialProductKey IS NOT NULL")
    $p = $lic | Where-Object { $_.LicenseStatus -eq 1 } | Select-Object -First 1
    if (-not $p) { $p = $lic | Select-Object -First 1 }
    if ($p) {
      $chan = $null; try { $chan = $p.ProductKeyChannel } catch {}
      $act = [ordered]@{ licenseStatus = [int]$p.LicenseStatus; name = $p.Name; description = $p.Description; channel = $chan; graceMinutes = $p.GracePeriodRemaining }
    } else { $act = [ordered]@{ licenseStatus = 0; name = $null; description = $null; channel = $null; graceMinutes = $null } }
  } catch {}
  # Indicadores del "appraiser" de Windows Update (NO documentado; solo orientativo en Windows 10)
  $appraiser = @()
  try {
    $base = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\TargetVersionUpgradeExperienceIndicators'
    foreach ($k in @(Get-ChildItem -LiteralPath $base -ErrorAction Stop)) {
      $pp = Get-ItemProperty -LiteralPath $k.PSPath
      $appraiser += [ordered]@{ target = $k.PSChildName; upgEx = $pp.UpgEx; redReason = $pp.RedReason }
    }
  } catch {}
  $hyper = [bool]$cs.HypervisorPresent
  [ordered]@{
    firmwareType = $(switch ([int]$fw) { 1 { 'BIOS' } 2 { 'UEFI' } default { $null } })
    secureBootEnabled = $(if ($null -ne $sb) { [int]$sb -eq 1 } else { $null })
    tpm = [ordered]@{ present = ($null -ne $tpmDev); version = $tpmVer; deviceStatus = $(if ($tpmDev) { $tpmDev.Status } else { $null }); source = 'PnP' }
    virtualization = [ordered]@{
      firmwareEnabled = $(if ($hyper) { $true } else { [bool]$cpu.VirtualizationFirmwareEnabled })
      hypervisorPresent = $hyper
      vmMonitorModeExtensions = $cpu.VMMonitorModeExtensions
      slat = $cpu.SecondLevelAddressTranslationExtensions
    }
    deviceGuard = $vbs
    bitlockerShell = $bl
    activation = $act
    appraiserIndicators = $appraiser
  }
}
Section 'cpuRamGpu' {
  $cpus = Cim 'Win32_Processor'
  $perf = $null
  try { $perf = (Cim 'Win32_PerfFormattedData_Counters_ProcessorInformation' 'root/cimv2' "Name='_Total'")[0] } catch {}
  $cpuList = foreach ($c in $cpus) {
    $cur = $null
    if ($perf -and $perf.PercentProcessorPerformance -gt 0) { $cur = [int]([double]$c.MaxClockSpeed * $perf.PercentProcessorPerformance / 100) }
    [ordered]@{
      name = ([string]$c.Name).Trim(); manufacturer = $c.Manufacturer; socket = $c.SocketDesignation
      cores = $c.NumberOfCores; threads = $c.NumberOfLogicalProcessors
      baseClockMHz = $c.MaxClockSpeed; currentClockMHzEstimate = $cur
      loadPct = $(if ($perf) { $perf.PercentProcessorUtility } else { $c.LoadPercentage })
      l2CacheKB = $c.L2CacheSize; l3CacheKB = $c.L3CacheSize
    }
  }
  $arrays = @(Cim 'Win32_PhysicalMemoryArray' | Where-Object { $_.Use -eq 3 -or $null -eq $_.Use })
  $slots = ($arrays | Measure-Object -Property MemoryDevices -Sum).Sum
  $maxKB = ($arrays | ForEach-Object { if ($_.MaxCapacityEx) { [uint64]$_.MaxCapacityEx } else { [uint64]$_.MaxCapacity } } | Measure-Object -Sum).Sum
  $mods = foreach ($m in (Cim 'Win32_PhysicalMemory' | Where-Object { $_.Capacity -gt 0 })) {
    $pn = ([string]$m.PartNumber).Trim()
    $rated = $null
    if ($pn -match '(?<!\d)(2133|2400|2666|2667|2800|2933|3000|3200|3333|3466|3600|3733|3800|4000|4133|4266|4400|4600|4800|5200|5600|6000|6200|6400|6600|6800|7000|7200|7600|8000|8200|8400)(?!\d)') { $rated = [int]$Matches[1] }
    elseif ($pn -match '^KF[45](\d{2})C') { $rated = [int]$Matches[1] * 100 }
    elseif ($pn -match '^BL\d+G(\d{2})C') { $rated = [int]$Matches[1] * 100 }
    $cfg = [int]$m.ConfiguredClockSpeed; $spd = [int]$m.Speed
    [ordered]@{
      slot = $m.DeviceLocator; bank = $m.BankLabel
      capacityBytes = [uint64]$m.Capacity
      manufacturer = ([string]$m.Manufacturer).Trim(); partNumber = $pn; serial = Mask $m.SerialNumber
      speedMTs = $spd; configuredMTs = $cfg
      ratedFromPartNumberMTs = $rated
      xmpLikelyOff = $(if ($rated -and $cfg -gt 0 -and $rated -gt ($cfg + 100)) { $true } elseif ($rated) { $false } else { $null })
      belowJedec = $(if ($spd -gt 0 -and $cfg -gt 0) { $cfg -lt $spd } else { $null })
      formFactor = $m.FormFactor; smbiosMemoryType = $m.SMBIOSMemoryType
      configuredVoltageMv = $m.ConfiguredVoltage
    }
  }
  $mods = @($mods)
  # GPU + VRAM real desde el registro (AdapterRAM de WMI es UInt32 y se queda en 4 GB)
  $regGpus = @()
  try {
    $cls = 'SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
    $root = [Microsoft.Win32.Registry]::LocalMachine.OpenSubKey($cls)
    foreach ($sn in $root.GetSubKeyNames()) {
      if ($sn -notmatch '^\d{4}$') { continue }
      $k = $null
      try { $k = $root.OpenSubKey($sn) } catch { continue }
      if ($null -eq $k) { continue }
      $q = $k.GetValue('HardwareInformation.qwMemorySize'); $d = $k.GetValue('HardwareInformation.MemorySize')
      $bytes = $null
      if ($q -is [byte[]] -and $q.Length -ge 8) { $bytes = [BitConverter]::ToUInt64($q, 0) }
      elseif ($null -ne $q) { $bytes = [uint64]$q }
      elseif ($d -is [byte[]] -and $d.Length -ge 4) { $bytes = [uint64][BitConverter]::ToUInt32($d, 0) }
      elseif ($null -ne $d) { $bytes = [uint64][uint32]$d }
      $regGpus += [pscustomobject]@{ desc = $k.GetValue('DriverDesc'); match = $k.GetValue('MatchingDeviceId'); vram = $bytes }
      $k.Close()
    }
  } catch {}
  $gpus = foreach ($g in (Cim 'Win32_VideoController')) {
    $r = $regGpus | Where-Object { $_.match -and $g.PNPDeviceID -and ([string]$g.PNPDeviceID).StartsWith([string]$_.match, [StringComparison]::OrdinalIgnoreCase) } | Select-Object -First 1
    if (-not $r) { $r = $regGpus | Where-Object { $_.desc -eq $g.Name } | Select-Object -First 1 }
    $vram = $null; if ($r -and $r.vram) { $vram = $r.vram } elseif ($g.AdapterRAM) { $vram = [uint64][uint32]$g.AdapterRAM }
    [ordered]@{
      name = $g.Name; vendor = $g.AdapterCompatibility
      driverVersion = $g.DriverVersion; driverDate = IsoDate $g.DriverDate
      driverAgeDays = $(if ($g.DriverDate) { [int]((Get-Date) - $g.DriverDate).TotalDays } else { $null })
      vramBytes = $vram; vramSource = $(if ($r -and $r.vram) { 'registry' } else { 'wmi(capped 4GB)' })
      currentWidth = $g.CurrentHorizontalResolution; currentHeight = $g.CurrentVerticalResolution; currentRefreshHz = $g.CurrentRefreshRate
      pnpDeviceId = $g.PNPDeviceID; status = $g.Status
    }
  }
  $os = (Cim 'Win32_OperatingSystem')[0]
  [ordered]@{
    cpus = @($cpuList)
    ram = [ordered]@{
      totalVisibleBytes = [uint64]$os.TotalVisibleMemorySize * 1024
      freeBytes = [uint64]$os.FreePhysicalMemory * 1024
      slotsTotal = $slots; slotsUsed = $mods.Count
      maxCapacityBytes = $(if ($maxKB) { [uint64]$maxKB * 1024 } else { $null })
      modules = $mods
    }
    gpus = @($gpus)
  }
}

# ---------------- MONITORS ----------------
Section 'monitors' {
  $modes = @()
  if ($nativeOk) { try { $modes = @([JgNative.Display]::GetModes()) } catch { $out.errors['displayModes'] = $_.Exception.Message } }
  $ids = @(); $basic = @(); $conn = @()
  try { $ids = Cim 'WmiMonitorID' 'root/wmi' } catch { $out.errors['wmiMonitorID'] = $_.Exception.Message }
  try { $basic = Cim 'WmiMonitorBasicDisplayParams' 'root/wmi' } catch {}
  try { $conn = Cim 'WmiMonitorConnectionParams' 'root/wmi' } catch {}
  $list = foreach ($m in $ids) {
    $inst = [string]$m.InstanceName
    $key = ($inst -replace '_\d+$', '')
    $b = $basic | Where-Object { $_.InstanceName -eq $inst } | Select-Object -First 1
    $c = $conn | Where-Object { $_.InstanceName -eq $inst } | Select-Object -First 1
    $diag = $null
    if ($b -and $b.MaxHorizontalImageSize -gt 0 -and $b.MaxVerticalImageSize -gt 0) {
      $diag = [math]::Round([math]::Sqrt([math]::Pow($b.MaxHorizontalImageSize, 2) + [math]::Pow($b.MaxVerticalImageSize, 2)) / 2.54, 1)
    }
    $mode = $null
    foreach ($md in $modes) {
      foreach ($iid in $md.MonitorInterfaceIds) {
        $parts = ([string]$iid) -replace '^\\\\\?\\', '' -split '#'
        if ($parts.Count -ge 3 -and (($parts[0] + '\' + $parts[1] + '\' + $parts[2]) -ieq $key)) { $mode = $md }
      }
    }
    [ordered]@{
      manufacturerCode = DecodeU16 $m.ManufacturerName
      productCode = DecodeU16 $m.ProductCodeID
      name = DecodeU16 $m.UserFriendlyName
      serial = Mask (DecodeU16 $m.SerialNumberID)
      year = $m.YearOfManufacture; week = $m.WeekOfManufacture
      widthCm = $(if ($b) { $b.MaxHorizontalImageSize } else { $null }); heightCm = $(if ($b) { $b.MaxVerticalImageSize } else { $null })
      diagonalInchesApprox = $diag
      videoOutputTechnology = $(if ($c) { [int64]$c.VideoOutputTechnology } else { $null })
      active = $m.Active
      width = $(if ($mode) { $mode.Width } else { $null }); height = $(if ($mode) { $mode.Height } else { $null })
      refreshHz = $(if ($mode) { $mode.RefreshHz } else { $null })
      maxRefreshHzAtThisResolution = $(if ($mode) { $mode.MaxRefreshHzAtThisResolution } else { $null })
      maxWidth = $(if ($mode) { $mode.MaxWidth } else { $null }); maxHeight = $(if ($mode) { $mode.MaxHeight } else { $null })
      primary = $(if ($mode) { $mode.Primary } else { $null })
      gpu = $(if ($mode) { $mode.Adapter } else { $null })
    }
  }
  [ordered]@{
    monitors = @($list)
    displays = @($modes | ForEach-Object { [ordered]@{ device = $_.Device; adapter = $_.Adapter; primary = $_.Primary; width = $_.Width; height = $_.Height; refreshHz = $_.RefreshHz; maxRefreshHzAtThisResolution = $_.MaxRefreshHzAtThisResolution; maxWidth = $_.MaxWidth; maxHeight = $_.MaxHeight } })
  }
}

# ---------------- NETWORK ----------------
Section 'network' {
  $profiles = @(); try { $profiles = @(Get-NetConnectionProfile -ErrorAction Stop) } catch {}
  $adapters = foreach ($a in @(Get-NetAdapter -Physical -ErrorAction Stop)) {
    $ip4 = @(); $gw = $null; $dns = @()
    try { $ip4 = @(Get-NetIPAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction Stop | ForEach-Object { '{0}/{1}' -f $_.IPAddress, $_.PrefixLength }) } catch {}
    try { $gw = (Get-NetRoute -InterfaceIndex $a.ifIndex -DestinationPrefix '0.0.0.0/0' -ErrorAction Stop | Sort-Object RouteMetric | Select-Object -First 1).NextHop } catch {}
    try { $dns = @((Get-DnsClientServerAddress -InterfaceIndex $a.ifIndex -AddressFamily IPv4 -ErrorAction Stop).ServerAddresses) } catch {}
    $prof = $profiles | Where-Object { $_.InterfaceIndex -eq $a.ifIndex } | Select-Object -First 1
    [ordered]@{
      name = "$($a.Name)"; description = "$($a.InterfaceDescription)"; status = [string]$a.Status
      ndisPhysicalMedium = [int]$a.NdisPhysicalMedium; mediaType = "$($a.MediaType)"
      linkSpeed = "$($a.LinkSpeed)"; receiveBps = [uint64]$a.ReceiveLinkSpeed; transmitBps = [uint64]$a.TransmitLinkSpeed
      driverProvider = "$($a.DriverProvider)"; driverVersion = "$($a.DriverVersionString)"; driverDate = "$($a.DriverDate)"
      ipv4 = @($ip4); gateway = "$gw"; dns = @($dns)
      networkName = $(if ($prof) { "$($prof.Name)" } else { $null })
      ipv4Connectivity = $(if ($prof) { [string]$prof.IPv4Connectivity } else { $null })
    }
  }
  [ordered]@{ adapters = @($adapters) }
}

Section 'battery' {
  $wb = @(Cim 'Win32_Battery')
  if ($wb.Count -eq 0) { return [ordered]@{ present = $false } }
  $design = $null; $full = $null; $cycles = $null; $wmiErr = $null
  try {
    $design = (Cim 'BatteryStaticData' 'root/wmi' | Measure-Object -Property DesignedCapacity -Sum).Sum
    $full = (Cim 'BatteryFullChargedCapacity' 'root/wmi' | Measure-Object -Property FullChargedCapacity -Sum).Sum
    try { $cycles = (Cim 'BatteryCycleCount' 'root/wmi' | Measure-Object -Property CycleCount -Maximum).Maximum } catch {}
  } catch { $wmiErr = $_.Exception.Message }
  [ordered]@{
    present = $true
    chargePct = $wb[0].EstimatedChargeRemaining
    batteryStatus = $wb[0].BatteryStatus
    estimatedRunTimeMin = $(if ($wb[0].EstimatedRunTime -and $wb[0].EstimatedRunTime -lt 71582788) { $wb[0].EstimatedRunTime } else { $null })
    designCapacityMWh = $design; fullChargeCapacityMWh = $full
    healthPct = $(if ($design -gt 0 -and $full -gt 0) { [math]::Round(100.0 * $full / $design, 1) } else { $null })
    cycleCount = $(if ($cycles -gt 0) { $cycles } else { $null })
    wmiError = $wmiErr
  }
}

# ---------------- DISK (parte sin admin: estado basico; contadores y SMART en el script admin) ----------------
Section 'disk' {
  $pds = Cim 'MSFT_PhysicalDisk' 'root/Microsoft/Windows/Storage'
  $list = foreach ($p in $pds) {
    $nv = $null; $nvErr = $null
    if ($nativeOk -and [int]$p.BusType -eq 17) {
      try { $e = 0; $raw = [JgNative.Nvme]::HealthLog([int]$p.DeviceId, [uint32]0, [ref]$e); if ($raw) { $nv = Parse-NvmeLog $raw } else { $nvErr = $e } } catch { $nvErr = $_.Exception.Message }
    }
    [ordered]@{
      deviceId = $p.DeviceId; model = $p.FriendlyName; serial = Mask $p.SerialNumber; firmware = $p.FirmwareVersion
      sizeBytes = [uint64]$p.Size; mediaType = [int]$p.MediaType; busType = [int]$p.BusType; spindleSpeed = $p.SpindleSpeed
      physicalSectorSize = $p.PhysicalSectorSize; logicalSectorSize = $p.LogicalSectorSize
      healthStatus = [int]$p.HealthStatus; operationalStatus = @($p.OperationalStatus | ForEach-Object { [int]$_ }); operationalDetails = @($p.OperationalDetails)
      nvme = $nv; nvmeError = $nvErr
      lifeRemainingPct = $(if ($nv) { $nv.lifeRemainingPct } else { $null }); lifeSource = $(if ($nv) { 'nvme_log' } else { $null })
      temperatureC = $(if ($nv) { $nv.temperatureC } else { $null }); powerOnHours = $(if ($nv) { $nv.powerOnHours } else { $null })
      tbWritten = $(if ($nv) { $nv.tbWritten } else { $null })
      counters = $null; ata = $null; ataPredictFailure = $null
    }
  }
  $list = @($list)
  [ordered]@{ physical = $list; needsAdminForCounters = $true }
}

# ---------------- TEMPERATURES (sin admin) ----------------
Section 'temperatures' {
  $zones = @()
  try {
    $zones = @(Cim 'Win32_PerfFormattedData_Counters_ThermalZoneInformation' | ForEach-Object {
      $c = $null
      if ($_.HighPrecisionTemperature -gt 0) { $c = [math]::Round($_.HighPrecisionTemperature / 10.0 - 273.15, 1) } elseif ($_.Temperature -gt 0) { $c = [math]::Round($_.Temperature - 273.15, 1) }
      [ordered]@{ name = $_.Name; celsius = $c; passiveLimitPct = $_.PercentPassiveLimit; throttleReasons = $_.ThrottleReasons }
    })
  } catch {}
  $nv = @()
  $smi = @("$env:SystemRoot\System32\nvidia-smi.exe", "$env:ProgramFiles\NVIDIA Corporation\NVSMI\nvidia-smi.exe") | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
  if ($smi) {
    try {
      $lines = & $smi '--query-gpu=index,temperature.gpu,utilization.gpu,memory.total,memory.used,fan.speed,power.draw,driver_version,name' '--format=csv,noheader,nounits' 2>$null
      foreach ($l in @($lines)) {
        $f = ([string]$l) -split ',\s*'
        if ($f.Count -lt 9) { continue }
        $num = { param($s) $d = 0.0; if ([double]::TryParse($s.Trim(), [Globalization.NumberStyles]::Float, [Globalization.CultureInfo]::InvariantCulture, [ref]$d)) { $d } else { $null } }
        $nv += [ordered]@{
          index = & $num $f[0]; temperatureC = & $num $f[1]; utilizationPct = & $num $f[2]
          memoryTotalMiB = & $num $f[3]; memoryUsedMiB = & $num $f[4]; fanPct = & $num $f[5]; powerW = & $num $f[6]
          driverVersion = $f[7].Trim(); name = (($f[8..($f.Count - 1)]) -join ', ').Trim()
        }
      }
    } catch { $out.errors['nvidiaSmi'] = $_.Exception.Message }
  }
  [ordered]@{ acpiThermalZones = $zones; nvidia = $nv; nvidiaSmiPath = $smi }
}


ConvertTo-Json -InputObject $out -Depth 7 -Compress
