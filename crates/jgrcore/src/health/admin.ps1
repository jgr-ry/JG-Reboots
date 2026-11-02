# JG Reboots - health details that need administrator rights (one UAC prompt). Prints one JSON document.
$out = [ordered]@{ schema = 1; kind = 'admin'; errors = [ordered]@{} }

function Mask([object]$s) {
  if ($null -eq $s) { return $null }
  $t = ([string]$s).Trim()
  if ($t.Length -eq 0) { return $null }
  if ($t.Length -le 4) { return ('*' * $t.Length) }
  return ('*' * ($t.Length - 4)) + $t.Substring($t.Length - 4)
}
function Section([string]$name, [scriptblock]$sb) {
  try { $out[$name] = & $sb } catch { $out[$name] = $null; $out.errors[$name] = $_.Exception.Message }
}
function Cim([string]$cls, [string]$ns = 'root/cimv2', [string]$filter = $null) {
  if ($filter) { return @(Get-CimInstance -Namespace $ns -ClassName $cls -Filter $filter -ErrorAction Stop) }
  return @(Get-CimInstance -Namespace $ns -ClassName $cls -ErrorAction Stop)
}
# ---------- NVMe SMART/Health log via IOCTL_STORAGE_QUERY_PROPERTY (sin herramientas de terceros) ----------
$nativeOk = $false
$nativeSrc = @'
using System;
using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;
namespace JgNativeAdmin {
  public static class Nvme {
    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern SafeFileHandle CreateFile(string lpFileName, uint dwDesiredAccess, uint dwShareMode, IntPtr lpSecurityAttributes, uint dwCreationDisposition, uint dwFlagsAndAttributes, IntPtr hTemplateFile);
    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool DeviceIoControl(SafeFileHandle hDevice, uint dwIoControlCode, IntPtr lpInBuffer, int nInBufferSize, IntPtr lpOutBuffer, int nOutBufferSize, out int lpBytesReturned, IntPtr lpOverlapped);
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
          Marshal.WriteInt32(buf, 20, 0);
          Marshal.WriteInt32(buf, 24, spd); // ProtocolDataOffset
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
  if (-not ('JgNativeAdmin.Nvme' -as [type])) { Add-Type -TypeDefinition $nativeSrc -Language CSharp -ErrorAction Stop }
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
# ---------- ATA SMART (root\wmi MSStorageDriver_*). Solo SATA/PATA con storahci/controlador compatible; NVMe/USB normalmente no. ----------
function Parse-AtaSmart([byte[]]$data, [byte[]]$thr, [string]$model) {
  $thrMap = @{}
  if ($thr) { for ($i = 0; $i -lt 30; $i++) { $o = 2 + $i * 12; if ($o + 1 -ge $thr.Length) { break }; if ($thr[$o] -ne 0) { $thrMap[[int]$thr[$o]] = [int]$thr[$o + 1] } } }
  $attrs = @{}; $list = @(); $below = @()
  for ($i = 0; $i -lt 30; $i++) {
    $o = 2 + $i * 12
    if ($o + 11 -ge $data.Length) { break }
    $id = [int]$data[$o]
    if ($id -eq 0) { continue }
    $raw = [uint64]0
    for ($k = 5; $k -ge 0; $k--) { $raw = [uint64]($raw * 256 + [uint64]$data[$o + 5 + $k]) }
    $cur = [int]$data[$o + 3]; $wor = [int]$data[$o + 4]
    $t = $(if ($thrMap.ContainsKey($id)) { $thrMap[$id] } else { 0 })
    $attrs[$id] = [pscustomobject]@{ cur = $cur; worst = $wor; thr = $t; raw = $raw; raw0 = [int]$data[$o + 5]; raw16 = [int]$data[$o + 5] + 256 * [int]$data[$o + 6] }
    $list += ('{0:X2}:{1}/{2}/{3}/{4}' -f $id, $cur, $wor, $t, $raw)
    # Atributos criticos (misma lista que CrystalDiskInfo) con valor normalizado por debajo del umbral del fabricante
    $critical = (($id -ge 0x01 -and $id -le 0x0D) -or $id -eq 0x16 -or ($id -ge 0xBB -and $id -le 0xBD) -or ($id -ge 0xBF -and $id -le 0xC1) -or ($id -ge 0xC3 -and $id -le 0xD1) -or ($id -ge 0xD3 -and $id -le 0xD4) -or ($id -ge 0xDC -and $id -le 0xE4) -or ($id -ge 0xE6 -and $id -le 0xE7) -or $id -eq 0xF0 -or $id -eq 0xFA -or $id -eq 0xFE)
    if ($critical -and $t -gt 0 -and $cur -le $t) { $below += ('{0:X2}' -f $id) }
  }
  function A($id) { if ($attrs.ContainsKey($id)) { return $attrs[$id] }; return $null }
  $temp = $null
  if (A 0xC2) { $temp = (A 0xC2).raw0 } elseif (A 0xBE) { $temp = (A 0xBE).raw0 }
  if ($temp -le 0 -or $temp -gt 120) { $temp = $null }
  # Vida restante SSD SATA: atributo especifico de fabricante, valor NORMALIZADO (heuristico, ver CrystalDiskInfo)
  $life = $null; $lifeId = $null
  foreach ($cand in @(0xE7, 0xA9, 0xB1, 0xCA, 0xAD)) { $a = A $cand; if ($a -and $a.cur -gt 0 -and $a.cur -le 100) { $life = $a.cur; $lifeId = ('{0:X2}' -f $cand); break } }
  if ($null -eq $life -and $model -match 'INTEL') { $a = A 0xE9; if ($a -and $a.cur -le 100) { $life = $a.cur; $lifeId = 'E9' } }
  return [ordered]@{
    reallocatedSectors = $(if (A 0x05) { (A 0x05).raw16 } else { $null })
    pendingSectors = $(if (A 0xC5) { (A 0xC5).raw16 } else { $null })
    offlineUncorrectable = $(if (A 0xC6) { (A 0xC6).raw16 } else { $null })
    reportedUncorrectable = $(if (A 0xBB) { (A 0xBB).raw16 } else { $null })
    powerOnHoursRaw = $(if (A 0x09) { [uint64]((A 0x09).raw % 4294967296) } else { $null })
    powerCyclesRaw = $(if (A 0x0C) { (A 0x0C).raw } else { $null })
    temperatureC = $temp
    lifeRemainingPct = $life; lifeAttrId = $lifeId
    totalWritesRawF1 = $(if (A 0xF1) { (A 0xF1).raw } else { $null })
    belowThreshold = $below
    attributes = $list
  }
}
# ---------------- DISK ----------------
Section 'disk' {
  $pds = Cim 'MSFT_PhysicalDisk' 'root/Microsoft/Windows/Storage'
  # Contadores de fiabilidad (requiere admin)
  $counters = @{}
  try {
    foreach ($pd in @(Get-PhysicalDisk -ErrorAction Stop)) {
      try {
        $rc = $pd | Get-StorageReliabilityCounter -ErrorAction Stop
        if ($rc) { $counters[[string]$pd.DeviceId] = $rc }
      } catch { $out.errors[('counters_' + $pd.DeviceId)] = $_.Exception.Message }
    }
  } catch { $out.errors['counters'] = $_.Exception.Message }
  # SMART ATA
  $ataByIndex = @{}
  try {
    $drives = Cim 'Win32_DiskDrive'
    $st = @(); $dt = @(); $th = @()
    try { $st = Cim 'MSStorageDriver_FailurePredictStatus' 'root/wmi' } catch {}
    try { $dt = Cim 'MSStorageDriver_FailurePredictData' 'root/wmi' } catch {}
    try { $th = Cim 'MSStorageDriver_FailurePredictThresholds' 'root/wmi' } catch {}
    foreach ($s in $st) {
      $key = ([string]$s.InstanceName) -replace '_\d+$', ''
      $drv = $drives | Where-Object { ([string]$_.PNPDeviceID) -ieq $key } | Select-Object -First 1
      if (-not $drv) { continue }
      $data = $dt | Where-Object { $_.InstanceName -eq $s.InstanceName } | Select-Object -First 1
      $thr = $th | Where-Object { $_.InstanceName -eq $s.InstanceName } | Select-Object -First 1
      $parsed = $null
      if ($data -and $data.VendorSpecific) { $parsed = Parse-AtaSmart ([byte[]]$data.VendorSpecific) $(if ($thr) { [byte[]]$thr.VendorSpecific } else { $null }) ([string]$drv.Model) }
      $ataByIndex[[string]$drv.Index] = [pscustomobject]@{ predictFailure = [bool]$s.PredictFailure; reason = [int]$s.Reason; smart = $parsed }
    }
  } catch { $out.errors['ataSmart'] = $_.Exception.Message }

  $list = foreach ($p in $pds) {
    $id = [string]$p.DeviceId
    $rc = $counters[$id]
    $cObj = $null
    if ($rc) {
      $cObj = [ordered]@{
        wearPct = $rc.Wear; temperatureC = $rc.Temperature; temperatureMaxC = $rc.TemperatureMax
        powerOnHours = $rc.PowerOnHours; manufactureDate = $rc.ManufactureDate
        readErrorsTotal = $rc.ReadErrorsTotal; readErrorsCorrected = $rc.ReadErrorsCorrected; readErrorsUncorrected = $rc.ReadErrorsUncorrected
        writeErrorsTotal = $rc.WriteErrorsTotal; writeErrorsCorrected = $rc.WriteErrorsCorrected; writeErrorsUncorrected = $rc.WriteErrorsUncorrected
        startStopCycleCount = $rc.StartStopCycleCount; startStopCycleCountMax = $rc.StartStopCycleCountMax
        loadUnloadCycleCount = $rc.LoadUnloadCycleCount; loadUnloadCycleCountMax = $rc.LoadUnloadCycleCountMax
        readLatencyMaxMs = $rc.ReadLatencyMax; writeLatencyMaxMs = $rc.WriteLatencyMax; flushLatencyMaxMs = $rc.FlushLatencyMax
      }
    }
    $nv = $null; $nvErr = $null
    if ($nativeOk -and [int]$p.BusType -eq 17) {
      try { $e = 0; $raw = [JgNativeAdmin.Nvme]::HealthLog([int]$id, [uint32]3221225472, [ref]$e); if ($raw) { $nv = Parse-NvmeLog $raw } else { $nvErr = $e } } catch { $nvErr = $_.Exception.Message }
    }
    $ata = $ataByIndex[$id]
    # Vida restante: NVMe log > contador Wear > atributo SATA (heuristico)
    $life = $null; $lifeSrc = $null
    if ($nv) { $life = $nv.lifeRemainingPct; $lifeSrc = 'nvme_log' }
    elseif ($cObj -and $null -ne $cObj.wearPct -and ([int]$p.MediaType -eq 4 -or [int]$p.BusType -eq 17 -or $cObj.wearPct -gt 0)) { $life = [math]::Max(0, 100 - [int]$cObj.wearPct); $lifeSrc = 'reliability_counter' }
    elseif ($ata -and $ata.smart -and $null -ne $ata.smart.lifeRemainingPct -and [int]$p.MediaType -ne 3) { $life = $ata.smart.lifeRemainingPct; $lifeSrc = ('ata_attr_' + $ata.smart.lifeAttrId) }
    # Temperatura: NVMe log > contador > SMART 194
    $temp = $null
    if ($nv -and $nv.temperatureC) { $temp = $nv.temperatureC } elseif ($cObj -and $cObj.temperatureC -gt 0) { $temp = [int]$cObj.temperatureC } elseif ($ata -and $ata.smart) { $temp = $ata.smart.temperatureC }
    # Horas encendido
    $poh = $null
    if ($nv) { $poh = $nv.powerOnHours } elseif ($cObj -and $cObj.powerOnHours -gt 0) { $poh = $cObj.powerOnHours } elseif ($ata -and $ata.smart) { $poh = $ata.smart.powerOnHoursRaw }
    $d = [ordered]@{
      deviceId = $id; model = $p.FriendlyName; serial = Mask $p.SerialNumber; firmware = $p.FirmwareVersion
      sizeBytes = [uint64]$p.Size; mediaType = [int]$p.MediaType; busType = [int]$p.BusType; spindleSpeed = $p.SpindleSpeed
      healthStatus = [int]$p.HealthStatus; operationalStatus = @($p.OperationalStatus | ForEach-Object { [int]$_ }); operationalDetails = @($p.OperationalDetails)
      lifeRemainingPct = $life; lifeSource = $lifeSrc
      temperatureC = $temp; powerOnHours = $poh
      tbWritten = $(if ($nv) { $nv.tbWritten } else { $null })
      counters = $cObj
      nvme = $nv; nvmeError = $nvErr
      ataPredictFailure = $(if ($ata) { $ata.predictFailure } else { $null })
      ata = $(if ($ata) { $ata.smart } else { $null })
    }
    $d
  }
  [ordered]@{ physical = @($list) }
}

# ---------------- BATTERY ----------------
Section 'battery' {
  $wb = @(Cim 'Win32_Battery')
  if ($wb.Count -eq 0) { return [ordered]@{ present = $false } }
  $design = $null; $full = $null; $cycles = $null; $src = $null; $chem = $null; $maker = $null
  try {
    $sd = Cim 'BatteryStaticData' 'root/wmi'
    $design = ($sd | Measure-Object -Property DesignedCapacity -Sum).Sum
    $maker = ($sd | Select-Object -First 1).ManufactureName
    $full = (Cim 'BatteryFullChargedCapacity' 'root/wmi' | Measure-Object -Property FullChargedCapacity -Sum).Sum
    try { $cycles = (Cim 'BatteryCycleCount' 'root/wmi' | Measure-Object -Property CycleCount -Maximum).Maximum } catch {}
    $src = 'wmi'
  } catch { $out.errors['batteryWmi'] = $_.Exception.Message }
  if (-not ($design -gt 0 -and $full -gt 0)) {
    # Respaldo: informe XML de powercfg (independiente del idioma)
    try {
      $xmlPath = Join-Path $env:TEMP ('jgr-battery-' + [guid]::NewGuid().ToString('N') + '.xml')
      & "$env:SystemRoot\System32\powercfg.exe" /batteryreport /xml /output $xmlPath | Out-Null
      if (Test-Path -LiteralPath $xmlPath) {
        [xml]$x = Get-Content -LiteralPath $xmlPath -Raw
        $bats = @($x.SelectNodes("//*[local-name()='Batteries']/*[local-name()='Battery']"))
        $design = 0; $full = 0; $cycles = 0
        foreach ($b in $bats) {
          $design += [double]$b.SelectSingleNode("*[local-name()='DesignCapacity']").InnerText
          $full += [double]$b.SelectSingleNode("*[local-name()='FullChargeCapacity']").InnerText
          $cc = $b.SelectSingleNode("*[local-name()='CycleCount']"); if ($cc) { $cycles = [math]::Max($cycles, [double]$cc.InnerText) }
          $ch = $b.SelectSingleNode("*[local-name()='Chemistry']"); if ($ch) { $chem = $ch.InnerText }
          $mf = $b.SelectSingleNode("*[local-name()='Manufacturer']"); if ($mf) { $maker = $mf.InnerText }
        }
        Remove-Item -LiteralPath $xmlPath -Force -ErrorAction SilentlyContinue
        $src = 'powercfg'
      }
    } catch { $out.errors['batteryPowercfg'] = $_.Exception.Message }
  }
  $bs = $null
  try { $bs = (Cim 'BatteryStatus' 'root/wmi')[0] } catch {}
  [ordered]@{
    present = $true
    chargePct = $wb[0].EstimatedChargeRemaining
    batteryStatus = $wb[0].BatteryStatus
    designCapacityMWh = $design; fullChargeCapacityMWh = $full
    healthPct = $(if ($design -gt 0 -and $full -gt 0) { [math]::Round(100.0 * $full / $design, 1) } else { $null })
    cycleCount = $(if ($cycles -gt 0) { $cycles } else { $null })
    manufacturer = $maker; chemistry = $chem; source = $src
    powerOnline = $(if ($bs) { $bs.PowerOnline } else { $null })
    chargeRateMW = $(if ($bs) { $bs.ChargeRate } else { $null }); dischargeRateMW = $(if ($bs) { $bs.DischargeRate } else { $null })
    voltageMV = $(if ($bs) { $bs.Voltage } else { $null })
  }
}

# ---------------- PLATFORM (admin) ----------------
Section 'platform' {
  $tpm = $null
  try {
    $t = Get-Tpm -ErrorAction Stop
    $spec = $null; try { $spec = ((Cim 'Win32_Tpm' 'root/cimv2/Security/MicrosoftTpm')[0].SpecVersion -split ',')[0].Trim() } catch {}
    $tpm = [ordered]@{ present = [bool]$t.TpmPresent; ready = [bool]$t.TpmReady; enabled = $t.TpmEnabled; activated = $t.TpmActivated; manufacturer = $t.ManufacturerIdTxt; manufacturerVersion = $t.ManufacturerVersion; specVersion = $spec }
  } catch { $out.errors['tpm'] = $_.Exception.Message }
  $sb = $null
  try { $sb = [ordered]@{ supported = $true; enabled = [bool](Confirm-SecureBootUEFI -ErrorAction Stop) } }
  catch [System.PlatformNotSupportedException] { $sb = [ordered]@{ supported = $false; enabled = $false } }
  catch { $out.errors['secureBoot'] = $_.Exception.Message }
  $bl = @()
  try {
    foreach ($v in @(Get-BitLockerVolume -ErrorAction Stop)) {
      $bl += [ordered]@{
        mountPoint = $v.MountPoint; volumeType = [string]$v.VolumeType; volumeStatus = [string]$v.VolumeStatus
        protectionStatus = [string]$v.ProtectionStatus; encryptionPercentage = $v.EncryptionPercentage
        encryptionMethod = [string]$v.EncryptionMethod; lockStatus = [string]$v.LockStatus
        keyProtectorTypes = @($v.KeyProtector | ForEach-Object { [string]$_.KeyProtectorType })
      }
    }
  } catch {
    try {
      foreach ($v in (Cim 'Win32_EncryptableVolume' 'root/cimv2/Security/MicrosoftVolumeEncryption')) {
        $bl += [ordered]@{ mountPoint = $v.DriveLetter; protectionStatus = $(if ($v.ProtectionStatus -eq 1) { 'On' } elseif ($v.ProtectionStatus -eq 0) { 'Off' } else { 'Unknown' }); protectionStatusCode = $v.ProtectionStatus; conversionStatusCode = $v.ConversionStatus; encryptionMethodCode = $v.EncryptionMethod }
      }
    } catch { $out.errors['bitlocker'] = $_.Exception.Message }
  }
  [ordered]@{ tpm = $tpm; secureBoot = $sb; bitlocker = $bl }
}
ConvertTo-Json -InputObject $out -Depth 7 -Compress
