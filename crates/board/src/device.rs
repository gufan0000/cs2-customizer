use crate::{
    mix::{Bus, Output, Ring, Voice},
    Backend, Why, BUFFER_MS,
};
use audio::Stream;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::*},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
};
use windows::{
    core::{Result, GUID, HSTRING, PWSTR},
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::*,
        Media::Audio::*,
        System::{
            Com::{StructuredStorage::*, *},
            Threading::*,
        },
    },
};

const CABLE: &str = "CABLE Input";
struct Com;
impl Com {
    fn open() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
unsafe fn enumerator() -> Result<IMMDeviceEnumerator> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
}
unsafe fn string(p: PWSTR) -> Result<String> {
    let s = p.to_string();
    CoTaskMemFree(Some(p.0.cast()));
    Ok(s?)
}
unsafe fn name(d: &IMMDevice) -> Result<String> {
    let mut v = d
        .OpenPropertyStore(STGM_READ)?
        .GetValue(&PKEY_Device_FriendlyName)?;
    let s = PropVariantToStringAlloc(&v);
    let _ = PropVariantClear(&mut v);
    string(s?)
}
fn safe_mic(name: &str) -> bool {
    !name.to_ascii_lowercase().contains("cable output")
}
unsafe fn microphone(
    en: &IMMDeviceEnumerator,
    want: Option<&str>,
) -> Result<Option<(String, String)>> {
    if let Some(w) = want.filter(|s| !s.trim().is_empty()) {
        let list = en.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for i in 0..list.GetCount()? {
            let d = list.Item(i)?;
            if name(&d).is_ok_and(|n| n == w && safe_mic(&n)) {
                return Ok(Some((string(d.GetId()?)?, w.into())));
            }
        }
    }
    let Ok(d) = en.GetDefaultAudioEndpoint(eCapture, eConsole) else {
        return Ok(None);
    };
    let n = name(&d)?;
    if !safe_mic(&n) {
        return Ok(None);
    }
    Ok(Some((string(d.GetId()?)?, n)))
}

struct Event(HANDLE);
impl Drop for Event {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
struct Capture {
    id: String,
    quit: Arc<AtomicBool>,
    task: Option<JoinHandle<()>>,
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.quit.store(true, Release);
        if let Some(t) = self.task.take() {
            let _ = t.join();
        }
    }
}
impl Capture {
    fn start(id: String) -> std::io::Result<(Self, Arc<Ring>)> {
        let (tx, rx) = mpsc::sync_channel(1);
        let quit = Arc::new(AtomicBool::new(false));
        let (key, stop) = (id.clone(), quit.clone());
        let task = thread::Builder::new().spawn(move || unsafe {
            let _ = record(key, stop, tx);
        })?;
        let capture = Self {
            id,
            quit,
            task: Some(task),
        };
        let ring = rx.recv().map_err(std::io::Error::other)?;
        Ok((capture, ring))
    }
}
unsafe fn record(id: String, quit: Arc<AtomicBool>, tx: mpsc::SyncSender<Arc<Ring>>) -> Result<()> {
    let _com = Com::open()?;
    let dev = enumerator()?.GetDevice(&HSTRING::from(id))?;
    if !safe_mic(&name(&dev)?) {
        return Err(E_INVALIDARG.into());
    }
    let event = Event(CreateEventW(None, false, false, None)?);
    let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
    let fmt = client.GetMixFormat()?;
    let f = *fmt;
    let ch = f.nChannels as usize;
    let rate = f.nSamplesPerSec;
    let float = f.wFormatTag == 3
        || (f.wFormatTag == 65534
            && f.cbSize >= 22
            && std::ptr::addr_of!((*fmt.cast::<WAVEFORMATEXTENSIBLE>()).SubFormat)
                .read_unaligned()
                == GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71));
    let init = if float
        && ch > 0
        && rate > 0
        && f.wBitsPerSample == 32
        && f.nBlockAlign as usize == 4 * ch
    {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
            0,
            0,
            fmt,
            None,
        )
    } else {
        Err(E_INVALIDARG.into())
    };
    CoTaskMemFree(Some(fmt.cast()));
    init?;
    client.SetEventHandle(event.0)?;
    let input: IAudioCaptureClient = client.GetService()?;
    let ring = Ring::new(rate);
    client.Start()?;
    let _ = tx.send(ring.clone());
    while !quit.load(Acquire) {
        match WaitForSingleObject(event.0, 100) {
            WAIT_OBJECT_0 => (),
            WAIT_TIMEOUT => {
                client.GetCurrentPadding()?;
                continue;
            }
            _ => return Err(E_FAIL.into()),
        }
        while input.GetNextPacketSize()? > 0 {
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
            input.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                ring.push(std::iter::repeat_n(0., frames as usize));
            } else {
                // 只在归还 WASAPI 缓冲前读，格式和步长已在打开时核过。
                let samples = std::slice::from_raw_parts(data.cast::<f32>(), frames as usize * ch);
                ring.push(
                    samples
                        .chunks_exact(ch)
                        .map(|s| s.iter().sum::<f32>() / ch as f32),
                );
            }
            input.ReleaseBuffer(frames)?;
        }
    }
    client.Stop()
}

