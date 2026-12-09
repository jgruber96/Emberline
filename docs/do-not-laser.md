# Do not laser

Materials that published sources say not to put under a laser, and why.
Emberline warns when a material's name matches one (brief section 5). The
list itself is data in `crates/ember-core/src/safety.rs`; this document is
where its sources are cited, and a test in that file fails if the two drift
apart.

Every source below was read on 2026-12-08. Each was read twice: once to
build the list, and once more, page by page, to check each statement this
document attributes to it. The second reading changed the first in several
places, which are noted where they matter.

**What the list is not.** It is not a list of what is safe: a name that
matches nothing has not been cleared. It is a warning, not a lock: nothing
in Emberline refuses a job because of it. And it matches names, so it can be
wrong both ways: "PVC-free" in a name still matches PVC, and an unlabelled
offcut matches nothing.

## How the list was made

- **What is on it.** A material is listed when sources from at least two
  different publishers say not to laser it, or to avoid it, and give a
  reason; or, with fewer reasons given, when xTool's own pages say to avoid
  it. Every entry rests on at least two sources from at least two
  publishers.
- **The machine's own page counts for most.** xTool's safety page for the S1
  (`xtool-s1`) is short. It forbids PVC and vinyl, says other materials with
  chlorine give off the same corrosive vapour, says not to process a
  material you cannot identify, names polycarbonate with PVC as materials
  that may release harmful smoke, and says in passing that processing
  plastics is not recommended.
- **Contested entries say so.** Where a reputable source allows what others
  forbid, the entry's note says which. The warning is still shown: the
  person decides.
- **The danger is stated as the sources state it.** Where they name
  different gases for the same material, the one that was measured is used
  (see PVC).
- **Names.** Each entry lists the names it is matched by. They are of three
  kinds: the sources' own names for the material, trade names that a source
  gives, and ordinary synonyms and spellings added so that a name is caught
  however it is written. The third kind is marked.
- **How a name is compared.** As whole words, leniently: capitals,
  punctuation, accents and full-width letters make no difference ("P.V.C."
  is PVC); letters and digits written together are taken apart ("FR4" is
  "FR-4"); a plural matches its singular; and a name of eight letters or
  more matches written as one word or as several ("fibre glass"). A short
  name such as `abs` has to stand as a word of its own. Ethylene-vinyl
  acetate (EVA foam) contains no chlorine and is taken out of a name before
  `vinyl` is looked for.
- **It errs towards warning.** "PVC-free", "non-chlorinated" and a glass
  milk bottle all match. A warning too many is read and dismissed; one too
  few is not noticed.

## The list

### PVC and vinyl

