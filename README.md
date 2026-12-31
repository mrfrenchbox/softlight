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
  outputs. HAP is read directly, other formats through ffmpeg. Cameras and
  capture cards play like any other media.
- **Sharing pictures** with other programs, both ways: NDI (to be installed),
  Spout on Windows, Syphon on a Mac.
- **Laser projection**: texts, drawings and ILDA files, with zones to keep dark
  (Helios, Ether Dream, LaserCube, IDN).
- **Live 3D view** of the fixtures, and an MVR export for BlenderDMX.
- **Shader materials** (ISF), built in or your own, reloaded when you save them.
- **Scenes, cues and tempo**: tap, MIDI clock or detected from the sound.
- **Timelines**: one per song, following the music, the tempo or a timecode
  (MIDI, Art-Net, LTC).
- **Control**: MIDI controllers, game pads, a remote on your phone, OSC with
  MadMapper or another computer, and an optional MCP server for an AI.
- **DMX outputs**: Art-Net, sACN and several USB boxes.
- **Safety**: emergency blackout, a Live mode that locks the plan, undo and a
  backup copy every minute. Lasers stay off until you switch them on.

Among the USB boxes, only the Sunlite SIUDI-DMX OUT has been tried on real
hardware. MIDI controllers, lasers, timecode and the OSC link have not been
tried on real hardware yet. Spout has only been tried on a virtual Windows PC,
NDI on a single computer, and Syphon not with another program yet. Reports are very welcome.

## Download

Betas for Windows 10 and 11 (64-bit), for Macs with an Apple chip and for Linux
(64-bit PC) are on the
[Releases page](https://github.com/mrfrenchbox/softlight/releases). They are not
signed, so Windows and macOS warn you the first time: the read-me file in each
archive says what to do.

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

Try softlight with your own gear, then
[tell us in one minute](https://github.com/mrfrenchbox/softlight/issues/new/choose):
an idea, a problem, or gear that works. One sentence is enough. What is planned
is in the [roadmap](docs/roadmap.md) (in French).

## Licence

GNU General Public License, version 3 or later: see [`LICENSE`](LICENSE). You
may use softlight for anything, paid shows included. If you distribute a
modified version, you must share its source under the same licence. Credits:
[`THIRD_PARTY.md`](THIRD_PARTY.md).

## En français

softlight réunit la lumière DMX, le pixel mapping et la vidéo projetée dans un
seul logiciel libre et gratuit, y compris pour les prestations payées. Il suit
aussi des timelines calées sur la musique, lit une caméra, pilote des lasers
et se commande en MIDI, à la manette, au téléphone ou par OSC.

**C'est une bêta, encore loin d'une version finie.** Les ajouts et corrections
arrivent de semaine en semaine, au fil des essais en conditions réelles. Il a
déjà tourné en vraie soirée, mais teste tout ton show et garde une solution de
secours. Tes retours d'essai aident à le faire avancer.

**Télécharger** : les bêtas pour Windows 10 et 11 (64 bits), pour les Mac à puce
Apple et pour Linux (PC 64 bits) sont sur la
[page des versions](https://github.com/mrfrenchbox/softlight/releases). Elles ne
sont pas signées : Windows et macOS préviennent au premier lancement, et le
LISEZ-MOI de chaque archive dit quoi faire.

**Une idée, un problème, un essai ?**
[Dis-le en une minute](https://github.com/mrfrenchbox/softlight/issues/new/choose),
une phrase suffit. La suite prévue est dans la [roadmap](docs/roadmap.md).

Mode d'emploi : [`docs/softlight.md`](docs/softlight.md).
