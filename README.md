# softlight

**DMX lighting, pixel mapping and projected video in one program.** Free
software, written in Rust, for Windows, macOS (Apple Silicon) and Linux.

*[En français](#en-français)*

![The softlight interface: stage plan, scenes, timeline and settings](docs/images/softlight.png)

> **Beta, still far from a finished release.** New features and fixes arrive
> week by week, as each real-life test shows what to improve. softlight has
> already run at real parties, but expect bugs and changes: test your whole show
> and keep a backup plan. The interface and the manual are in French for now.

## What it does

- **Lighting**: fixtures from GDTF files, patch, groups, colours, positions and
  group movements ready to click.
- **Pixel mapping**: RGB fixtures and LED bars take the colour of the picture
  under them, pixel by pixel.
- **Video**: surfaces to warp, cut out and blend, on several full-screen
  outputs. HAP is read directly, other formats through ffmpeg.
- **Shader materials** (ISF), built in or your own, reloaded when you save them.
- **Scenes, cues and tempo**: tap, MIDI clock or detected from the sound.
- **DMX outputs**: Art-Net, sACN and several USB boxes.
- **Safety**: emergency blackout, a Live mode that locks the plan, undo and a
  backup copy every minute.

Among the USB boxes, only the Sunlite SIUDI-DMX OUT has been tried on real
hardware. MIDI controllers have not been tried on real hardware yet. Reports
are very welcome.

## Build it

You need [Rust](https://rustup.rs); the right version is chosen by
`rust-toolchain.toml`. For videos other than HAP, install ffmpeg too.

```
git clone https://github.com/mrfrenchbox/softlight.git
cd softlight
cargo run --release --bin softlight
```

The manual is [`docs/softlight.md`](docs/softlight.md) (in French).

## Help

The most useful help is to try softlight with your own gear and open an issue
saying what worked and what did not: fixture, USB box, controller, system.

## Licence

GNU General Public License, version 3 or later: see [`LICENSE`](LICENSE). You
may use softlight for anything, paid shows included. If you distribute a
modified version, you must share its source under the same licence. Credits:
[`THIRD_PARTY.md`](THIRD_PARTY.md).

## En français

softlight réunit la lumière DMX, le pixel mapping et la vidéo projetée dans un
seul logiciel libre et gratuit, y compris pour les prestations payées.

**C'est une bêta, encore loin d'une version finie.** Les ajouts et corrections
arrivent de semaine en semaine, au fil des essais en conditions réelles. Il a
déjà tourné en vraie soirée, mais teste tout ton show et garde une solution de
secours. Tes retours d'essai aident à le faire avancer.

Mode d'emploi : [`docs/softlight.md`](docs/softlight.md).
