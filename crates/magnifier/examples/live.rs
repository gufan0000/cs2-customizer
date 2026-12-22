use input::Listener;
use magnifier::Magnifier;
use std::{io, sync::Arc};

// 只在人工验收时启动，用固定武器代替 GSI，回车退出。
fn main() -> io::Result<()> {
    let m = Arc::new(Magnifier::start(
        |_| Err(io::ErrorKind::Unsupported.into()),
    )?);
    let config = model::Magnifier {
        on: true,
        weapons: vec!["ak47".into()],
        ..Default::default()
    };
    m.configure(&config);
    m.weapon(Some("ak47"));
    m.alive(true);
    let listener = Listener::start(move |p| m.press(p))?;
    if !listener.watch(&[config.key]).is_empty() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    io::stdin().read_line(&mut String::new())?;
    Ok(())
}