#[derive(Default)]
pub(crate) struct Devices {
    capture: Option<Capture>,
    cable: Option<Stream>,
    local: Option<Stream>,
}
impl Backend for Devices {
    fn probe(&mut self, want: Option<&str>, bus: &Bus) -> ResultState {
        if !audio::outputs().is_ok_and(|names| names.iter().any(|n| n.contains(CABLE))) {
            return Ok(None);
        }
        if self.cable.is_none() {
            let stream = Stream::start(Some(CABLE.into()), BUFFER_MS, Output(bus.clone()))
                .map_err(|_| Why::Output)?;
            self.cable = Some(stream);
        }
        let _com = Com::open().map_err(|_| Why::Microphone)?;
        let selected = unsafe { enumerator().and_then(|en| microphone(&en, want)) };
        let changed = self.capture.as_ref().is_none_or(|c| {
            c.task.as_ref().is_none_or(JoinHandle::is_finished)
                || selected
                    .as_ref()
                    .ok()
                    .and_then(Option::as_ref)
                    .is_none_or(|(id, _)| *id != c.id)
        });
        if changed {
            // 换设备期间保留读端，避免输出线程恰在新麦接上时进入休眠。
            self.capture = None;
            let next = match &selected {
                Ok(Some((id, _))) => Capture::start(id.clone()).ok(),
                _ => None,
            };
            bus.lock().unwrap().set_mic(next.map(|(c, ring)| {
                self.capture = Some(c);
                ring
            }));
            if self.capture.is_some() {
                self.wake()
            } else if matches!(selected, Ok(Some(_))) {
                return Err(Why::Microphone);
            }
        }
        Ok(Some(selected.map_err(|_| Why::Microphone)?.map(|(_, n)| n)))
    }
    fn ready(&self) -> bool {
        self.cable.as_ref().is_some_and(Stream::ready)
    }
    fn wake(&self) {
        if let Some(s) = &self.cable {
            s.wake()
        }
    }
    fn monitor(&mut self, local: &Bus, voice: Voice) -> bool {
        // 默认输出本身是虚拟线时，监听会把同一段声音再送一遍。
        let Ok(_com) = Com::open() else { return false };
        let default = unsafe {
            enumerator().and_then(|en| name(&en.GetDefaultAudioEndpoint(eRender, eConsole)?))
        };
        if !default.is_ok_and(|n| !n.contains(CABLE)) {
            return false;
        }
        if self.local.is_none() {
            self.local = Stream::start(None, 20, Output(local.clone())).ok()
        }
        if let Some(s) = &self.local {
            local.lock().unwrap().play(voice);
            s.wake();
            true
        } else {
            false
        }
    }
    fn close(&mut self, bus: &Bus) {
        bus.lock().unwrap().set_mic(None);
        *self = Self::default();
    }
}
type ResultState = std::result::Result<Option<Option<String>>, Why>;

#[cfg(test)]
#[test]
fn reject_loopback() {
    assert!(!safe_mic("2- CABLE Output (VB-Audio Virtual Cable)"));
    assert!(!safe_mic("cable OUTPUT"));
    assert!(safe_mic("USB Mic"));
}
