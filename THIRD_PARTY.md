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

## NDI (`crates/sl-share`)

softlight can receive and send pictures with NDI® when the user has installed
the NDI runtime. **The runtime is not free software and is not part of
softlight**: it is never shipped nor downloaded by it, and softlight works
without it. Only the names, types and numbers of its functions were taken from
the headers of the NDI SDK, whose own MIT licence covers those files alone:

> Copyright (C) 2023-2026 Vizrt NDI AB. All rights reserved. Permission is
> hereby granted, free of charge, to any person obtaining a copy of this
> software and associated documentation files (the "Software"), to deal in the
> Software without restriction, including without limitation the rights to use,
> copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
> the Software, and to permit persons to whom the Software is furnished to do
> so, subject to the following conditions: The above copyright notice and this
> permission notice shall be included in all copies or substantial portions of
> the Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
> EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
> MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO
> EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES
> OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
> ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
> DEALINGS IN THE SOFTWARE.

NDI® is a registered trademark of Vizrt NDI AB. <https://ndi.video>

## Spout (`crates/sl-share`, Windows)

softlight shares pictures with the other programs of a Windows computer the way
Spout does. It speaks the same protocol with its own code, written after the
sources of the Spout SDK 2.007 (<https://github.com/leadedge/Spout2>); nothing of
the SDK is shipped. Its licence:

> Copyright (c) 2020, Lynn Jarvis All rights reserved.
>
> Redistribution and use in source and binary forms, with or without
> modification, are permitted provided that the following conditions are met:
>
> 1. Redistributions of source code must retain the above copyright notice,
> this list of conditions and the following disclaimer.
>
> 2. Redistributions in binary form must reproduce the above copyright notice,
> this list of conditions and the following disclaimer in the documentation
> and/or other materials provided with the distribution.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
> AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
> IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
> ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
> LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
> CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
> SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
> INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
> CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
> ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
> POSSIBILITY OF SUCH DAMAGE.

## Syphon (`crates/sl-share`, Mac)

The Mac application holds `Syphon.framework`, built unchanged from
<https://github.com/Syphon/Syphon-Framework> by
`packaging/macos/fabriquer-syphon.sh`, which says which version. Its licence:

> Copyright 2010 bangnoise (Tom Butterworth) & vade (Anton Marini). All rights
> reserved.
>
> Redistribution and use in source and binary forms, with or without
> modification, are permitted provided that the following conditions are met:
>
> - Redistributions of source code must retain the above copyright notice,
> this list of conditions and the following disclaimer.
>
> - Redistributions in binary form must reproduce the above copyright notice,
> this list of conditions and the following disclaimer in the documentation
> and/or other materials provided with the distribution.
>
> - Neither the name of the Syphon Project nor the names of its contributors
> may be used to endorse or promote products derived from this software
> without specific prior written permission.
>
> THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
> AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
> IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
> ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDERS BE LIABLE FOR ANY
> DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
> (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
> LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
> ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
> (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
> THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

## Fixture sheets (`crates/sl-library`)

softlight reads the sheets of two other projects. The readers were written in
Rust from their public file formats; **none of their sheets is shipped**. The
user opens the ones they have, and softlight writes them again as GDTF.

- **Open Fixture Library**: <https://open-fixture-library.org>. Copyright (C)
  2017 Florian and Felix Edelmann. MIT licence. Its own JSON format is made for
  its site and may change.
- **QLC+, Q Light Controller Plus** (see above), its `.qxf` definitions. Apache
  License 2.0.

Fixture types are kept as **GDTF** files, an open format (DIN SPEC 15800).
Each pack of the `packs` folder carries its author and licence in its card,
`pack.json`.

## Rust libraries

Listed with their exact versions in `Cargo.lock`; each keeps its own licence.
The interface fonts come with egui (Ubuntu Font Licence, SIL Open Font
Licence).

## Not included

ffmpeg is not shipped with softlight. When it is installed, softlight runs it
as a separate program to read videos other than HAP.

Product names belong to their owners and are used only to say what softlight
works with. softlight is not affiliated with them.
