//! 只枚举渲染会话。共享进程会话、读不到进程名的会话一律跳过。
use super::{duck::Volume, output::take_string};
use windows::{
    core::{Interface, Result, PWSTR},
    Win32::{
        Foundation::*,
        Media::Audio::*,
        System::{Com::*, Threading::*},
    },
};

#[derive(Clone)]
pub(crate) struct GameSession {
    ctrl: IAudioSessionControl2,
    id: String,
    volume: ISimpleAudioVolume,
}
impl Volume for GameSession {
    fn active(&self) -> bool {
        unsafe {
            self.ctrl
                .GetState()
                .is_ok_and(|s| s == AudioSessionStateActive)
        }
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn read(&self) -> Option<f32> {
        unsafe { self.volume.GetMasterVolume().ok() }
    }
    fn write(&self, v: f32) -> bool {
        unsafe { self.volume.SetMasterVolume(v, std::ptr::null()).is_ok() }
    }
}

unsafe fn game_session(ctrl: IAudioSessionControl, recovery: Option<&str>) -> Result<GameSession> {
    let ctrl: IAudioSessionControl2 = ctrl.cast()?;
    if recovery.is_none() && ctrl.GetState()? != AudioSessionStateActive {
        return Err(E_FAIL.into());
    }
    let mut pid = 0;
    // GetProcessId 的非零成功码表示多个进程共享，必须保留原 HRESULT。
    if (ctrl.vtable().GetProcessId)(ctrl.as_raw(), &mut pid) != S_OK || pid == 0 {
        return Err(E_FAIL.into());
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?;
    let mut buf = [0u16; 32768];
    let mut n = buf.len() as u32;
    let query =
        QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
    let _ = CloseHandle(process);
    query?;
    let path = String::from_utf16_lossy(&buf[..n as usize]);
    if !path
        .rsplit('\\')
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("cs2.exe"))
    {
        return Err(E_FAIL.into());
    }
    // 同一程序/端点重启后实例 ID 会变，持久化音量跟随会话标识。
    let id = take_string(ctrl.GetSessionIdentifier()?)?;
    if id.is_empty() || recovery.is_some_and(|r| r != id) {
        return Err(E_FAIL.into());
    }
    Ok(GameSession {
        id,
        volume: ctrl.cast()?,
        ctrl,
    })
}

pub(crate) fn find(recovery: Option<&str>) -> Option<GameSession> {
    unsafe {
        let en: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let list = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        for i in 0..list.GetCount().ok()? {
            let Ok(sessions) = list
                .Item(i)
                .and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                .and_then(|m| m.GetSessionEnumerator())
            else {
                continue;
            };
            for j in 0..sessions.GetCount().unwrap_or(0) {
                if let Ok(v) = sessions
                    .GetSession(j)
                    .and_then(|c| game_session(c, recovery))
                {
                    return Some(v);
                }
            }
        }
        None
    }
}
