//! 在导入阶段统一图集，运行时只需按行从左到右取帧。
use super::*;
#[path = "video.rs"]
mod video;
use image::{
    codecs::gif::GifDecoder, imageops, AnimationDecoder, ImageDecoder, ImageReader, Limits,
    RgbaImage,
};
use std::io::BufReader;

const MAX_FRAMES: u32 = 600;
const FRAME_EDGE: u32 = 1024;
const SHEET_EDGE: u32 = 8192;
const MAX_BYTES: u64 = 256 * 1024 * 1024;

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "图标文件缺失、重复或图集尺寸与 JSON 不符",
    )
}
fn decode_error(e: image::ImageError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("图标无法解码，{e}"))
}
fn limits() -> Limits {
    let mut l = Limits::default();
    l.max_image_width = Some(32768);
    l.max_image_height = Some(32768);
    l.max_alloc = Some(MAX_BYTES);
    l
}
fn reader(p: &Path) -> io::Result<ImageReader<BufReader<fs::File>>> {
    let mut r = ImageReader::open(p)?;
    if has(p, &["apng"]) {
        r.set_format(image::ImageFormat::Png)
    }
    r.limits(limits());
    Ok(r)
}
fn decode(p: &Path) -> io::Result<RgbaImage> {
    let decoder = reader(p)?.into_decoder().map_err(decode_error)?;
    let (w, h) = decoder.dimensions();
    // 单通道 PNG 解码后转为 RGBA 会放大四倍，单独核算输出空间。
    if decoder.total_bytes() > MAX_BYTES || 4 * u64::from(w) * u64::from(h) > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "图标解码尺寸超过上限",
        ));
    }
    Ok(image::DynamicImage::from_decoder(decoder)
        .map_err(decode_error)?
        .into_rgba8())
}

#[derive(serde::Deserialize)]
struct Input {
    frame_width: u32,
    frame_height: u32,
    frames: u32,
    cols: Option<u32>,
    rows: Option<u32>,
    fps: Option<f64>,
    hold_seconds: Option<f64>,
}
#[derive(serde::Serialize)]
struct Sheet {
    frame_width: u32,
    frame_height: u32,
    frames: u32,
    cols: u32,
    rows: u32,
    fps: u32,
    hold_seconds: f64,
}
impl Sheet {
    fn fit(w: u32, h: u32, count: u32) -> io::Result<Self> {
        if w == 0 || h == 0 || count == 0 {
            return Err(invalid());
        }
        let frames = count.min(MAX_FRAMES);
        // 穷举列数，在不超出纹理边长的前提下优先保留分辨率，再减少空格。
        let (mut best, mut scale) = (None, 0.0);
        let mut waste = u32::MAX;
        for cols in (1..=frames).rev() {
            let rows = frames.div_ceil(cols);
            let factor = (SHEET_EDGE / cols).min(FRAME_EDGE) as f64 / w as f64;
            let factor = factor
                .min((SHEET_EDGE / rows).min(FRAME_EDGE) as f64 / h as f64)
                .min(1.0);
            let unused = cols * rows - frames;
            if factor > scale || factor == scale && unused < waste {
                scale = factor;
                waste = unused;
                best = Some((cols, rows));
            }
        }
        let (cols, rows) = best.ok_or_else(invalid)?;
        Ok(Self {
            frame_width: ((w as f64 * scale) as u32).max(1),
            frame_height: ((h as f64 * scale) as u32).max(1),
            frames,
            cols,
            rows,
            fps: 30,
            hold_seconds: if count == 1 { 1.5 } else { 0.0 },
        })
    }
    fn draw(
        &self,
        frames: impl Iterator<Item = io::Result<RgbaImage>>,
        original: (u32, u32),
    ) -> io::Result<RgbaImage> {
        let mut sheet = RgbaImage::new(self.cols * self.frame_width, self.rows * self.frame_height);
        for (idx, frame) in frames.take(self.frames as usize).enumerate() {
            let frame = frame?;
            let (w, h) = frame.dimensions();
            if w > original.0 || h > original.1 {
                return Err(invalid());
            }
            let tw = ((w as u64 * self.frame_width as u64 / original.0 as u64) as u32).max(1);
            let th = ((h as u64 * self.frame_height as u64 / original.1 as u64) as u32).max(1);
            let x = idx as u32 % self.cols * self.frame_width + (self.frame_width - tw) / 2;
            let y = idx as u32 / self.cols * self.frame_height + (self.frame_height - th) / 2;
            let frame = if (w, h) == (tw, th) {
                frame
            } else {
                imageops::resize(&frame, tw, th, imageops::FilterType::Triangle)
            };
            imageops::replace(&mut sheet, &frame, x.into(), y.into());
        }
        Ok(sheet)
    }
}

struct Output {
    meta: Sheet,
    pixels: RgbaImage,
    reduced: bool,
}

