//! The volume of each app, and which device sound comes out of. Only the worker in `sys` calls the functions here that
//! change something, as sound drivers can take their time.
use crate::{apps, sys::output};
use std::{collections::BTreeMap, sync::Mutex};
use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
    Foundation::S_OK,
    Media::Audio::*,
    System::Com::*,
};
use windows::core::*;

/// An app that has played something. All of its processes count as one.
#[derive(Clone, PartialEq)]
pub struct Voice {
    /// Its file, or nothing for the sounds of Windows itself.
    pub key: String,
    pub name: String,
    pub level: f32,
    pub muted: bool,
}

#[derive(Clone, Default)]
pub struct Mixer {
    pub voices: Vec<Voice>,
    /// Id and name.
    pub outputs: Vec<(String, String)>,
    /// Id of the one in use.
    pub output: String,
}

static NOW: Mutex<Option<Mixer>> = Mutex::new(None);

pub fn now() -> Mixer {
    NOW.lock().unwrap().clone().unwrap_or_default()
}

/// Shows this volume for an app before the device has it.
pub fn shows(key: &str, level: f32) {
    if let Some(v) = NOW.lock().unwrap().iter_mut().flat_map(|m| &mut m.voices).find(|v| v.key == key) {
        (v.level, v.muted) = (level, false);
    }
}

pub fn read() {
    let m = Mixer {
        voices: voices().unwrap_or_default(),
        outputs: outputs().unwrap_or_default(),
        output: output().and_then(|d| id(&d)).unwrap_or_default(),
    };
    *NOW.lock().unwrap() = Some(m);
}

fn id(d: &IMMDevice) -> Result<String> {
    unsafe { d.GetId().map(apps::take_string) }
}

fn outputs() -> Result<Vec<(String, String)>> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let one = |i| {
            let d = all.Item(i)?;
            let name = d.OpenPropertyStore(STGM_READ)?.GetValue(&PKEY_Device_FriendlyName)?.to_string();
            Ok::<_, Error>((id(&d)?, name))
        };
        Ok((0..all.GetCount()?).filter_map(|i| one(i).ok()).collect())
    }
}

/// Calls `f` for every app that has played something, with its key.
fn each(mut f: impl FnMut(String, &ISimpleAudioVolume)) -> Result<()> {
    unsafe {
        let all = output()?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        for i in 0..all.GetCount()? {
            // One that ends right now says nothing about the others.
            let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            let (Ok(state), Ok(volume)) = (s.GetState(), s.cast()) else { continue };
            if state == AudioSessionStateExpired {
                continue;
            }
            let system = s.IsSystemSoundsSession() == S_OK;
            let file = if system { None } else { apps::process_file(s.GetProcessId().unwrap_or(0)) };
            if system || file.is_some() {
                f(file.unwrap_or_default(), &volume);
            }
        }
    }
    Ok(())
}

fn voices() -> Result<Vec<Voice>> {
    let mut all = BTreeMap::new();
    each(|key, v| unsafe {
        let level = v.GetMasterVolume().unwrap_or(1.);
        let muted = v.GetMute().is_ok_and(|m| m.as_bool());
        all.entry(key).or_insert((level, muted));
    })?;
    let name = |key: &str| if key.is_empty() { "System sounds".into() } else { apps::name_of(key) };
    Ok(all.into_iter().map(|(key, (level, muted))| Voice { name: name(&key), key, level, muted }).collect())
}

/// Sets the volume of an app, or toggles its mute.
pub fn set(key: &str, level: Option<f32>) {
    let mut mute = None;
    _ = each(|k, v| unsafe {
        if k != key {
            return;
        }
        // Several processes of one app do the same, even if they were not in step before.
        let on = *mute.get_or_insert_with(|| level.is_none() && !v.GetMute().is_ok_and(|m| m.as_bool()));
        _ = v.SetMute(on, std::ptr::null());
        if let Some(l) = level {
            _ = v.SetMasterVolume(l, std::ptr::null());
        }
    });
}

/// Not documented, but the same since Windows 7 and what every program that switches devices uses.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn _1(&self) -> HRESULT;
    fn _2(&self) -> HRESULT;
    fn _3(&self) -> HRESULT;
    fn _4(&self) -> HRESULT;
    fn _5(&self) -> HRESULT;
    fn _6(&self) -> HRESULT;
    fn _7(&self) -> HRESULT;
    fn _8(&self) -> HRESULT;
    fn _9(&self) -> HRESULT;
    fn _10(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

pub fn set_output(id: &str) {
    const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    let id = HSTRING::from(id);
    unsafe {
        let Ok(p) = CoCreateInstance::<_, IPolicyConfig>(&POLICY, None, CLSCTX_ALL) else { return };
        for role in [eConsole, eMultimedia, eCommunications] {
            _ = p.set_default_endpoint(PCWSTR(id.as_ptr()), role);
        }
    }
}
