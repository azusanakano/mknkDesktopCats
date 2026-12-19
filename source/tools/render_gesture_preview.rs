//! Host tool for the offline viewer. Use the desktop algorithms directly.
#[path = "../src/rust/behavior.rs"]
mod behavior;
#[path = "../src/rust/gesture.rs"]
mod gesture;
#[path = "../src/rust/sprites.rs"]
mod sprites;

use behavior::{BOW, Behavior, LOOK, PAW, REVIEW, SIT, TILT, TYPE};
use gesture::{gesture_pose, render};
use sprites::{COUNT, FRAME_BYTES, SIDE, Sprites};
use std::io::{self, Read, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mut stdout = io::stdout().lock();
    if args == ["decode"] {
        let mut blob = Vec::new();
        io::stdin().read_to_end(&mut blob)?;
        let mut pixels = vec![0; COUNT * FRAME_BYTES];
        Sprites::parse(&blob)?.decode_all(&mut pixels)?;
        stdout.write_all(&pixels)?;
    } else {
        let [cat, action] = args.as_slice() else {
            return Err("Expected a cat and action".into());
        };
        let ony = match cat.as_str() {
            "0" => false,
            "1" => true,
            _ => return Err("Invalid cat".into()),
        };
        let state = match action.as_str() {
            "sit" => SIT,
            "paw" => PAW,
            "tilt" => TILT,
            "bow" => BOW,
            "look" => LOOK,
            "review" => REVIEW,
            "type" => TYPE,
            _ => return Err("Invalid action".into()),
        };
        const SIZE: usize = 224;
        let mut source = vec![[0; 4]; SIDE * SIDE];
        io::stdin().read_exact(source.as_flattened_mut())?;
        let mut output = vec![[0; 4]; SIZE * SIZE];
        let mut b = Behavior::default();
        b.begin(state);
        for tick in 0..b.remaining {
            render(
                &source,
                SIZE,
                false,
                ony,
                gesture_pose(state, tick),
                |i, p| output[i] = p,
            );
            stdout.write_all(output.as_flattened())?;
        }
    }
    stdout.flush()?;
    Ok(())
}