fn sequence(paths: &mut [&Path]) -> io::Result<Output> {
    paths.sort_by(|a, b| natural(name(a), name(b)));
    let mut w = 0;
    let mut h = 0;
    let selected = &paths[..paths.len().min(MAX_FRAMES as usize)];
    for p in selected {
        let (x, y) = reader(p)?.into_dimensions().map_err(decode_error)?;
        w = w.max(x);
        h = h.max(y);
    }
    let meta = Sheet::fit(w, h, paths.len() as u32)?;
    let reduced = paths.len() != selected.len() || (w, h) != (meta.frame_width, meta.frame_height);
    let pixels = meta.draw(selected.iter().map(|p| decode(p)), (w, h))?;
    Ok(Output {
        meta,
        pixels,
        reduced,
    })
}

fn picture(p: &Path) -> io::Result<Output> {
    let open = || fs::File::open(p).map(BufReader::new);
    if has(p, &["gif"]) {
        let mut d = GifDecoder::new(open()?).map_err(decode_error)?;
        d.set_limits(limits()).map_err(decode_error)?;
        return animation(d.dimensions(), d.into_frames());
    }
    if has(p, &["webp"]) {
        let mut d = image::codecs::webp::WebPDecoder::new(open()?).map_err(decode_error)?;
        d.set_limits(limits()).map_err(decode_error)?;
        if d.has_animation() {
            return animation(d.dimensions(), d.into_frames());
        }
    }
    if has(p, &["png", "apng"]) {
        let d =
            image::codecs::png::PngDecoder::with_limits(open()?, limits()).map_err(decode_error)?;
        if d.is_apng().map_err(decode_error)? {
            return animation(
                d.dimensions(),
                d.apng().map_err(decode_error)?.into_frames(),
            );
        }
    }
    sequence(&mut [p])
}

fn animation((w, h): (u32, u32), decoder: image::Frames<'_>) -> io::Result<Output> {
    if w == 0 || h == 0 || 4 * u64::from(w) * u64::from(h) > MAX_BYTES {
        return Err(invalid());
    }
    let mut frames = vec![];
    let (mut duration, mut timed) = (0.0, 0u32);
    let mut trimmed = false;
    // GIF 帧数未知，另外限制留在内存里的完整帧，防止小文件解出巨量像素。
    let cap =
        (MAX_BYTES / 2 / (4 * w as u64 * h as u64).max(1)).clamp(1, MAX_FRAMES as u64) as usize;
    for f in decoder {
        let f = f.map_err(decode_error)?;
        if frames.len() == cap {
            trimmed = true;
            break;
        }
        let (ms, div) = f.delay().numer_denom_ms();
        if ms > 0 {
            duration += ms as f64 / div as f64;
            timed += 1
        }
        frames.push(f.into_buffer());
    }
    let mut meta = Sheet::fit(w, h, frames.len() as u32)?;
    if timed > 0 {
        meta.fps = (1000.0 * timed as f64 / duration)
            .round_ties_even()
            .clamp(1.0, 60.0) as u32
    }
    let reduced = trimmed || (w, h) != (meta.frame_width, meta.frame_height);
    let pixels = meta.draw(frames.into_iter().map(Ok), (w, h))?;
    Ok(Output {
        meta,
        pixels,
        reduced,
    })
}

fn native(p: &Path, json: &Path) -> io::Result<Output> {
    if fs::metadata(json)?.len() > 1024 * 1024 {
        return Err(invalid());
    }
    let text = fs::read_to_string(json)?;
    let data: Input =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| invalid())?;
    let (w, h) = (data.frame_width, data.frame_height);
    let mut meta = Sheet::fit(w, h, data.frames)?;
    let src = decode(p)?;
    let cols = data.cols.unwrap_or(src.width() / w);
    let rows = data.rows.unwrap_or(src.height() / h);
    if w.checked_mul(cols) != Some(src.width())
        || h.checked_mul(rows) != Some(src.height())
        || data.frames > cols.saturating_mul(rows)
    {
        return Err(invalid());
    }
    let fps = data.fps.unwrap_or(30.0);
    if !fps.is_finite() || fps <= 0.0 {
        return Err(invalid());
    }
    meta.fps = fps.clamp(1.0, 60.0) as u32;
    meta.hold_seconds = data
        .hold_seconds
        .unwrap_or(meta.hold_seconds)
        .clamp(0.0, 10.0);
    if src.width() <= SHEET_EDGE
        && src.height() <= SHEET_EDGE
        && w <= FRAME_EDGE
        && h <= FRAME_EDGE
        && data.frames <= MAX_FRAMES
    {
        meta.cols = cols;
        meta.rows = rows;
        return Ok(Output {
            meta,
            pixels: src,
            reduced: false,
        });
    }
    let pixels = meta.draw(
        (0..meta.frames)
            .map(|i| Ok(imageops::crop_imm(&src, i % cols * w, i / cols * h, w, h).to_image())),
        (w, h),
    )?;
    Ok(Output {
        meta,
        pixels,
        reduced: true,
    })
}

