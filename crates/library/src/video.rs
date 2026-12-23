use super::*;
use windows::{
    core::HSTRING,
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{StructuredStorage::*, *},
    },
};

const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const SECOND: u64 = 10_000_000;
fn session<T: Send>(work: impl FnOnce() -> io::Result<T> + Send) -> io::Result<T> {
    // 调用线程可能已经初始化了另一种 COM 单元。
    std::thread::scope(|s| {
        s.spawn(move || unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            let result = MFStartup(MF_VERSION, MFSTARTUP_LITE)
                .map_err(io::Error::from)
                .and_then(|_| {
                    let r = work();
                    let _ = MFShutdown();
                    r
                });
            CoUninitialize();
            result
        })
        .join()
        .map_err(|_| invalid())?
    })
}
pub(super) fn convert(p: &Path) -> io::Result<Output> {
    with_key(p, true)
}
pub(super) fn with_key(p: &Path, auto: bool) -> io::Result<Output> {
    session(|| unsafe { decode_video(p, auto) }).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "视频损坏、尺寸过大或系统无法解码",
        )
    })
}

fn near(a: &image::Rgba<u8>, b: &image::Rgba<u8>, t: u8) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) <= t)
}
fn background(f: &RgbaImage) -> Option<image::Rgba<u8>> {
    let c = f[(0, 0)];
    let (x, y) = (f.width() - 1, f.height() - 1);
    [(x, 0), (0, y), (x, y)]
        .iter()
        .all(|&p| near(&c, &f[p], 8))
        .then_some(c)
}

unsafe fn pixels(
    sample: &IMFSample,
    w: u32,
    h: u32,
    stride: i32,
    alpha: bool,
) -> io::Result<RgbaImage> {
    let pitch = stride.unsigned_abs();
    let len = u64::from(pitch) * u64::from(h);
    if pitch < w * 4 || len > 64 * 1024 * 1024 || sample.GetTotalLength()? as u64 > 64 * 1024 * 1024
    {
        return Err(invalid());
    }
    let buf = sample.ConvertToContiguousBuffer()?;
    let mut data = std::ptr::null_mut();
    let mut size = 0;
    let mut img = RgbaImage::new(w, h);
    buf.Lock(&mut data, None, Some(&mut size))?;
    if data.is_null() || u64::from(size) < len {
        buf.Unlock()?;
        return Err(invalid());
    }
    let bytes = std::slice::from_raw_parts(data, len as usize);
    for (y, row) in img.rows_mut().enumerate() {
        let src = if stride < 0 { h as usize - 1 - y } else { y };
        for (dst, p) in row.zip(bytes[src * pitch as usize..].chunks_exact(4)) {
            *dst = image::Rgba([p[2], p[1], p[0], if alpha { p[3] } else { 255 }])
        }
    }
    buf.Unlock()?;
    Ok(img)
}

