# The bundled fonts

Seven font families that ship inside Emberline, so that a name set on Windows
comes out the same on a Mac (brief section 4.3). **Every one is under the SIL
Open Font License, version 1.1, and no font under any other licence may be
added here.** Each family's folder holds the font file exactly as it was
published and the licence text that came with it (`OFL.txt`).

The owner approved this set, and its download, on 2026-12-09.

## Where they came from

All seven were taken on 2026-12-09 from Google's font repository,
<https://github.com/google/fonts>, at commit
`1179807583d55291a13604e30b6affd988d08bb4` (2026-12-07), from the folder
`ofl/<family>/`. That repository's `ofl/` tree holds only fonts under the
Open Font License, and each family's `METADATA.pb` there says `license: "OFL"`
and names the designer's own repository and the commit the file was built
from, which is the "Upstream" column below.

The files are byte for byte what that commit holds: not subset, not renamed,
not converted. `src/bundled.rs` holds each file's SHA-256, and a test fails
if a file here stops matching it.

| Family | For | File | Bytes | Designer | Upstream |
|---|---|---|---|---|---|
| Montserrat | sans serif; weights 100 to 900 | `montserrat/Montserrat[wght].ttf` | 744 936 | Julieta Ulanovsky, Sol Matas, Juan Pablo del Peral, Jacques Le Bailly | <https://github.com/JulietaUla/Montserrat> at `cc8daf2e7085006b9c112542fc82b58afc13521d` |
| Libre Baskerville | serif; weights 400 to 700 | `librebaskerville/LibreBaskerville[wght].ttf` | 171 900 | Impallari Type | <https://github.com/impallari/Libre-Baskerville> at `d20160cfa0ac4c532327f85b3ca4054acf92ed38` |
| Bebas Neue | condensed display capitals | `bebasneue/BebasNeue-Regular.ttf` | 61 400 | Ryoichi Tsunekawa | <https://github.com/googlefonts/Bebas-Neue> at `686d14af640c17af3691c597778f121d840d9051` |
| Alfa Slab One | heavy slab serif | `alfaslabone/AlfaSlabOne-Regular.ttf` | 97 376 | JM Solé | <https://github.com/googlefonts/alfaslabone> at `b49726a15e80546c1faa6a616c1070c6de8b86be` |
| Great Vibes | formal script | `greatvibes/GreatVibes-Regular.ttf` | 457 588 | Robert Leuschke | <https://github.com/googlefonts/great-vibes> at `f95eb967a3414e5accd65f4fa653c47f607654fa` |
| Pacifico | brush script | `pacifico/Pacifico-Regular.ttf` | 329 380 | Vernon Adams, Jacques Le Bailly, Botjo Nikoltchev, Ani Petrova | <https://github.com/googlefonts/Pacifico> at `aff5d08efd4883cd58a660b4b688a73edcea3d92` |
| Cinzel | inscription capitals, for monograms; weights 400 to 900 | `cinzel/Cinzel[wght].ttf` | 125 468 | Natanael Gama | <https://github.com/googlefonts/Cinzel> at `8271e162a7c6064ff1e539ba86011b16b6a6184f` |

## Each licence

The copyright line is the first line of the family's `OFL.txt`, quoted as it
stands. The whole licence is in that file.

| Family | Licence | Copyright, as its `OFL.txt` states it | SHA-256 of the font file |
|---|---|---|---|
| Montserrat | SIL OFL 1.1 | Copyright 2024 The Montserrat.Git Project Authors (https://github.com/JulietaUla/Montserrat.git) | `0f7b311b2f3279e4eef9b2f968bcdbab6e28f4daeb1f049f4f278a902bcd82f7` |
| Libre Baskerville | SIL OFL 1.1 | Copyright 2012 The Libre Baskerville Project Authors (https://github.com/impallari/Libre-Baskerville) with Reserved Font Name Libre Baskerville. | `05a95421961341c5b2556285e8415df9db27dab4f4abe22b446b3c6a8b916c5d` |
| Bebas Neue | SIL OFL 1.1 | Copyright © 2010 by Dharma Type. | `08e4623805102d819f58601e46e345648846075e363b2ceb23313c2d1c83ec73` |
| Alfa Slab One | SIL OFL 1.1 | Copyright 2016 The Alfa Slab One Project Authors (http://www.jmsole.cl \| info@jmsole.cl), with Reserved Font Name "Alfa Slab". | `28664afa698a3393bd5a29eec750230a0645c5301d62200e5f2d3a027fb2299d` |
| Great Vibes | SIL OFL 1.1 | Copyright 2015 The Great Vibes Pro Project Authors (https://github.com/googlefonts/great-vibes) | `8d509802186f1b51572531ecf313e8098f9a5bfdfaca93f0c9b34467f9982d15` |
| Pacifico | SIL OFL 1.1 | Copyright 2018 The Pacifico Project Authors (https://github.com/googlefonts/Pacifico) | `5b6c0d5334a7bf77dea52b975c5a0c408878c0f7115ed5b6fb151f634b7bf701` |
| Cinzel | SIL OFL 1.1 | Copyright 2020 The Cinzel Project Authors (https://github.com/NDISCOVER/Cinzel) | `f4d83d34d1f6c741193e4acf4b3dff9531e5a67b6aa65228d00a7db72a4e0f34` |

## What the licence asks of Emberline

The Open Font License lets the fonts be bundled and redistributed with
software, sold or not, on these conditions:

- **The copyright notice and the licence travel with every copy.** That is
  why `OFL.txt` sits beside each font here, why the engine carries each text
  inside it (`ember_text::bundled`, so the command line and the app can show
  it), and why the installer must ship them: `PLAN.md` carries that to
  Phase 2.
- **The fonts are not sold by themselves.** Emberline does not.
- **A changed font may not keep a Reserved Font Name.** Two of these have
  one (Libre Baskerville, and "Alfa Slab"). Emberline changes no font file;
  if one is ever subset or converted, it must be renamed or the reservation
  checked first.
- **Artwork made with a font is not covered by the licence.** A name set in
  Pacifico and engraved on a tumbler is the owner's own.

## Adding or replacing a font

1. Only under the SIL Open Font License. Read the licence file that comes
   with the font itself, not a listing that describes it.
2. Take the file unchanged, with its licence text, from the publisher's own
   repository or Google's, and write down the commit.
3. Add it to the two tables above and to `src/bundled.rs` with its SHA-256.
4. Ask the owner first: the set is small on purpose, and every font is two
   megabytes or less of every copy of the app.
