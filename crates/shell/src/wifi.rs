//! The networks around, and joining one that Windows already knows.

use crate::win::{from_wide, wide};
use windows::{
    core::{GUID, PCWSTR},
    Win32::{Foundation::*, NetworkManagement::WiFi::*},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Network {
    pub name: String,
    /// What Windows saved it under, with its password.
    pub profile: Option<String>,
    /// 1 to 4.
    pub bars: u8,
    pub locked: bool,
    pub joined: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Networks(Vec<Network>),
    /// Windows 11 counts the names of networks as location.
    NeedsLocation,
    /// No Wi-Fi, or it is switched off.
    Nothing,
}

/// A connection to the Wi-Fi service that closes itself.
struct Service(HANDLE, GUID);

impl Service {
    fn open() -> Option<Self> {
        unsafe {
            let (mut version, mut h) = (0, HANDLE::default());
            if WlanOpenHandle(2, None, &mut version, &mut h) != 0 {
                return None;
            }
            let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
            if WlanEnumInterfaces(h, None, &mut list) != 0 || list.is_null() {
                WlanCloseHandle(h, None);
                return None;
            }
            let id = ((*list).dwNumberOfItems > 0).then(|| (*list).InterfaceInfo[0].InterfaceGuid);
            WlanFreeMemory(list.cast());
            if id.is_none() {
                WlanCloseHandle(h, None);
            }
            Some(Self(h, id?))
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.0, None);
        }
    }
}

/// Ask the adapter to look around. Takes it a few seconds.
pub fn scan() {
    if let Some(s) = Service::open() {
        unsafe {
            WlanScan(s.0, &s.1, None, None, None);
        }
    }
}

pub fn list() -> Found {
    let Some(s) = Service::open() else { return Found::Nothing };
    let mut found: Vec<Network> = Vec::new();
    unsafe {
        let mut list: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        match WlanGetAvailableNetworkList(s.0, &s.1, 0, None, &mut list) {
            0 if !list.is_null() => {}
            e if e == ERROR_ACCESS_DENIED.0 => return Found::NeedsLocation,
            _ => return Found::Nothing,
        }
        let n = (*list).dwNumberOfItems as usize;
        let first = (&raw const (*list).Network).cast::<WLAN_AVAILABLE_NETWORK>();
        for i in 0..n {
            let w = &*first.add(i);
            let len = (w.dot11Ssid.uSSIDLength as usize).min(32);
            let name = String::from_utf8_lossy(&w.dot11Ssid.ucSSID[..len]).trim().to_string();
            if name.is_empty() {
                continue;
            }
            let profile = from_wide(&w.strProfileName);
            let new = Network {
                name,
                profile: (!profile.is_empty()).then_some(profile),
                bars: (w.wlanSignalQuality.min(100) / 26 + 1) as u8,
                locked: w.bSecurityEnabled.as_bool(),
                joined: w.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
            };
            // Known networks are listed twice: with and without their profile.
            match found.iter_mut().find(|o| o.name == new.name) {
                Some(old) => {
                    old.bars = old.bars.max(new.bars);
                    old.joined |= new.joined;
                    old.profile = old.profile.take().or(new.profile);
                }
                None => found.push(new),
            }
        }
        WlanFreeMemory(list.cast());
    }
    found.sort_by_key(|n| (!n.joined, n.profile.is_none(), std::cmp::Reverse(n.bars), n.name.to_lowercase()));
    found.truncate(12);
    Found::Networks(found)
}

pub fn join(profile: &str) {
    let Some(s) = Service::open() else { return };
    let name = wide(profile);
    let how = WLAN_CONNECTION_PARAMETERS {
        wlanConnectionMode: wlan_connection_mode_profile,
        strProfile: PCWSTR(name.as_ptr()),
        dot11BssType: dot11_BSS_type_any,
        ..Default::default()
    };
    unsafe {
        WlanConnect(s.0, &s.1, &how, None);
    }
}
