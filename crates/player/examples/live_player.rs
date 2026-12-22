use model::{Life, Music, MusicAct, Playlist};
use player::{songs, Player};
use std::{env, io};
fn main() -> io::Result<()> {
    let paths = env::args_os().skip(1).map(Into::into).collect::<Vec<_>>();
    let p = Player::start(&env::temp_dir().join("fanpai-player-live"), |r| {
        println!("{r:?}")
    })?;
    p.configure(&Music {
        on: true,
        playlists: vec![Playlist {
            songs: songs(&paths),
            ..Default::default()
        }],
        ..Default::default()
    });
    for line in io::stdin().lines() {
        match line?.as_str() {
            "d" => p.life(Life::Dead),
            "a" => p.life(Life::Alive),
            "x" => p.life(Life::Away),
            "p" => p.act(MusicAct::Play { index: None }),
            "s" => p.act(MusicAct::Pause),
            "n" => p.act(MusicAct::Next),
            "b" => p.act(MusicAct::Prev),
            "q" => break,
            v => {
                if let Ok(ms) = v.parse() {
                    p.act(MusicAct::Seek { ms });
                } else {
                    println!("{:?}", p.now());
                }
            }
        }
    }
    Ok(())
}
