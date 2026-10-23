//! What this PC is made of (CPU, graphics, memory, disks, board, Windows) and which
//! devices have driver problems, read through WMI/CIM with one PowerShell script.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::proc;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Inventory {
    pub computer: String,
    pub os: Os,
    pub cpu: Cpu,
    pub gpus: Vec<Gpu>,
    pub memory_bytes: u64,
    pub memory_modules: Vec<MemoryModule>,
    pub disks: Vec<Disk>,
    pub volumes: Vec<Volume>,
    pub board: Board,
    pub problem_devices: Vec<ProblemDevice>,
    /// PC maker and model (laptops: where to find their drivers).
    pub system: SystemModel,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Os {
    pub name: String,
    pub version: String,
    pub build: String,
    pub arch: String,
    pub install_date: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Cpu {
    pub name: String,
    pub cores: u32,
    pub threads: u32,
    pub vendor: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Gpu {
    pub name: String,
    /// "nvidia", "amd", "intel" or "other".
    pub vendor: String,
    pub driver_version: String,
    pub driver_date: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct MemoryModule {
    pub capacity_bytes: u64,
    pub speed_mhz: u32,
    pub maker: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Disk {
    pub model: String,
    pub size_bytes: u64,
    /// "SSD", "HDD" or "".
    pub media: String,
    /// "Healthy", "Warning", "Unhealthy" or "".
    pub health: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Volume {
    pub letter: String,
    pub size_bytes: u64,
    pub free_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Board {
    pub maker: String,
    pub product: String,
    pub bios: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SystemModel {
    pub maker: String,
    pub model: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProblemDevice {
    pub name: String,
    pub class: String,
    /// Device Manager's problem code (28 = no driver installed).
    pub code: u32,
}

/// The script: every query in its own try so one failing class doesn't lose the rest.
pub const SCRIPT: &str = r#"
function Q($c, $f) { try { if ($f) { Get-CimInstance -ClassName $c -Filter $f } else { Get-CimInstance -ClassName $c } } catch { @() } }
$os = Q Win32_OperatingSystem | Select-Object -First 1
$cs = Q Win32_ComputerSystem | Select-Object -First 1
$bb = Q Win32_BaseBoard | Select-Object -First 1
$bios = Q Win32_BIOS | Select-Object -First 1
$cpu = Q Win32_Processor | Select-Object -First 1
$disks = @(); try { $disks = @(Get-PhysicalDisk | ForEach-Object { [ordered]@{ model = "$($_.FriendlyName)"; sizeBytes = [uint64]$_.Size; media = "$($_.MediaType)"; health = "$($_.HealthStatus)" } }) } catch {}
if (-not $disks.Count) { $disks = @(Q Win32_DiskDrive | ForEach-Object { [ordered]@{ model = "$($_.Model)"; sizeBytes = [uint64]$_.Size; media = ''; health = '' } }) }
[ordered]@{
  computer = "$env:COMPUTERNAME"
  os = [ordered]@{ name = "$($os.Caption)"; version = "$($os.Version)"; build = "$($os.BuildNumber)"; arch = "$($os.OSArchitecture)"; installDate = if ($os.InstallDate) { $os.InstallDate.ToString('yyyy-MM-dd') } else { '' } }
  cpu = [ordered]@{ name = "$($cpu.Name)".Trim(); cores = [int]$cpu.NumberOfCores; threads = [int]$cpu.NumberOfLogicalProcessors; vendor = "$($cpu.Manufacturer)" }
  gpus = @(Q Win32_VideoController | ForEach-Object { [ordered]@{ name = "$($_.Name)"; pnp = "$($_.PNPDeviceID)"; driverVersion = "$($_.DriverVersion)"; driverDate = if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { '' } } })
  memoryBytes = [uint64]$cs.TotalPhysicalMemory
  memoryModules = @(Q Win32_PhysicalMemory | ForEach-Object { [ordered]@{ capacityBytes = [uint64]$_.Capacity; speedMhz = [int]$_.Speed; maker = "$($_.Manufacturer)".Trim() } })
  disks = $disks
  volumes = @(Q Win32_LogicalDisk 'DriveType=3' | ForEach-Object { [ordered]@{ letter = "$($_.DeviceID)"; sizeBytes = [uint64]$_.Size; freeBytes = [uint64]$_.FreeSpace } })
  board = [ordered]@{ maker = "$($bb.Manufacturer)"; product = "$($bb.Product)"; bios = "$($bios.SMBIOSBIOSVersion)" }
  system = [ordered]@{ maker = "$($cs.Manufacturer)"; model = "$($cs.Model)" }
  problemDevices = @(Q Win32_PnPEntity 'ConfigManagerErrorCode <> 0' | ForEach-Object { [ordered]@{ name = if ($_.Name) { "$($_.Name)" } else { "$($_.DeviceID)" }; class = "$($_.PNPClass)"; code = [int]$_.ConfigManagerErrorCode } })
} | ConvertTo-Json -Depth 5 -Compress
"#;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGpu {
    #[serde(default)]
    name: String,
    #[serde(default)]
    pnp: String,
    #[serde(default)]
    driver_version: String,
    #[serde(default)]
    driver_date: String,
}

/// GPU vendor from the PCI vendor id in its device id, or from its name.
pub fn gpu_vendor(name: &str, pnp: &str) -> &'static str {
    let p = pnp.to_ascii_uppercase();
    let n = name.to_ascii_lowercase();
    if p.contains("VEN_10DE") || n.contains("nvidia") || n.contains("geforce") {
        "nvidia"
    } else if p.contains("VEN_1002") || p.contains("VEN_1022") || n.contains("radeon") || n.contains("amd") {
        "amd"
    } else if p.contains("VEN_8086") || n.contains("intel") {
        "intel"
    } else {
        "other"
    }
}

/// PowerShell's ConvertTo-Json turns a one-element array into an object: accept both.
fn arrayify(v: &mut serde_json::Value, key: &str) {
    if let Some(x) = v.get_mut(key) {
        if x.is_object() {
            *x = serde_json::Value::Array(vec![x.take()]);
        } else if x.is_null() {
            *x = serde_json::Value::Array(vec![]);
        }
    }
}

pub fn parse(mut v: serde_json::Value) -> Result<Inventory, String> {
    for k in ["gpus", "memoryModules", "disks", "volumes", "problemDevices"] {
        arrayify(&mut v, k);
    }
    let raw_gpus: Vec<RawGpu> = serde_json::from_value(v.get("gpus").cloned().unwrap_or_default()).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        o.remove("gpus");
    }
    let mut inv: Inventory = serde_json::from_value(v).map_err(|e| e.to_string())?;
    inv.gpus = raw_gpus
        .into_iter()
        // Remote-desktop and virtual display adapters aren't graphics cards.
        .filter(|g| !g.name.to_ascii_lowercase().contains("remote display") && !g.name.contains("Microsoft Basic"))
        .map(|g| Gpu { vendor: gpu_vendor(&g.name, &g.pnp).into(), name: g.name, driver_version: g.driver_version, driver_date: g.driver_date })
        .collect();
    let v = inv.cpu.vendor.to_ascii_lowercase();
    inv.cpu.vendor = if v.contains("intel") {
        "intel".into()
    } else if v.contains("amd") {
        "amd".into()
    } else {
        v
    };
    Ok(inv)
}

/// Reads this PC's inventory (Windows only; a few seconds).
pub fn read() -> Result<Inventory, String> {
    if !cfg!(windows) {
        return Err("the inventory needs Windows".into());
    }
    parse(proc::powershell_json(SCRIPT, Duration::from_secs(60))?)
}

/// A driver the user should get, and where.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DriverHint {
    /// "gpu", "chipset", "laptop" or "missing".
    pub kind: String,
    pub vendor: String,
    /// What it is for (the device or the PC model).
    pub target: String,
    /// Catalog app id that installs or opens it, when there is one.
    pub app_id: Option<String>,
    /// Official page to open otherwise.
    pub url: Option<String>,
}

pub const INTEL_DRIVERS: &str = "https://www.intel.com/content/www/us/en/support/detect.html";
pub const AMD_DRIVERS: &str = "https://www.amd.com/en/support/download/drivers.html";

/// Which drivers to suggest for this PC.
pub fn driver_hints(inv: &Inventory) -> Vec<DriverHint> {
    let mut out = Vec::new();
    for g in &inv.gpus {
        let (app_id, url) = match g.vendor.as_str() {
            "nvidia" => (Some("nvidia-app"), None),
            "amd" => (Some("amd-software"), None),
            "intel" => (None, Some(INTEL_DRIVERS)),
            _ => continue,
        };
        if out.iter().any(|h: &DriverHint| h.kind == "gpu" && h.vendor == g.vendor) {
            continue;
        }
        out.push(DriverHint { kind: "gpu".into(), vendor: g.vendor.clone(), target: g.name.clone(), app_id: app_id.map(String::from), url: url.map(String::from) });
    }
    // Chipset drivers come from the CPU maker (Intel's assistant also covers chipset).
    match inv.cpu.vendor.as_str() {
        "amd" => out.push(DriverHint { kind: "chipset".into(), vendor: "amd".into(), target: inv.cpu.name.clone(), app_id: None, url: Some(AMD_DRIVERS.into()) }),
        "intel" if !out.iter().any(|h| h.vendor == "intel") => {
            out.push(DriverHint { kind: "chipset".into(), vendor: "intel".into(), target: inv.cpu.name.clone(), app_id: None, url: Some(INTEL_DRIVERS.into()) })
        }
        _ => {}
    }
    if !inv.problem_devices.is_empty() {
        out.push(DriverHint {
            kind: "missing".into(),
            vendor: String::new(),
            target: inv.problem_devices.iter().map(|d| d.name.clone()).collect::<Vec<_>>().join(", "),
            app_id: None,
            url: None,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"computer":"JOSE-PC","os":{"name":"Microsoft Windows 11 Pro","version":"10.0.26100","build":"26100","arch":"64 bits","installDate":"2026-10-20"},
      "cpu":{"name":"AMD Ryzen 7 7800X3D 8-Core Processor","cores":8,"threads":16,"vendor":"AuthenticAMD"},
      "gpus":{"name":"NVIDIA GeForce RTX 4070","pnp":"PCI\\VEN_10DE&DEV_2786","driverVersion":"32.0.15.6094","driverDate":"2026-09-01"},
      "memoryBytes":34359738368,"memoryModules":[{"capacityBytes":17179869184,"speedMhz":6000,"maker":"Kingston"},{"capacityBytes":17179869184,"speedMhz":6000,"maker":"Kingston"}],
      "disks":{"model":"Samsung SSD 990 PRO 2TB","sizeBytes":2000398934016,"media":"SSD","health":"Healthy"},
      "volumes":{"letter":"C:","sizeBytes":1999000000000,"freeBytes":1500000000000},
      "board":{"maker":"ASUSTeK COMPUTER INC.","product":"ROG STRIX B650E-F","bios":"1813"},
      "system":{"maker":"ASUS","model":"System Product Name"},
      "problemDevices":{"name":"Controlador de red","class":"Net","code":28}}"#;

    #[test]
    fn parses_single_objects_as_lists() {
        let inv = parse(serde_json::from_str(SAMPLE).unwrap()).unwrap();
        assert_eq!(inv.computer, "JOSE-PC");
        assert_eq!(inv.gpus.len(), 1);
        assert_eq!(inv.gpus[0].vendor, "nvidia");
        assert_eq!(inv.cpu.vendor, "amd");
        assert_eq!(inv.memory_modules.len(), 2);
        assert_eq!(inv.disks[0].media, "SSD");
        assert_eq!(inv.volumes[0].letter, "C:");
        assert_eq!(inv.problem_devices[0].code, 28);
    }

    #[test]
    fn hints_for_nvidia_amd_and_missing_drivers() {
        let inv = parse(serde_json::from_str(SAMPLE).unwrap()).unwrap();
        let h = driver_hints(&inv);
        let kinds: Vec<_> = h.iter().map(|x| (x.kind.as_str(), x.vendor.as_str())).collect();
        assert_eq!(kinds, [("gpu", "nvidia"), ("chipset", "amd"), ("missing", "")]);
        assert_eq!(h[0].app_id.as_deref(), Some("nvidia-app"));
    }

    #[test]
    fn vendors() {
        assert_eq!(gpu_vendor("AMD Radeon RX 7800 XT", ""), "amd");
        assert_eq!(gpu_vendor("Intel(R) UHD Graphics 770", "PCI\\VEN_8086&DEV_4680"), "intel");
        assert_eq!(gpu_vendor("Something", "PCI\\VEN_10DE&DEV_1"), "nvidia");
        assert_eq!(gpu_vendor("Parsec Virtual Display", ""), "other");
    }

    #[test]
    fn empty_lists_and_virtual_adapters() {
        let v = serde_json::json!({"computer":"X","gpus":[{"name":"Microsoft Remote Display Adapter","pnp":""},{"name":"Microsoft Basic Display Adapter","pnp":""}],"problemDevices":null});
        let inv = parse(v).unwrap();
        assert!(inv.gpus.is_empty());
        assert!(inv.problem_devices.is_empty());
        assert!(driver_hints(&inv).is_empty());
    }
}
