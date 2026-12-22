use crate::Why;
use model::Song;
use std::{
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};
use symphonia::{
    core::{
        audio::SampleBuffer,
        codecs::{Decoder, CODEC_TYPE_MP3},
        errors::Error,
        formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
        io::MediaSourceStream,
        meta::{Metadata, StandardTagKey},
        probe::Hint,
        units::TimeBase,
    },
    default::{get_codecs, get_probe},
};

pub fn songs(paths: &[PathBuf]) -> Vec<Song> {
    let mut result = Vec::new();
    let mut visited = std::collections::HashSet::new();
    let mut todo: Vec<_> = paths.iter().rev().cloned().collect();
    while let Some(path) = todo.pop() {
        if path.is_dir() {
            // Windows 目录联接也可能指回祖先。
            if !path.canonicalize().is_ok_and(|p| visited.insert(p)) {
                continue;
            }
            if let Ok(entries) = fs::read_dir(path) {
                let mut more: Vec<_> = entries.flatten().map(|e| e.path()).collect();
                more.sort_unstable_by(|a, b| b.cmp(a));
                todo.extend(more);
            }
        } else if let Ok(Ok(track)) = std::panic::catch_unwind(|| Track::open(&path, 0)) {
            result.push(track.song);
        }
    }
    result
}

fn tags(song: &mut Song, mut metadata: Metadata<'_>) {
    if let Some(rev) = metadata.skip_to_latest() {
        for tag in rev.tags() {
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) => song.title = tag.value.to_string(),
                Some(StandardTagKey::Artist) => song.artist = tag.value.to_string(),
                _ => {}
            }
        }
    }
}

pub(super) struct Track {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    id: u32,
    mp3: bool,
    pub song: Song,
    pub rate: u32,
    pub total: u32,
    pub start: u32,
    pub frames: Vec<[f32; 2]>,
}

impl Track {
    pub fn open(path: &Path, ms: u32) -> Result<Self, Why> {
        if !path.is_file() {
            return Err(Why::Open);
        }
        let stream = MediaSourceStream::new(
            Box::new(File::open(path).map_err(|_| Why::Open)?),
            Default::default(),
        );
        let options = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let mut probe = get_probe()
            .format(&Hint::new(), stream, &options, &Default::default())
            .map_err(|_| Why::Format)?;
        let mut reader = probe.format;
        let (track, decoder) = reader
            .tracks()
            .iter()
            .find_map(|t| {
                get_codecs()
                    .make(&t.codec_params, &Default::default())
                    .ok()
                    .map(|d| (t, d))
            })
            .ok_or(Why::Format)?;
        let p = &track.codec_params;
        let id = track.id;
        let mp3 = p.codec == CODEC_TYPE_MP3;
        let base = p.time_base.or_else(|| {
            p.sample_rate
                .filter(|r| *r > 0)
                .map(|r| TimeBase::new(1, r))
        });
        let total = base.zip(p.n_frames).map_or(0, |(b, n)| {
            (n as f64 * b.numer as f64 * 1000. / b.denom as f64).round() as u32
        });
        let start = if total > 0 { ms.min(total - 1) } else { ms };
        let mut song = Song {
            path: path.to_string_lossy().into_owned(),
            seconds: total / 1000,
            ..Default::default()
        };
        if let Some(m) = probe.metadata.get() {
            tags(&mut song, m);
        }
        tags(&mut song, reader.metadata());
        let mut skip = start as f64 / 1000.;
        if start > 0 {
            if let Some(b) = base {
                let ts = (start as u64 * b.denom as u64) / (1000 * b.numer as u64);
                match reader.seek(SeekMode::Accurate, SeekTo::TimeStamp { ts, track_id: id }) {
                    Ok(at) => {
                        skip = (ts.saturating_sub(at.actual_ts)) as f64 * b.numer as f64
                            / b.denom as f64
                    }
                    Err(Error::SeekError(_)) => {}
                    Err(_) => return Err(Why::Decode),
                }
            }
        }
        let mut t = Self {
            reader,
            decoder,
            id,
            mp3,
            song,
            rate: 0,
            total,
            start,
            frames: Vec::new(),
        };
        if !t.read()? {
            return Err(Why::Decode);
        }
        // 精确定位仍可能落在包头，丢掉目标之前的帧。
        let mut discard = (skip * t.rate as f64).round() as usize;
        while discard >= t.frames.len() {
            discard -= t.frames.len();
            if !t.read()? {
                return Err(Why::Decode);
            }
        }
        t.frames.drain(..discard);
        tags(&mut t.song, t.reader.metadata());
        if t.song.title.is_empty() {
            t.song.title = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
        }
        Ok(t)
    }
    pub fn read(&mut self) -> Result<bool, Why> {
        self.frames.clear();
        for _ in 0..256 {
            let packet = match self.reader.next_packet() {
                Ok(p) if p.track_id() == self.id => p,
                Ok(_) => continue,
                Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return Ok(false)
                }
                Err(Error::DecodeError(_)) if self.mp3 => continue,
                Err(_) => return Err(Why::Decode),
            };
            let audio = match self.decoder.decode(&packet) {
                Ok(a) => a,
                Err(Error::DecodeError(_) | Error::IoError(_)) if self.mp3 => continue,
                Err(_) => return Err(Why::Decode),
            };
            let spec = *audio.spec();
            let ch = spec.channels.count();
            if !(1000..=384000).contains(&spec.rate)
                || !(1..=32).contains(&ch)
                || (self.rate != 0 && self.rate != spec.rate)
            {
                return Err(Why::Format);
            }
            if audio.frames() == 0 {
                continue;
            }
            self.rate = spec.rate;
            let mut pcm = SampleBuffer::<f32>::new(audio.frames() as u64, spec);
            pcm.copy_interleaved_ref(audio);
            for frame in pcm.samples().chunks_exact(ch) {
                let pair = [frame[0], frame[1.min(ch - 1)]];
                if !pair.iter().all(|x| x.is_finite()) {
                    return Err(Why::Decode);
                }
                self.frames.push(pair.map(|x| x.clamp(-1., 1.)));
            }
            return Ok(true);
        }
        Err(Why::Decode)
    }
}
