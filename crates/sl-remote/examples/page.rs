//! Serves the phone's page with a made-up show, to look at it in a browser
//! without softlight: `cargo run -p sl-remote --example page` prints the
//! address and the code, then every order received. Ctrl+C ends it. Its
//! lasers start lit, so the page shows « Couper les lasers ». Another port
//! may follow (`-- 8799`): a softlight already open holds the usual one.

#![allow(clippy::print_stdout)] // a tool read in a terminal

use std::time::Duration;

use sl_remote::{Event, Order, Server};

fn main() -> Result<(), String> {
    let port = match std::env::args().nth(1) {
        Some(text) => text.parse().map_err(|_| format!("« {text} » n'est pas un port"))?,
        None => sl_remote::DEFAULT_PORT,
    };
    let server = Server::start(port, Vec::new(), None)?;
    println!("http://127.0.0.1:{port}");
    println!("code {}", server.code());
    let (mut scene, mut blackout, mut auto, mut master, mut laser) = (1, false, false, 0.8, true);
    loop {
        if let Some(why) = server.error() {
            return Err(why);
        }
        server.publish(screen(scene, (blackout, laser), auto, master));
        server.drain(100, &mut |event| {
            println!("{event:?}");
            match event {
                Event::Asked { order: Order::Scene { index, .. }, .. } => scene = index,
                Event::Asked { order: Order::Go, .. } => scene = (scene + 1) % 5,
                Event::Asked { order: Order::Blackout(on), .. } => blackout = on,
                Event::Asked { order: Order::Auto(on), .. } => auto = on,
                Event::Asked { order: Order::Master(level), .. } => master = level,
                Event::Asked { order: Order::LaserCut, .. } => laser = false,
                _ => {}
            }
        });
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn screen(scene: usize, (blackout, laser): (bool, bool), auto: bool, master: f32) -> String {
    let next = (scene + 1) % 5;
    format!(
        r##"{{"t":"show","r":1,"scene":{scene},"next":{next},"on":[1],"master":{master},"blackout":{blackout},"laser":{laser},"bpm":124.5,"auto":{auto},"wait":null,"levels":[0.7,0.7,0.4,null],
        "banks":["Soirée","Concert"],
        "scenes":[{{"n":"Accueil","c":null,"b":0,"p":0}},{{"n":"Bleu calme","c":"#375fa8","b":0,"p":1}},{{"n":"Montée","c":"#a85518","b":0,"p":2}},{{"n":"Drop rouge avec un nom long","c":"#b3353a","b":0,"p":3}},{{"n":"Final","c":null,"b":1,"p":0}}],
        "cues":[{{"n":"Strobe","c":"#1f7a55","b":0,"p":1000,"held":true}},{{"n":"Étoiles","c":"#7a43a8","b":0,"p":1001,"held":false}},{{"n":"Blinder","c":"#7a6a12","b":0,"p":1002,"held":true}}],
        "groups":[{{"n":"Lyres","f":8}},{{"n":"Barres LED","f":5}},{{"n":"Surfaces","f":0}}],
        "palettes":[{{"n":"Rouge","c":"#ff0000"}},{{"n":"Chant","c":null}}]}}"##
    )
}
