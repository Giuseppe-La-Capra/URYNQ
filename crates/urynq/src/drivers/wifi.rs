//! Connecting a USB WiFi device to a network, as PYNQ's `pynq.lib.wifi`.
//!
//! This writes an ifupdown file to `/etc/network/interfaces.d` and uses `wpa_passphrase`, `ip` and
//! `ifup`, like PYNQ. It needs root. PYNQ builds shell commands from the SSID and passphrase; here the
//! programs get them as arguments, without a shell.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{Error, Result};

const INTERFACES: &str = "/etc/network/interfaces.d";

/// A wireless network device.
#[derive(Clone, Debug)]
pub struct Wifi {
    /// The name of the device, such as `wlan0`.
    pub wifi_port: String,
}

impl Wifi {
    /// Finds the device `interface`, or else the first whose name starts with `wl`.
    pub fn new(interface: &str) -> Result<Self> {
        Self::find_in(Path::new("/sys/class/net"), interface)
    }

    fn find_in(net: &Path, interface: &str) -> Result<Self> {
        let entries = fs::read_dir(net).map_err(|source| Error::File { path: net.to_owned(), source })?;
        let mut names: Vec<String> = entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
        names.sort();
        let port = if names.iter().any(|n| n == interface) {
            Some(interface.to_owned())
        } else {
            names.into_iter().find(|n| n.starts_with("wl"))
        };
        let wifi_port = port.ok_or_else(|| Error::NotFound {
            kind: "WiFi device; re-attach the device or check compatibility. Looked for",
            name: interface.to_owned(),
        })?;
        Ok(Self { wifi_port })
    }

    /// Writes the network file for `ssid`, with a WPA passphrase or none for an open network:
    /// PYNQ's `gen_network_file`. With `auto`, the device connects at boot.
    pub fn gen_network_file(&self, ssid: &str, password: &str, auto: bool) -> Result<()> {
        let psk = if password.is_empty() { None } else { Some(wpa_psk(ssid, password)?) };
        run("ip", &["link", "set", &self.wifi_port, "up"])?;
        let text = network_file(&self.wifi_port, ssid, psk.as_deref(), auto);
        let path = self.file();
        fs::write(&path, text).map_err(|source| Error::Write { path, source })
    }

    /// Connects to `ssid`. If a connection exists already, nothing happens unless `force` is set, as
    /// in PYNQ, which warns; this returns `false` then.
    pub fn connect(&self, ssid: &str, password: &str, auto: bool, force: bool) -> Result<bool> {
        let connected = self.file().exists() && self.has_address()?;
        if connected && !force {
            log::warn!("a connection is already established; set `force` to make a new one");
            return Ok(false);
        }
        run("ip", &["link", "set", &self.wifi_port, "down"])?;
        self.gen_network_file(ssid, password, auto)?;
        // PYNQ ignores whether this succeeds.
        let _ = Command::new("ifup").args(["--force", &self.wifi_port]).output();
        Ok(true)
    }

    /// Ends the connection and removes the network files of all WiFi devices: PYNQ's `reset`.
    pub fn reset(&self) -> Result<()> {
        let _ = Command::new("killall").args(["-9", "wpa_supplicant"]).output();
        run("ip", &["link", "set", &self.wifi_port, "down"])?;
        if let Ok(entries) = fs::read_dir(INTERFACES) {
            for path in entries.filter_map(|e| e.ok()).map(|e| e.path()) {
                if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("wl")) {
                    let _ = fs::remove_file(&path).or_else(|_| fs::remove_dir_all(&path));
                }
            }
        }
        Ok(())
    }

    fn file(&self) -> PathBuf {
        Path::new(INTERFACES).join(&self.wifi_port)
    }

    /// Whether the device has an address: PYNQ's `ifconfig ... | grep inet`.
    fn has_address(&self) -> Result<bool> {
        let output = Command::new("ip")
            .args(["addr", "show", &self.wifi_port])
            .output()
            .map_err(|source| Error::File { path: "ip".into(), source })?;
        Ok(String::from_utf8_lossy(&output.stdout).contains("inet"))
    }
}

fn run(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .map_err(|source| Error::File { path: program.into(), source })?;
    if !status.success() {
        return Err(Error::Unsupported(format!("{program} {} failed: {status}", args.join(" "))));
    }
    Ok(())
}

/// The key that `wpa_passphrase` derives: its `psk=` line.
fn wpa_psk(ssid: &str, password: &str) -> Result<String> {
    let output = Command::new("wpa_passphrase")
        .args([ssid, password])
        .output()
        .map_err(|source| Error::File { path: "wpa_passphrase".into(), source })?;
    Ok(psk_line(&String::from_utf8_lossy(&output.stdout)))
}

fn psk_line(text: &str) -> String {
    let line = text.split('\n').rfind(|l| l.contains("\tpsk=")).unwrap_or_default();
    line.split('=').nth(1).unwrap_or_default().to_owned()
}

/// The file PYNQ writes, byte for byte.
fn network_file(port: &str, ssid: &str, psk: Option<&str>, auto: bool) -> String {
    let mut text = String::new();
    if auto {
        text += &format!("auto {port}\nallow-hotplug {port}\n");
    }
    text += &format!("iface {port} inet dhcp\n wpa-ssid {ssid}\n");
    match psk {
        Some(psk) => text += &format!(" wpa-psk {psk}\n\n"),
        None => text += " wpa-key-mgmt NONE\n\n",
    }
    text + " wpa-scan-ssid 1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_and_key() {
        let file = network_file("wlan0", "lab", Some("abc"), true);
        assert_eq!(
            file,
            "auto wlan0\nallow-hotplug wlan0\niface wlan0 inet dhcp\n wpa-ssid lab\n wpa-psk abc\n\n wpa-scan-ssid 1"
        );
        assert!(network_file("wlan0", "open", None, false).contains(" wpa-key-mgmt NONE\n\n"));
        let out = "network={\n\tssid=\"lab\"\n\t#psk=\"secret\"\n\tpsk=4b2a\n}\n";
        assert_eq!(psk_line(out), "4b2a");

        let net = std::env::temp_dir().join(format!("urynq-{}-net", std::process::id()));
        fs::create_dir_all(net.join("wlp1s0")).unwrap();
        fs::create_dir_all(net.join("eth0")).unwrap();
        assert_eq!(Wifi::find_in(&net, "wlan0").unwrap().wifi_port, "wlp1s0");
        fs::remove_dir_all(&net).unwrap();
    }
}