#[derive(Default)]
struct Sources<'a> {
    image: Option<&'a Path>,
    json: Option<&'a Path>,
    frames: Vec<&'a Path>,
}
impl Sources<'_> {
    fn render(&mut self) -> io::Result<Output> {
        match (self.image, self.json, self.frames.is_empty()) {
            (Some(p), Some(j), true) if has(p, &["png"]) => native(p, j),
            (Some(p), None, true) if has(p, VIDEO) => video::convert(p),
            (Some(p), None, true) => picture(p),
            (None, None, false) => sequence(&mut self.frames),
            _ => Err(invalid()),
        }
    }
}

/// 输入为源文件及风格内相对路径，输出只在新建的临时目录中生成。
pub(super) fn convert(paths: &[(PathBuf, PathBuf)], out: &Path) -> io::Result<bool> {
    let mut levels = BTreeMap::<String, Sources>::new();
    for (src, rel) in paths {
        let parent = rel.parent().ok_or_else(invalid)?;
        if !parent.as_os_str().is_empty() {
            let key = install::icon_level(name(parent)).ok_or_else(invalid)?;
            levels.entry(key).or_default().frames.push(src);
        } else if name(rel).eq_ignore_ascii_case("style.json")
            || name(rel).eq_ignore_ascii_case("preview.png")
        {
            if has(src, &["png"]) {
                decode(src)?;
            }
            fs::copy(src, out.join(name(rel)))?;
        } else {
            let key = install::icon_level(stem(rel)).ok_or_else(invalid)?;
            let source = levels.entry(key).or_default();
            let slot = if has(src, &["json"]) {
                &mut source.json
            } else {
                &mut source.image
            };
            if slot.replace(src).is_some() {
                return Err(invalid());
            }
        }
    }
    if levels.is_empty() {
        return Err(invalid());
    }
    let mut reduced = false;
    for (key, mut source) in levels {
        let result = source
            .render()
            .map_err(|e| io::Error::new(e.kind(), format!("{key}：{e}")))?;
        if let (Some(p), Some(j), false) = (source.image, source.json, result.reduced) {
            fs::copy(p, out.join(format!("{key}.png")))?;
            // 本库导出的图集原样保留小数帧率；老包缺项仍补全。
            let target = out.join(format!("{key}.json"));
            let text = fs::read_to_string(j)?;
            let m: Input = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
            if m.cols.is_some()
                && m.rows.is_some()
                && m.fps.is_some_and(|f| (0.1..=6000.).contains(&f))
                && m.hold_seconds
                    .is_some_and(|secs| (0.0..=10.0).contains(&secs))
            {
                fs::write(target, text.trim_start_matches('\u{feff}'))?;
            } else {
                fs::write(target, serde_json::to_vec_pretty(&result.meta)?)?;
            }
            continue;
        }
        result
            .pixels
            .save(out.join(format!("{key}.png")))
            .map_err(decode_error)?;
        fs::write(
            out.join(format!("{key}.json")),
            serde_json::to_vec_pretty(&result.meta)?,
        )?;
        reduced |= result.reduced;
    }
    Ok(reduced)
}

#[test]
fn oversized_grid_stays_bounded() {
    for (w, h, n) in [
        (1024, 1024, 600),
        (8193, 2, 1),
        (256, 512, 1000),
        (1, 1, 601),
    ] {
        let grid = Sheet::fit(w, h, n).unwrap();
        assert!(grid.frame_width * grid.cols <= 8192);
        assert!(grid.frame_height * grid.rows <= 8192);
        assert!(grid.frame_width <= 1024 && grid.frame_height <= 1024);
        assert_eq!(grid.frames, n.min(600));
        assert!(grid.cols * grid.rows >= grid.frames);
    }
}

fn grid(p: &Path, [cols, rows]: [u32; 2]) -> io::Result<Output> {
    let count = cols
        .checked_mul(rows)
        .filter(|&n| n > 0 && n <= MAX_FRAMES)
        .ok_or_else(invalid)?;
    let src = decode(p)?;
    if !src.width().is_multiple_of(cols) || !src.height().is_multiple_of(rows) {
        return Err(invalid());
    }
    let (w, h) = (src.width() / cols, src.height() / rows);
    let meta = Sheet::fit(w, h, count)?;
    let pixels = meta.draw(
        (0..count)
            .map(|i| Ok(imageops::crop_imm(&src, i % cols * w, i / cols * h, w, h).to_image())),
        (w, h),
    )?;
    Ok(Output {
        meta,
        pixels,
        reduced: false,
    })
}

