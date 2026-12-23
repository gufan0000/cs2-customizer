mod clips;
mod decode;
mod duck;
mod mix;
mod output;
mod profiles;
mod session;
mod stream;
pub use clips::Clips;
pub use duck::{recover_ducking, Ducker};
pub use mix::*;
pub use output::{Audio, AudioStatus};
pub use profiles::{duck_for, Duck};
pub use stream::{outputs, Source, Stream};

use std::sync::Arc;

#[derive(Debug)]
pub struct Clip {
    frames: Box<[[f32; 2]]>,
    rate: u32,
    gain: f32,
}

impl Clip {
    pub fn silence(rate: u32, frames: usize) -> Arc<Self> {
        assert!(rate > 0 && frames > 0 && frames <= rate as usize * 180);
        Arc::new(Self {
            frames: vec![[0.; 2]; frames].into_boxed_slice(),
            rate,
            gain: 1.,
        })
    }
    pub fn from_pcm(rate: u32, frames: Vec<[f32; 2]>) -> Arc<Self> {
        assert!(rate > 0 && !frames.is_empty());
        Arc::new(Self {
            frames: frames.into_boxed_slice(),
            rate,
            gain: 1.,
        })
    }
    /// 左右声道一对一对的采样
    pub fn pcm(&self) -> &[[f32; 2]] {
        &self.frames
    }
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }
    pub fn frames(&self) -> usize {
        self.frames.len()
    }
    pub fn normalization_gain(&self) -> f32 {
        self.gain
    }
}
