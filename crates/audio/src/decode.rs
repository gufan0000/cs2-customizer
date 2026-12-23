use std::{fs::File, io, path::Path};
use symphonia::{
    core::{
        audio::SampleBuffer, codecs::CODEC_TYPE_MP3, errors::Error, formats::FormatOptions,
        io::MediaSourceStream, probe::Hint,
    },
    default::{get_codecs, get_probe},
};

pub(super) fn read(path: &Path) -> io::Result<(Vec<[f32; 2]>, u32)> {
    if !path.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let file = File::open(path)?;
    // 损坏的第三方素材即使触发解码库内部断言，也不应中断素材加载线程。
    std::panic::catch_unwind(|| decode(file))
        .unwrap_or_else(|_| Err(io::ErrorKind::InvalidData.into()))
}

fn invalid(e: Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}
fn decode(file: File) -> io::Result<(Vec<[f32; 2]>, u32)> {
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    // 旧素材经常只改了后缀。让探测器按内容识别容器并跳过前置 ID3。
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut reader = get_probe()
        .format(&Hint::new(), stream, &options, &Default::default())
        .map_err(invalid)?
        .format;
    let (id, mp3, mut decoder) = reader
        .tracks()
        .iter()
        .find_map(|track| {
            let p = &track.codec_params;
            get_codecs()
                .make(p, &Default::default())
                .ok()
                .map(|d| (track.id, p.codec == CODEC_TYPE_MP3, d))
        })
        .ok_or(io::ErrorKind::InvalidData)?;
    let mut frames = Vec::new();
    let mut rate = 0;
    let mut buffer = None::<SampleBuffer<f32>>;
    let mut bad = 0;
    loop {
        let packet = match reader.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(Error::DecodeError(_)) if mp3 && bad < 64 => {
                bad += 1;
                continue;
            }
            Err(e) => return Err(invalid(e)),
        };
        if packet.track_id() != id {
            continue;
        }
        // MP3 解码器已按 packet 的 trim_start / trim_end 裁掉编码延迟和尾部填充。
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(Error::DecodeError(_) | Error::IoError(_)) if mp3 && bad < 64 => {
                bad += 1;
                continue;
            }
            Err(e) => return Err(invalid(e)),
        };
        bad = 0;
        let spec = *decoded.spec();
        let ch = spec.channels.count();
        if !(1000..=384000).contains(&spec.rate)
            || !(1..=32).contains(&ch)
            || (rate != 0 && rate != spec.rate)
            || frames.len() + decoded.frames() > spec.rate as usize * 180
        {
            return Err(io::ErrorKind::InvalidData.into());
        }
        rate = spec.rate;
        if decoded.frames() == 0 {
            continue;
        }
        if buffer
            .as_ref()
            .is_none_or(|b| b.capacity() < decoded.frames() * ch)
        {
            buffer = Some(SampleBuffer::new(decoded.frames() as u64, spec));
        }
        let pcm = buffer.as_mut().unwrap();
        pcm.copy_interleaved_ref(decoded);
        for f in pcm.samples().chunks_exact(ch) {
            let a = f[0];
            let b = if ch == 1 { a } else { f[1] };
            if !a.is_finite() || !b.is_finite() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            frames.push([a.clamp(-1., 1.), b.clamp(-1., 1.)]);
        }
    }
    if frames.is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok((frames, rate))
}

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
