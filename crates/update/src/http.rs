use super::Why::{self, Network, Server};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

pub struct Target;
impl Target {
    pub fn parse(url: &str) -> Result<net::Target<'_>, Why> {
        net::Target::update(url, cfg!(test)).map_err(Into::into)
    }
}
impl From<net::Error> for Why {
    fn from(e: net::Error) -> Self {
        match e {
            net::Error::Network => Network,
            _ => Server,
        }
    }
}

pub struct Client<'a> {
    pub version: &'a str,
    pub stop: &'a AtomicBool,
}
impl Client<'_> {
    pub fn get(
        &self,
        start: &str,
        limit: u64,
        json: bool,
        chunk: impl FnMut(&[u8], Option<u64>) -> Result<(), Why>,
    ) -> Result<u16, Why> {
        net::Client::update(self.version, self.stop, cfg!(test))
            .get(start, limit, json, &[], chunk)
            .map(|r| r.status)
    }
    pub fn json(&self, url: &str, limit: u64) -> Result<serde_json::Value, Why> {
        let mut bytes = Vec::new();
        for attempt in 0..=2 {
            if attempt == 2 {
                for _ in 0..6 {
                    if self.stop.load(Ordering::Relaxed) {
                        return Err(Network);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
            bytes.clear();
            let result = self.get(url, limit, true, |data, _| {
                bytes.extend_from_slice(data);
                Ok(())
            });
            match result {
                Ok(200) => {
                    return serde_json::from_slice(
                        bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes),
                    )
                    .map_err(|_| Server)
                }
                Ok(502..=504) | Err(Network)
                    if attempt < 2 && !self.stop.load(Ordering::Relaxed) =>
                {
                    continue
                }
                Err(e) => return Err(e),
                _ => return Err(Server),
            }
        }
        Err(Network)
    }
}
