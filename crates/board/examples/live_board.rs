use board::Board;
use model::{BoardSlot, Soundboard};
use std::{
    env,
    io::{self, BufRead},
};

fn main() -> io::Result<()> {
    let slots = env::args()
        .skip(1)
        .map(|path| BoardSlot {
            path,
            ..Default::default()
        })
        .collect();
    let board = Board::start(
        |down| {
            eprintln!("ptt={down}");
            Ok(())
        },
        |r| eprintln!("{r:?}"),
    )?;
    let s = Soundboard {
        on: true,
        slots,
        ..Default::default()
    };
    board.configure(&s);
    for line in io::stdin().lock().lines() {
        match line?.trim() {
            "q" => break,
            "s" => board.stop(),
            text => {
                if let Ok(i) = text.parse() {
                    board.play(i)
                }
            }
        }
    }
    Ok(())
}