Matched by `pvc`, `vinyl`, `sintra`, `kydex`, `cintra`, `forex`, `komatex`,
`palight`, `celtec` (the sources' names and trade names), and `upvc`,
`cpvc`, `polyvinyl chloride` (synonyms).

Gives off hydrogen chloride, which is toxic to breathe and becomes
hydrochloric acid inside the machine, where it corrodes the optics and
rails.

- `xtool-s1`: do not engrave or cut anything containing PVC or vinyl; they
  can give off corrosive vapour that is extremely harmful to people and can
  damage the machine, damage the warranty does not cover.
- `xtool-plastics`: never. Hydrogen chloride, toxic to breathe, which forms
  hydrochloric acid in the machine and corrodes the lens, mirrors and rails.
  Names Sintra, Kydex, vinyl, faux leather, many signboards and most
  pleather.
- `xtool-materials`: never cut or engrave it; it names chlorine gas, an
  irritant, corrosive to the frame and the laser.
- `thunder`: in its never tier. Gives the trade names Sintra, Forex,
  Komatex, Palight and Celtec for rigid PVC foam board.
- `omtech`: never to be processed; lists it under chlorine with the names
  vinyl and Cintra.
- `mit`: advises prohibiting PVC and other chlorinated thermoplastics,
  because they generate hydrogen chloride and corrode optics.
- `cmu`: lists its emissions as hydrogen chloride, possibly phosgene,
  benzene, and traces of dioxins, furans and PCBs. (This guideline states
  hazards and prohibits no material.)
- `umich`: prohibited; it names chlorine gas, and says it ruins optics,
  corrodes metal and ruins the motion control.
- `ufl`: never to be cut; toxic and corrosive gases.
- `niosh-1997`: measured it. Cutting adhesive-backed PVC with a 25 W laser,
  hydrochloric acid, benzene and vinyl chloride were among the ten largest
  of 39 compounds found, and the residue in the duct was acidic. The study
  identified compounds and did not measure their concentrations.
- `niosh-1999`: laser marking of a PVC card; hydrochloric acid was a major
  constituent and vinyl chloride was detected. Also without concentrations.

Several sources say "chlorine gas" where the two studies that measured
found hydrogen chloride; the entry follows the measurements. One source not
cited for the gas is Trotec's ebook (`trotec`), which lists PVC as
unsuitable but names a different acid for it.

### Artificial leather

Matched by `artificial leather`, `faux leather`, `synthetic leather`,
`pleather` (the sources' names), and `imitation leather`, `leatherette`,
`vegan leather`, `pu leather`, `fake leather` (synonyms).

Much of it is PVC on a fabric backing, and gives off the same corrosive gas
as any other PVC.

- `xtool-leather`: synthetic, faux or artificial leather is usually based on
  PVC or polyurethane and can be laser cut, but the kinds that contain PVC
  or vinyl can release harmful chlorine gas; know what it is made of, and if
  it contains either, use another material.
- `xtool-plastics`: names faux leather and most pleather as PVC.
- `xtool-d1`: the one row of its table that says never cut is PVC, vinyl,
  pleather and artificial leather.
- `xtool-materials`: avoid synthetic leather that contains PVC.
- `thunder`: names faux leather and synthetic leather among things that are
  frequently PVC.
- `trotec`: lists synthetic leather with PVC, within its PVC entry.
- `umich`: its prohibited row is "PVC (Polyvinyl Chloride) artificial
  leather"; elsewhere it allows real leather only, saying pleather emits
  toxic fumes.

It is fine when it holds no PVC, and only its maker can say so.

### Other materials that contain chlorine or another halogen

Matched by `neoprene`, `pvb` (the sources' names), and `polyvinyl butyral`,
`chlorinated`, `halogenated`, `flame retardant`, `fire retardant`
(synonyms and the sources' descriptions).

Gives off corrosive, toxic gases, as PVC does.

- `xtool-s1`: other materials containing chlorine give off the same
  corrosive vapour as PVC.
- `mit`: PVC "and other chlorinated thermoplastics"; as an example of
  reading a safety data sheet, a neoprene sheet lists hydrogen chloride
  among what it decomposes into.
- `ufl`: unacceptable: materials containing halogens, of which it names PVC,
  vinyl, neoprene and Teflon; toxic and corrosive gases.
- `trotec`: unsuitable: materials containing halogens (fluorine, chlorine,
  bromine, iodine, astatine) and PVB; and it cautions about flame-retardant
  materials because of their bromine.
- `omtech`: cannot be used: chlorine, including PVB and PVC; bromine,
  iodine, astatine.

### PTFE (Teflon) and other fluoropolymers

Matched by `ptfe`, `teflon` (the sources' names) and `fluoropolymer`.

Gives off hydrogen fluoride and other fluorine compounds; breathing the
fumes causes polymer fume fever.

- `xtool-plastics`: never. Carbonyl fluoride, hydrogen fluoride, polymer
  fume fever.
- `thunder`: in its never tier. Hydrogen fluoride, which becomes
  hydrofluoric acid on contact with moisture, and perfluoroisobutylene.
- `cmu`: lists its emissions as fluorocarbons and hydrogen fluoride.
- `ufl`: unacceptable, as a halogen-containing material.
- `trotec`: unsuitable.
- `omtech`: cannot be used.

**Contested.** The University of Michigan's guideline (`umich`, not cited
for this entry) puts Teflon among materials permitted with proper
ventilation, as thin sheet, with a warning that poor ventilation can cause
a flu-like illness.

### Polystyrene and polypropylene foam

Matched by `polystyrene`, `styrofoam`, `foam core`, `polypropylene foam`
(the sources' names), and `foamcore`, `foam board` (synonyms).

Catches fire readily and melts rather than cuts: a leading cause of fires in
laser cutters. Polystyrene also gives off styrene.

- `xtool-plastics`: never: polystyrene foam and polypropylene foam ignite
  readily and are a leading cause of laser fires; polystyrene sheet gives
  off styrene.
- `xtool-materials`: not to be cut or engraved: they catch fire quickly and
  melt instead of cutting.
- `xtool-d1`: caution: both melt and easily catch fire.
- `umich`: prohibited: polystyrene foam catches fire and melts and is
  described as the primary cause of laser fires; drops of melted
  polypropylene foam keep burning.
- `ufl`: unacceptable: styrenes, of which it names polystyrene, Styrofoam
  and ABS; toxic styrene gas, highly flammable.
- `mit`: foam core has been involved in fires at MIT and elsewhere.

### ABS

Matched by `abs` (the sources' name) and `acrylonitrile butadiene styrene`.

Gives off hydrogen cyanide and styrene; it melts, leaves a sticky deposit
and tends to catch fire.

- `xtool-plastics`: do not cut it; it melts and ignites and gives off
  hydrogen cyanide and styrene under a CO2 or a diode laser. Its verdict is
  to mark it with an ultraviolet laser only.
- `xtool-d1`: caution: cyanide gas; it melts, is likely to catch fire and
  leaves gooey deposits.
- `umich`: prohibited: cyanide gas; tends to melt; fire risk; gooey
  deposits.
- `ufl`: unacceptable, twice over: as a styrene and as a material that
  gives off hydrogen cyanide.

**Contested.** Thunder Laser (`thunder`) puts ABS among materials that can
be processed with real extraction, and OMTech's page (`omtech`) lists it as
safe to use. Neither is cited for this entry.

### Polycarbonate

Matched by `polycarbonate`, `lexan`, `makrolon` (the sources' names and
trade names).

Cuts very poorly: it discolours, chars and catches fire, and its smoke is
harmful.

- `xtool-s1`: named with PVC as a material that may release harmful smoke.
- `xtool-materials`: not to be cut or engraved: it discolours and is prone
  to catching fire.
- `xtool-d1`: caution: changes colour and catches fire.
- `xtool-plastics`: avoid it on a CO2 laser: it yellows, chars and ignites,
  and gives off benzene and other aromatics. Names Lexan and Makrolon.
- `umich`: prohibited above 1 mm thick: cuts very poorly, discolours,
  catches fire.
- `mit`: cuts poorly and generates soot.
- `cmu`: lists its emissions as benzene, toluene, xylene, cresol and
  polycyclic aromatic hydrocarbons.
- `omtech`: cannot be used; names Lexan.

**Contested.** Thunder Laser (`thunder`) calls it a poor cut rather than a
danger, and xTool's guide for the D1 (`xtool-d1`) also lists thin
polycarbonate as cuttable, with a warning about discolouring and fire.

### HDPE

Matched by `hdpe`, `milk bottle` (the sources' names) and
`high density polyethylene`.

Melts into a sticky mass and catches fire easily.

- `xtool-materials`: not to be cut or engraved: it melts, goes gooey and can
  catch fire.
- `xtool-plastics`: avoid cutting: it melts, gums up and ignites.
- `xtool-d1`: caution: melts and easily catches fire.
- `umich`: prohibited ("HDPE/milk bottle plastic"): catches fire and melts.

**Contested.** OMTech's page (`omtech`) lists HDPE as safe to use. It is not
cited for this entry.

### Fibreglass

Matched by `fiberglass`, `fibreglass` (the sources' names), and
`glass fibre`, `glass fiber` (synonyms), and `gfrp`, `fr 4`, `g 10` (FR-4 and G10), which are
the usual names of glass fibre in epoxy as sheet and circuit board
(synonyms; no source read gives them).

The resin that binds it burns into hazardous fumes, and the glass itself
does not cut.

- `xtool-plastics`: never: composites of glass fibre with epoxy; the epoxy
  burns into hazardous fumes and the glass will not cut.
- `umich`: prohibited: emits fumes; it is glass and epoxy resin.
- `thunder`: resin fumes and an abrasive, irritant glass dust. It puts it
  among materials that can be processed with real extraction, and says thin
  sheet is not worth the trouble.

### Carbon fibre in resin

Matched by `carbon fiber`, `carbon fibre` (the sources' names) and `cfrp`
(a synonym).

The resin or coating gives off noxious fumes.

- `xtool-plastics`: never: carbon fibre composites with epoxy.
- `xtool-materials`: not to be cut or engraved when coated: the coating can
  release toxic gases.
- `xtool-d1`: caution: coated carbon fibre gives off noxious fumes.
- `umich`: prohibited when coated; it permits bare carbon fibre.
- `trotec`: lists carbon fibres as unsuitable.

**Contested.** Thunder Laser (`thunder`, not cited for this entry) puts it
among materials that can be processed with real extraction, noting that its
dust conducts electricity.

### Epoxy and phenolic resins

Matched by `epoxy`, `phenolic` (the sources' names).

Burn into hazardous fumes.

- `trotec`: unsuitable: epoxy or phenolic resins; dusts or gases that
  endanger the user or harm the machine.
- `omtech`: cannot be used: phenolic resins, including forms of epoxy;
  toxic fumes.
- `xtool-plastics`: epoxy burns into hazardous fumes.

### Beryllium oxide and beryllium alloys

Matched by `beryllium` (the sources' name) and `beryllia`.

Its dust and fume cause chronic beryllium disease, a disease of the lungs.

- `thunder`: in its never tier: beryllium and its alloys; the dust and fume
  cause chronic beryllium disease.
- `trotec`: lists beryllium oxide as unsuitable.
- `omtech`: cannot be used: beryllium oxide; toxic fumes.

### Galvanized metal

Matched by `galvanized` (the sources' name) and `galvanised`.

The zinc coating vaporizes into zinc oxide fumes, which cause metal fume
fever.

- `xtool-materials`: not to be cut or engraved: the zinc coating vaporizes
  into hazardous zinc oxide fumes; sprays that galvanize are included.
- `thunder`: in its never tier: zinc oxide fumes cause metal fume fever.

### Chrome-tanned leather

Matched by `chrome tanned` (the sources' name) and `chromium tanned`,
`chrome tan`.

Tanned with chromium salts. The sources that give a reason name
chromium(VI) in the fumes.

- `xtool-leather`: choose vegetable-tanned leather, and avoid chrome-tanned
  leather and leather with unknown coatings. It gives no reason.
- `xtool-materials`: avoid chrome-tanned leather. It gives no reason.
- `trotec`: lists leather with chromium(VI) as unsuitable.
- `thunder`: calls it contested: it cites a 2024 study that found high
  hexavalent chromium with the ventilation off, puts it among materials
  that can be processed with real extraction, and says vegetable-tanned
  leather is the safer choice.

**Contested**, as Thunder Laser says. Leather is one of the five materials
version 1 is for; the built-in material is plain "Leather", which does not
match this entry, and the entry is here so that a person who knows their
leather is chrome-tanned is told.

### Polyurethane

Matched by `polyurethane` (the sources' name).

Gives off hydrogen cyanide and isocyanates.

- `xtool-plastics`: never: polyurethane foam and sheet; hydrogen cyanide
  and isocyanates.
- `ufl`: unacceptable, as a material that gives off hydrogen cyanide.

**xTool's pages disagree.** Its leather guide (`xtool-leather`) says
artificial leather based on polyurethane can be cut.

## Not on the list

- **A material you cannot identify.** `xtool-s1`, `mit` and `ufl` all say not
  to process one. This is the most useful advice in any of the sources and
  the one thing matching a name cannot give; the app should say it once,
  with the list.
- **Mirrors and polished metal.** `xtool-d1` warns against reflective
  materials such as mirrors, because of the reflected beam. That is a danger
  of the surface, not of what the material gives off, and bare metal on the
  infrared module is something the brief supports. It belongs with the
  machine's own safety advice, not here.
- **Nylon and acetal (Delrin).** `xtool-plastics` calls both disputed.
  `ufl` lists nylon as unacceptable (hydrogen cyanide); `mit` allows Delrin
  as thin sheet only; `cmu` lists cyanide and nitrogen oxides for nylon and
  formaldehyde for Delrin; `omtech` lists both as safe.
- **MDF and plywood.** `cmu` lists what burning wood gives off, formaldehyde
  among it. No source read forbids them.
- **Acrylic.** `xtool-s1` calls it extremely flammable when cut, and
  `xtool-d1` notes that a diode's beam mostly passes through the clear
  kind. Acrylic is one of the five materials version 1 is for, and is
  engraved, not cut.
- **Polypropylene and polyethylene other than HDPE**, which `xtool-plastics`
  says to avoid cutting and `omtech` lists as safe.

## Sources

Each was read on 2026-12-08. "Date shown" is the page's own.

| Key | Publisher | Title | Date shown | Address |
|---|---|---|---|---|
| `xtool-s1` | xTool Support Center | S1 Safety First (Important) | Updated Apr 15, 2024 | <https://support.xtool.com/article/1037> |
| `xtool-d1` | xTool Support Center | Safety Guide for xTool D1 Laser Cutting & Engraving | Updated Jul 26, 2023 | <https://support.xtool.com/article/354> |
| `xtool-plastics` | xTool Academy | Laser Engraving Plastic: Safe Plastics, Lasers & Settings | Updated on November 20, 2026 | <https://www.xtool.com/blogs/xtool-academy/laser-cutting-engraving-plastic> |
| `xtool-materials` | xTool Academy | The Complete Laser Cutting Materials List | Updated on November 05, 2026 | <https://www.xtool.com/blogs/xtool-academy/laser-cutting-materials-list> |
| `xtool-leather` | xTool Academy | Laser Cutting Leather: Your Complete Guide | Updated on November 21, 2026 | <https://www.xtool.com/blogs/xtool-academy/laser-cutting-leather> |
| `trotec` | Trotec Laser | Laser Technology in education | Issue 09/2025 | <https://www.troteclaser.com/static/ebook/2025-09-eBook-education-EN.pdf> |
| `thunder` | Thunder Laser USA | Which Materials Are Not Suitable for Laser Cutting and Engraving? | Published March 31, 2026; updated September 13, 2026 | <https://www.thunderlaserusa.com/blog/which-materials-are-not-suitable-for-laser-cutting-and-engraving> |
| `omtech` | OMTech Help Center | K40+ Desktop Laser: Safety First | none | <https://support.omtech.com/hc/en-us/articles/39395976026137-K40-Desktop-Laser-Safety-First> |
| `cmu` | Carnegie Mellon University, Environmental Health and Safety | Laser Cutter Safety - Guideline | Revision 12, 11/09/2026 | <https://www.cmu.edu/ehs/Guidelines/ehs-guideline-laser-cutter-safety-v.11.pdf> |
| `mit` | Massachusetts Institute of Technology, Environment, Health and Safety | Laser Cutter Safety Guidance | January 8, 2024 | <https://ehs.mit.edu/wp-content/uploads/MITEHS_Laser_Cutter_Guidance.pdf> |
| `umich` | University of Michigan, Environment, Health and Safety | Makerspace Guideline | Revised 08/03/21 | <https://ehs.umich.edu/wp-content/uploads/2018/09/MakerspaceGuideline.pdf> |
| `ufl` | University of Florida, Environmental Health and Safety | Laser Cutter Materials | none | <https://www.ehs.ufl.edu/wp-content/uploads/2021/06/Laser-Cutter-Materials.pdf> |
| `niosh-1997` | National Institute for Occupational Safety and Health (Kiefer and Moss, Journal of Laser Applications 9(1)) | Laser Generated Air Contaminants Released During Laser Cutting of Fabrics and Polymers | February 1997 | <https://stacks.cdc.gov/view/cdc/189415> |
| `niosh-1999` | National Institute for Occupational Safety and Health | Health Hazard Evaluation Report HETA 99-0109-2754 | October 1999 | <https://stacks.cdc.gov/view/cdc/170986> |

Notes on the sources:

- The lists of other laser makers and of the universities are written for
  CO2 lasers. `xtool-s1` and `xtool-d1` are xTool's own, for its diode
  machines. None of the pages read gives a list for the S1's infrared
  module.
- `xtool-d1` is a table of materials to be careful with. Only its PVC row
  says never.
- `cmu` and `mit` state hazards and advise; neither is a list of banned
  materials. `umich` and `ufl` are such lists.
- `omtech`'s page forbids some plastics and, in the same page, lists others
  as safe that most sources forbid (ABS, HDPE). It is cited only for what it
  forbids, and named wherever it disagrees.
- `xtool-plastics` was updated in November 2026 and, when read, still held
  some unfinished placeholder text; what it says about each material was
  complete.
- Looked for and not usable: the ATX Hackerspace materials page that many of
  these lists derive from could not be reached, and no government page was
  found that lists materials not to laser, as distinct from measuring what
  they give off.

## Changing the list

Add or change an entry in `crates/ember-core/src/safety.rs` and its section
here in the same commit, with the page it rests on read at the time and its
date recorded. The test `the_document_cites_every_source_and_names_every_entry`
holds the two together.
