use super::read;
use std::{fs, io::ErrorKind, path::PathBuf};

// 四个压缩样本由同一个合成信号生成，不需要测试机器安装编码器：
// ffmpeg -f lavfi -i sine=frequency=800:duration=0.5:sample_rate=24000
//   -map_metadata -1 -fflags +bitexact -flags:a +bitexact tone.{mp3,ogg,flac,m4a}
fn fixture(ext: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("tone.{ext}"))
}

struct Temp(PathBuf);
impl Temp {
    fn new(name: &str, bytes: &[u8]) -> Self {
        use std::io::Write;
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!(".decode-{}-{name}", std::process::id()));
        let mut f = fs::File::create_new(&path).unwrap();
        let temp = Self(path);
        f.write_all(bytes).unwrap();
        temp
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn wav(bits: u16, float: bool, n: u32) -> Vec<u8> {
    let align = bits / 8 * 2;
    let size = n * align as u32;
    let mut data = b"RIFF".to_vec();
    data.extend((size + 36).to_le_bytes());
    data.extend(b"WAVEfmt ");
    data.extend(16u32.to_le_bytes());
    data.extend((if float { 3u16 } else { 1 }).to_le_bytes());
    data.extend(2u16.to_le_bytes());
    data.extend(8000u32.to_le_bytes());
    data.extend((8000 * align as u32).to_le_bytes());
    data.extend(align.to_le_bytes());
    data.extend(bits.to_le_bytes());
    data.extend(b"data");
    data.extend(size.to_le_bytes());
    let sample = match (bits, float) {
        (8, false) => vec![192, 64],
        (32, true) => [0.5f32.to_le_bytes(), (-0.5f32).to_le_bytes()].concat(),
        (64, true) => [0.5f64.to_le_bytes(), (-0.5f64).to_le_bytes()].concat(),
        _ => [0x40000000i32, -0x40000000]
            .into_iter()
            .flat_map(|v| v.to_le_bytes()[4 - bits as usize / 8..].to_vec())
            .collect(),
    };
    data.extend(sample.repeat(n as usize));
    data
}

#[test]
fn wav_disguised_as_mp3() {
    for (bits, float) in [
        (8, false),
        (16, false),
        (24, false),
        (32, false),
        (32, true),
        (64, true),
    ] {
        let f = Temp::new("wav.mp3", &wav(bits, float, 800));
        let (x, rate) = read(&f.0).unwrap();
        assert_eq!((x.len(), rate), (800, 8000));
        assert_eq!(x[0], [0.5, -0.5]);
    }
}
#[test]
fn compressed_formats() {
    for ext in ["mp3", "ogg", "flac", "m4a"] {
        let (x, rate) = read(&fixture(ext)).unwrap_or_else(|e| panic!("{ext}: {e}"));
        assert_eq!(rate, 24000);
        assert!((11500..=14000).contains(&x.len()), "{ext} {}", x.len());
        assert!(x.iter().any(|f| f[0].abs() > 0.05));
        assert!(x.iter().all(|f| f[0] == f[1]));
    }
}
#[test]
fn renamed_id3_mp3_gapless_and_corrupt_frame() {
    let mut bytes = fs::read(fixture("mp3")).unwrap();
    assert!(bytes.starts_with(b"ID3"));
    let good = Temp::new("renamed.wav", &bytes);
    let (x, rate) = read(&good.0).unwrap();
    assert_eq!((x.len(), rate), (12000, 24000));
    assert!(x[..32].iter().any(|f| f[0].abs() > 0.05));
    // 此样本的 Info 帧后是定长 96 字节的 MPEG-2 Layer III 帧。
    let mid = 20 + 192 + 10 * 96;
    assert_eq!(bytes[mid], 0xff);
    bytes[mid..mid + 96].fill(0);
    let bad = Temp::new("damaged.mp3", &bytes);
    let (x, _) = read(&bad.0).unwrap();
    assert!(x.len() >= 10500);
    assert!(x[10000..].iter().any(|f| f[0].abs() > 0.05));
}
#[test]
fn duration_limit_and_errors() {
    let limit = Temp::new("ok.wav", &wav(8, false, 1440000));
    assert_eq!(read(&limit.0).unwrap().0.len(), 1440000);
    let long = Temp::new("long.wav", &wav(8, false, 1440001));
    let junk = Temp::new("junk.wav", b"RIFF");
    for p in [&long.0, &junk.0] {
        assert_eq!(read(p).unwrap_err().kind(), ErrorKind::InvalidData)
    }
    assert_eq!(
        read(&fixture("absent")).unwrap_err().kind(),
        ErrorKind::NotFound
    );
    assert_eq!(
        read(fixture("mp3").parent().unwrap()).unwrap_err().kind(),
        ErrorKind::InvalidInput
    );
}