impl Output {
    fn cut(&mut self, cut: &model::IconCut) {
        let m = &mut self.meta;
        let (w, h) = (m.frame_width, m.frame_height);
        if let Some(t) = cut.key {
            let t = t.min(128) as u8;
            let corners =
                [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].map(|xy| self.pixels[xy]);
            let distance = |a: image::Rgba<u8>, b: image::Rgba<u8>| {
                (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
            };
            let key = corners
                .into_iter()
                .max_by_key(|&c| {
                    corners
                        .iter()
                        .filter(|&&other| distance(c, other) <= 8)
                        .count()
                })
                .unwrap();
            for p in self.pixels.pixels_mut() {
                let fade = distance(*p, key).saturating_sub(t).min(12);
                p[3] = (u16::from(p[3]) * u16::from(fade) / 12) as u8;
            }
        }
        if !cut.trim {
            return;
        }
        // 同一动画共用裁剪框，保留各帧的相对位移。
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        for (x, y, p) in self.pixels.enumerate_pixels() {
            if p[3] != 0 && y / h * m.cols + x / w < m.frames {
                left = left.min(x % w);
                top = top.min(y % h);
                right = right.max(x % w + 1);
                bottom = bottom.max(y % h + 1);
            }
        }
        if right == 0 || (right - left, bottom - top) == (w, h) {
            return;
        }
        m.frame_width = right - left;
        m.frame_height = bottom - top;
        let mut out = RgbaImage::new(m.cols * m.frame_width, m.rows * m.frame_height);
        for i in 0..m.frames {
            let (x, y) = (i % m.cols, i / m.cols);
            let frame = imageops::crop_imm(
                &self.pixels,
                x * w + left,
                y * h + top,
                m.frame_width,
                m.frame_height,
            );
            imageops::replace(
                &mut out,
                &*frame,
                (x * m.frame_width).into(),
                (y * m.frame_height).into(),
            );
        }
        self.pixels = out;
    }
}

pub(super) fn put(p: &Path, cut: &model::IconCut, out: &Path) -> io::Result<()> {
    let mut result = if has(p, VIDEO) && cut.grid.is_none() {
        video::with_key(p, false)?
    } else if has(p, FRAME) || has(p, &["gif"]) {
        if let Some(grid_size) = cut.grid {
            grid(p, grid_size)?
        } else {
            picture(p)?
        }
    } else {
        return Err(invalid());
    };
    result.cut(cut);
    result
        .pixels
        .save(out.with_extension("png"))
        .map_err(decode_error)?;
    fs::write(
        out.with_extension("json"),
        serde_json::to_vec_pretty(&result.meta)?,
    )
}

fn metadata(json: &Path) -> io::Result<(serde_json::Value, Input)> {
    let png = json.with_extension("png");
    for p in [json, png.as_path()] {
        let m = fs::symlink_metadata(p)?;
        if link(&m) || !m.is_file() || m.len() > health::MAX_FILE {
            return Err(invalid());
        }
    }
    if fs::metadata(json)?.len() > 1024 * 1024 {
        return Err(invalid());
    }
    let text = fs::read_to_string(json)?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let m: Input = serde_json::from_value(v.clone())?;
    let (w, h) = reader(&png)?.into_dimensions().map_err(decode_error)?;
    if m.frame_width == 0
        || m.frame_height == 0
        || m.frames == 0
        || m.fps.is_some_and(|n| n <= 0.0)
        || m.hold_seconds.is_some_and(|s| s < 0.)
    {
        return Err(invalid());
    }
    let cols = m.cols.unwrap_or(w / m.frame_width);
    let rows = m.rows.unwrap_or(h / m.frame_height);
    if m.frame_width.checked_mul(cols) != Some(w)
        || m.frame_height.checked_mul(rows) != Some(h)
        || m.frames > cols.saturating_mul(rows)
    {
        return Err(invalid());
    }
    Ok((v, m))
}

pub(super) fn info(json: &Path) -> io::Result<(u32, u32)> {
    let (_, m) = metadata(json)?;
    let seconds = if m.frames == 1 {
        m.hold_seconds.unwrap_or(1.5)
    } else {
        m.frames as f64 / m.fps.unwrap_or(30.) + m.hold_seconds.unwrap_or_default()
    };
    Ok((m.frames, (seconds * 1000.).round() as u32))
}

pub(super) fn time(json: &Path, out: &Path, ms: u32) -> io::Result<()> {
    let (mut v, m) = metadata(json)?;
    let seconds = f64::from(ms.clamp(100, 10000)) / 1000.;
    if m.frames == 1 {
        v["hold_seconds"] = seconds.into()
    } else {
        v["fps"] = (m.frames as f64 / seconds).into();
        v["hold_seconds"] = 0.into();
    }
    fs::write(out, serde_json::to_vec_pretty(&v)?)
}
