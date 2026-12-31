# Third-party work

softlight is free software under the GNU General Public License, version 3 or
later (see `LICENSE`). It builds on the work below.

## USB DMX protocols (`crates/sl-usbdmx`)

The byte layouts, timings and device identities of the USB DMX boxes were
written in Rust from the makers' public documents and from these projects:

- **OLA, Open Lighting Architecture**: <https://github.com/OpenLightingProject/ola>.
  Copyright (C) Simon Newton and the OLA contributors. Its USB plugins are under
  the GNU GPL, version 2 or later.
- **QLC+, Q Light Controller Plus**: <https://github.com/mcallegari/qlcplus>.
  Copyright (C) Heikki Junnila, Massimo Callegari and the QLC+ contributors.
  Apache License 2.0.

The header of each module names the files it relies on. softlight never
bypasses a maker's licence check: boxes that need one are listed, never driven.

## Lighting protocols

- **Art-Net™**: Designed by and Copyright Artistic Licence.

## Laser boxes (`crates/sl-laser`)

- **laser-dac**: <https://github.com/ModulaserApp/laser-dac-rs>, by Modulaser.
  MIT licence. It talks to the Helios, Ether Dream, IDN and LaserCube boxes.
- **libusb**: <https://libusb.info>. GNU LGPL, version 2.1 or later. Built into
  softlight, through the crate `rusb`, for the USB boxes.

## Rust libraries

Listed with their exact versions in `Cargo.lock`; each keeps its own licence.
The interface fonts come with egui (Ubuntu Font Licence, SIL Open Font
Licence).

## Not included

ffmpeg is not shipped with softlight. When it is installed, softlight runs it
as a separate program to read videos other than HAP.

Product names belong to their owners and are used only to say what softlight
works with. softlight is not affiliated with them.
