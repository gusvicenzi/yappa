//! Input device listing and selection.
//!
//! The learner can pick a mic in Settings (stored as a cpal `DeviceId`
//! string, e.g. `"coreaudio:<uid>"`). `None` means the system default.
//!
//! Bluetooth matters because opening a Bluetooth headset's mic (AirPods)
//! switches it from the high-quality playback profile to the headset
//! profile, and closing it switches back. Each switch is an audible glitch,
//! so hands-free mode keeps a Bluetooth mic open (see `capture::hold`).

use std::str::FromStr;

use cpal::traits::{DeviceTrait, HostTrait};
use serde::Serialize;

use crate::error::{AppError, AppResult, UserError};

/// One microphone, as shown in Settings.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputDevice {
    /// Stable id to store in settings (cpal `DeviceId` as a string).
    pub id: String,
    pub name: String,
    pub bluetooth: bool,
    /// The current system default input.
    pub is_default: bool,
}

/// All input devices the OS reports. Devices that fail to describe
/// themselves are skipped.
pub fn list_inputs() -> AppResult<Vec<InputDevice>> {
    let host = cpal::default_host();
    let default_id = host.default_input_device().and_then(|d| d.id().ok());
    let devices = host
        .input_devices()
        .map_err(|e| device_err(format!("could not list microphones: {e}")))?;
    Ok(devices
        .filter_map(|device| {
            let id = device.id().ok()?;
            let name = device.description().ok()?.name().to_string();
            Some(InputDevice {
                bluetooth: is_bluetooth(&device),
                is_default: default_id.as_ref() == Some(&id),
                id: id.to_string(),
                name,
            })
        })
        .collect())
}

/// The device to record from: the chosen one if it's still connected,
/// otherwise the system default.
pub fn resolve_input(chosen: Option<&str>) -> AppResult<cpal::Device> {
    let host = cpal::default_host();
    if let Some(chosen) = chosen {
        match cpal::DeviceId::from_str(chosen) {
            Ok(id) => match host.device_by_id(&id) {
                Some(device) => return Ok(device),
                None => tracing::debug!(%chosen, "chosen mic not connected, using the default"),
            },
            Err(e) => tracing::warn!(%chosen, error = %e, "bad mic id in settings"),
        }
    }
    host.default_input_device()
        .ok_or_else(|| UserError::MicrophoneNotFound.into())
}

/// Does `chosen` (a settings mic id, `None` = default) resolve to the
/// system default input? The echo-cancelling unit can only use that one.
pub fn is_default_input(chosen: Option<&str>) -> bool {
    let Some(chosen) = chosen else {
        return true;
    };
    let default = cpal::default_host()
        .default_input_device()
        .and_then(|d| d.id().ok());
    let resolved = resolve_input(Some(chosen)).ok().and_then(|d| d.id().ok());
    default.is_some() && default == resolved
}

