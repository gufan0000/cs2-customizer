use afterlife::Afterlife;
use model::{Afterlife as Settings, Life};
use std::{io, path::Path};

fn main() -> io::Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .ok_or(io::ErrorKind::InvalidInput)?;
    let app = Afterlife::start(Path::new(&dir), |r| println!("{r:?}"))?;
    app.configure(&Settings {
        on: true,
        ..Default::default()
    });
    app.life(Life::Alive, Some("casual"));
    for line in io::stdin().lines() {
        match line?.trim() {
            "dead" => app.life(Life::Dead, Some("casual")),
            "alive" => app.life(Life::Alive, Some("casual")),
            "away" => app.life(Life::Away, None),
            "show" => app.try_it(true),
            "hide" => app.try_it(false),
            "quit" => break,
            _ => {}
        }
    }
    Ok(())
}