unsafe fn decode_video(p: &Path, auto: bool) -> io::Result<Output> {
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 1)?;
    let attrs = attrs.ok_or_else(invalid)?;
    attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(std::path::absolute(p)?.as_path()), &attrs)?;
    r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    r.SetStreamSelection(STREAM, true)?;
    let native = r.GetNativeMediaType(STREAM, 0)?;
    let size = native.GetUINT64(&MF_MT_FRAME_SIZE)?;
    let (w, h) = ((size >> 32) as u32, size as u32);
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > 16 * 1024 * 1024 {
        return Err(invalid());
    }
    let rate = native.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0);
    let fps =
        (((rate >> 32) as f64 / (rate as u32).max(1) as f64).round_ties_even() as u32).min(30);
    let fps = if fps == 0 { 30 } else { fps };
    let mut duration =
        r.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?;
    let ticks = PropVariantToUInt64(&duration);
    PropVariantClear(&mut duration)?;
    let ticks = ticks?;
    if ticks == 0 {
        return Err(invalid());
    }
    let count = ((ticks.min(10 * SECOND) * fps as u64 + 10) / SECOND).max(1) as u32;
    let mut meta = Sheet::fit(w, h, count)?;
    meta.fps = fps;
    let (tw, th) = (meta.frame_width, meta.frame_height);
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_ARGB32)?;
    let alpha = r.SetCurrentMediaType(STREAM, None, &t).is_ok();
    if !alpha {
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        r.SetCurrentMediaType(STREAM, None, &t)?;
    }
    let mut current = r.GetCurrentMediaType(STREAM)?;
    // 解码器常把画面补到 16 的倍数，1080 行会变成 1088 行，多出来的裁掉
    let layout = |t: &IMFMediaType| -> io::Result<(u32, u32, i32)> {
        let full = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (fw, fh) = ((full >> 32) as u32, full as u32);
        if fw < w || fh < h || fw - w > 64 || fh - h > 64 {
            return Err(invalid());
        }
        let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|v| v as i32);
        Ok((fw, fh, stride.unwrap_or(-(fw as i32) * 4)))
    };
    let (mut fw, mut fh, mut stride) = layout(&current)?;
    let mut sheet = RgbaImage::new(tw * meta.cols, th * meta.rows);
    let mut n = 0;
    let mut key = None;
    // 采样时刻落在同一帧内时复用缩放结果。限制无时间进展的坏流。
    for _ in 0..4096 {
        let (mut sample, mut flags, mut time) = (None, 0, 0);
        r.ReadSample(
            STREAM,
            0,
            None,
            Some(&mut flags),
            Some(&mut time),
            Some(&mut sample),
        )?;
        if flags & (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_NATIVEMEDIATYPECHANGED.0) as u32
            != 0
        {
            return Err(invalid());
        }
        // 解出第一帧时才知道实际补了几行
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            current = r.GetCurrentMediaType(STREAM)?;
            (fw, fh, stride) = layout(&current)?;
        }
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
        let Some(sample) = sample else { continue };
        let end = time
            .saturating_add(sample.GetSampleDuration().unwrap_or(1).max(1))
            .max(0) as u64;
        let wanted = |i: u32| i < count && i as u64 * SECOND / (fps as u64) < end;
        if !wanted(n) {
            continue;
        }
        let mut frame = pixels(&sample, fw, fh, stride, alpha)?;
        if (fw, fh) != (w, h) {
            frame = imageops::crop_imm(&frame, 0, 0, w, h).to_image()
        }
        if (tw, th) != (w, h) {
            frame = imageops::resize(&frame, tw, th, imageops::FilterType::Triangle)
        }
        if auto && n == 0 && !alpha {
            key = background(&frame)
        }
        if let Some(c) = key {
            for px in frame.pixels_mut() {
                if near(px, &c, 24) {
                    px[3] = 0
                }
            }
        }
        while wanted(n) {
            imageops::replace(
                &mut sheet,
                &frame,
                ((n % meta.cols) * tw).into(),
                ((n / meta.cols) * th).into(),
            );
            n += 1;
        }
        if n == count {
            break;
        }
    }
    if n == 0 {
        return Err(invalid());
    }
    meta.frames = n;
    Ok(Output {
        meta,
        pixels: sheet,
        reduced: n < count || ticks > 10 * SECOND || (w, h) != (tw, th),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe fn make(p: &Path) -> io::Result<()> {
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(p), None, None)?;
        let ty = |sub| -> windows::core::Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, sub)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, 128 << 32 | 96)?;
            t.SetUINT64(&MF_MT_FRAME_RATE, 10 << 32 | 1)?;
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
            t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            Ok(t)
        };
        let codec = if has(p, &["wmv"]) {
            MFVideoFormat_WMV3
        } else {
            MFVideoFormat_H264
        };
        let out = ty(&codec)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, 400000)?;
        let index = writer.AddStream(&out)?;
        writer.SetInputMediaType(index, &ty(&MFVideoFormat_RGB32)?, None)?;
        writer.BeginWriting()?;
        for i in 0..5 {
            let buf = MFCreateMemoryBuffer(128 * 96 * 4)?;
            let mut ptr = std::ptr::null_mut();
            buf.Lock(&mut ptr, None, None)?;
            let bytes = std::slice::from_raw_parts_mut(ptr, 128 * 96 * 4);
            bytes.fill(0);
            for y in 32..64 {
                bytes[(128 * y + 32) * 4..(128 * y + 96) * 4].fill(255)
            }
            buf.Unlock()?;
            buf.SetCurrentLength(128 * 96 * 4)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&buf)?;
            s.SetSampleTime(i * 1_000_000)?;
            s.SetSampleDuration(1_000_000)?;
            writer.WriteSample(index, &s)?;
        }
        writer.Finalize()?;
        Ok(())
    }
    #[test]
    fn video_import() {
        let dir = std::env::temp_dir().join(format!("fp-video-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let p = dir.join("clip.mp4");
        fs::write(&p, b"invalid").unwrap();
        assert!(!import(&dir, std::slice::from_ref(&p)).skipped.is_empty());
        fs::remove_file(&p).unwrap();
        if let Err(e) = session(|| unsafe { make(&p) }) {
            eprintln!("skip sink writer: {e:?}");
            fs::remove_dir_all(dir).unwrap();
            return;
        }
        for ext in ["m4v", "wmv"] {
            let clip = dir.join(format!("test.{ext}"));
            if ext == "m4v" {
                fs::copy(&p, &clip).unwrap();
            } else if let Err(e) = session(|| unsafe { make(&clip) }) {
                eprintln!("skip {ext} encoder: {e:?}");
                continue;
            }
            assert!(has(&clip, VIDEO));
            let act = model::IconAct::Put {
                path: clip.display().to_string(),
                cut: model::IconCut::default(),
            };
            let slot = model::IconSlot {
                level: 1,
                headshot: false,
            };
            if let Err(e) = edit_icon(&dir, std::slice::from_ref(&dir), ext, slot, &act) {
                if convert(&clip).is_err() {
                    eprintln!("skip {ext} decoder: {e:?}");
                    continue;
                }
                panic!("{ext}: {e:?}");
            }
            let info = icon_info(std::slice::from_ref(&dir), ext);
            assert!(info[0].frames > 1);
            eprintln!("{ext}: {info:?}");
        }
        let report = import(&dir, &[p]);
        let path = dir.join("kill_icons/clip/5");
        let meta = fs::read(path.with_extension("json"));
        let img = image::open(path.with_extension("png"));
        fs::remove_dir_all(dir).unwrap();
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        let meta: Input = serde_json::from_slice(&meta.unwrap()).unwrap();
        assert_eq!((meta.frames, meta.fps), (5, Some(10.)));
        let img = img.unwrap().into_rgba8();
        assert_eq!(img[(0, 0)][3], 0);
        assert_eq!(img[(64, 48)][3], 255);
    }
}