/// Is this a Bluetooth device? Only known on macOS; `false` elsewhere.
pub fn is_bluetooth(device: &cpal::Device) -> bool {
    #[cfg(target_os = "macos")]
    {
        device
            .id()
            .ok()
            .is_some_and(|id| macos::is_bluetooth_uid(id.id()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = device;
        false
    }
}

/// Does sound come out of the computer's own speakers (MacBook speakers,
/// not headphones)? Then the built-in mic hears the tutor loudly, and
/// there's no echo cancellation, so its voice would pass for the learner's.
/// Only known on macOS; `false` elsewhere (and for external speakers, which
/// we can't tell from headphones).
pub fn output_is_built_in_speakers() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::default_output_is_built_in_speakers()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

fn device_err(message: impl Into<String>) -> AppError {
    AppError::Engine {
        engine: "microphone".into(),
        message: message.into(),
    }
}

#[cfg(target_os = "macos")]
mod macos {
    //! cpal's macOS backend doesn't fill in `InterfaceType`, so ask CoreAudio
    //! for the transport type directly.
    //!
    //! Rust note: calling C APIs is `unsafe` because the compiler can't check
    //! the pointers we hand over. Each call passes a pointer to a local of
    //! exactly the type and size CoreAudio documents for that property.

    use std::ffi::c_void;
    use std::ptr::NonNull;

    use objc2_core_audio::{
        AudioObjectGetPropertyData, AudioObjectID, AudioObjectPropertyAddress,
        AudioObjectPropertyScope, kAudioDevicePropertyDataSource,
        kAudioDevicePropertyTransportType, kAudioDeviceTransportTypeBluetooth,
        kAudioDeviceTransportTypeBluetoothLE, kAudioDeviceTransportTypeBuiltIn,
        kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyTranslateUIDToDevice,
        kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeGlobal,
        kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, kAudioObjectUnknown,
    };
    use objc2_core_foundation::CFString;

    /// `uid` is the CoreAudio device UID (what cpal's `DeviceId::id()` holds).
    pub fn is_bluetooth_uid(uid: &str) -> bool {
        let Some(device) = device_for_uid(uid) else {
            return false;
        };
        get_u32(device, kAudioDevicePropertyTransportType, GLOBAL).is_some_and(|t| {
            t == kAudioDeviceTransportTypeBluetooth || t == kAudioDeviceTransportTypeBluetoothLE
        })
    }

    const GLOBAL: AudioObjectPropertyScope = kAudioObjectPropertyScopeGlobal;
    /// Data source of the built-in output when headphones are plugged into
    /// the jack (four-char code 'hdpn'; the speakers are 'ispk').
    const HEADPHONES: u32 = u32::from_be_bytes(*b"hdpn");

    pub fn default_output_is_built_in_speakers() -> bool {
        let Some(device) = get_u32(
            kAudioObjectSystemObject as AudioObjectID,
            kAudioHardwarePropertyDefaultOutputDevice,
            GLOBAL,
        )
        .filter(|d| *d != kAudioObjectUnknown) else {
            return false;
        };
        let built_in = get_u32(device, kAudioDevicePropertyTransportType, GLOBAL)
            == Some(kAudioDeviceTransportTypeBuiltIn);
        // Built-in outputs without a data source (no jack) are speakers too.
        let source = get_u32(
            device,
            kAudioDevicePropertyDataSource,
            kAudioObjectPropertyScopeOutput,
        );
        built_in && source != Some(HEADPHONES)
    }

    fn address(selector: u32, scope: AudioObjectPropertyScope) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress {
            mSelector: selector,
            mScope: scope,
            mElement: kAudioObjectPropertyElementMain,
        }
    }

    fn device_for_uid(uid: &str) -> Option<AudioObjectID> {
        let cf_uid = CFString::from_str(uid);
        let uid_ref: *const CFString = &*cf_uid;
        let mut device: AudioObjectID = kAudioObjectUnknown;
        let mut size = size_of::<AudioObjectID>() as u32;
        let addr = address(kAudioHardwarePropertyTranslateUIDToDevice, GLOBAL);
        // SAFETY: the qualifier is a CFStringRef (kept alive by `cf_uid`) and
        // the output is one AudioObjectID, as documented for this property.
        let status = unsafe {
            AudioObjectGetPropertyData(
                kAudioObjectSystemObject as AudioObjectID,
                NonNull::from(&addr),
                size_of::<*const CFString>() as u32,
                (&raw const uid_ref).cast::<c_void>(),
                NonNull::from(&mut size),
                NonNull::from(&mut device).cast(),
            )
        };
        (status == 0 && device != kAudioObjectUnknown).then_some(device)
    }

    fn get_u32(
        object: AudioObjectID,
        selector: u32,
        scope: AudioObjectPropertyScope,
    ) -> Option<u32> {
        let mut value: u32 = 0;
        let mut size = size_of::<u32>() as u32;
        let addr = address(selector, scope);
        // SAFETY: the property is a UInt32 and `value` is one.
        let status = unsafe {
            AudioObjectGetPropertyData(
                object,
                NonNull::from(&addr),
                0,
                std::ptr::null(),
                NonNull::from(&mut size),
                NonNull::from(&mut value).cast(),
            )
        };
        (status == 0).then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lists the real mics: `cargo test live_list_inputs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_list_inputs() {
        for d in list_inputs().unwrap() {
            println!("{d:?}");
        }
    }

    /// `cargo test live_speakers -- --ignored --nocapture` (try with and
    /// without headphones).
    #[test]
    #[ignore]
    fn live_speakers() {
        println!("built-in speakers: {}", output_is_built_in_speakers());
    }

    #[test]
    fn unknown_mic_falls_back_without_panicking() {
        // No assertion on the result: CI machines may have no mic at all.
        let _ = resolve_input(Some("coreaudio:does-not-exist"));
        let _ = resolve_input(Some("not an id"));
    }
}
