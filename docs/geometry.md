# Geometry

How Emberline puts a design on an object: the maths behind `ember-geom`,
derived step by step, with worked examples. The tests of `ember-geom` check
the code against the examples here, figure for figure; if a formula changes,
the example and its test change with it.

Facts about xTool's machine and software are in
[`xtool-facts.md`](xtool-facts.md), each with its source. Where this document
leans on one, it says so.

Contents:

1. [The two pages](#1-the-two-pages)
2. [The canvas and the object](#2-the-canvas-and-the-object)
3. [A cylinder: the wrap](#3-a-cylinder-the-wrap)
4. [The cone](#4-the-cone)
5. [A design on a cone](#5-a-design-on-a-cone)
6. [What the rotary does](#6-what-the-rotary-does)
7. [The compensation](#7-the-compensation)
8. [Tilt](#8-tilt)
9. [Focus](#9-focus)
10. [The warp in full](#10-the-warp-in-full)
11. [Vector artwork](#11-vector-artwork)
12. [A flat piece on the bed](#12-a-flat-piece-on-the-bed)
13. [Does it fit?](#13-does-it-fit)
14. [Which rotary mode?](#14-which-rotary-mode)
15. [What is assumed, and what to measure](#15-what-is-assumed-and-what-to-measure)

Symbols used throughout, all lengths in millimetres:

| Symbol | Meaning |
|---|---|
| `W`, `Hd` | width and height of the design |
| `x`, `y` | a point of the design: `x` from its left edge, `y` down from its top edge |
| `D`, `r` | a diameter and a radius of the object |
| `Dt`, `Db`, `H` | a tapered tumbler's top diameter, bottom diameter, and the height between them along its axis |
| `L` | the length of the tumbler's side between those two diameters |
| `α` | the half-angle: how far the side leans from the axis |
| `t` | how far the top edge of the design is below the top edge of the tumbler, along its side |
| `s` | a distance down the side from the top edge; a row of the design is at `s = t + y` |
| `Rref` | the reference radius; `Dref` is twice it |
| `k` | the scale of a row: how much wider or narrower it is drawn than it engraves |
| `σ` | the tilt of the surface under the laser, from level |

---

## 1. The two pages

`ember_core::warp::Warp` (decision 21) speaks of two pages, both in
millimetres with the origin at the top-left corner, `x` to the right and `y`
down:

- the **design**: the artwork as it should look on the object, flat and
  undistorted;
- the **output**: the artwork as the machine is given it, in the file xTool
  Studio opens.

On a round object the design's width runs round it and its height runs down
its side, from the top of the design towards the bottom of the object as it
stands upright. Everything in the design is measured **on the surface**: a
millimetre of the design is a millimetre of a tape measure laid on the
object.

A flat job has one page. Its warp is `ember_core::warp::Identity`, and
nothing below sections 2 to 11 applies to it.

## 2. The canvas and the object

On the rotary the object lies on its side. The laser's head moves along the
object, and the rotary turns the object under it.

What xTool documents (`xtool-facts.md`, "The rotary on the S1"):

- the rotary lies with its long edges parallel to the front and rear of the
  machine, so the object's axis runs left and right, along the machine's X;
- the rotary is driven in place of the machine's Y: in LightBurn the S1's
  rotary axis is "Y Axis", and for other software xTool has the rotary's
  cable take the place of the Y motor's;
- the motor faces the machine's top-right corner, and only then is an
  engraving neither mirrored nor flipped;
- xTool's own drawing of a pattern corrected for a cone shows the correction
  applied up and down the pattern, with the cone's axis running left and
  right.

From these: **the canvas's X runs along the object and its Y runs round
it.** No page of xTool's says so in a sentence. It follows from all four,
and the last is xTool's own picture of it, but it is an inference until an
engraving confirms it (section 15).

Two consequences.

**The output is turned.** A design that stands upright on a tumbler lies on
its side on the canvas. Emberline turns the output itself, so that the file
goes onto the canvas as it is and nothing has to be rotated in Studio. For a
raster this matters: a row of the output is then one pass of the laser along
the object, and one step of the rotary separates it from the next.

**Which way it is turned depends on which end the object's top is at.** With
the rotary placed as xTool documents, what is on the canvas is what is seen
on the object from the front of the machine, unmirrored. So if the top of
the object is at the right-hand end of the rotary, the top of the design
must point right on the canvas: a quarter turn clockwise. If it is at the
left-hand end, a quarter turn anticlockwise. On the S1 the motor, and with
it the chuck, is at the right.

A turn of a page `Wo` wide and `Ho` high takes the point `(ox, oy)` to:

| Turn | Top of the design points | Lands at | Page becomes |
|---|---|---|---|
| none | up | `(ox, oy)` | `Wo × Ho` |
| a quarter clockwise | right | `(Ho − oy, ox)` | `Ho × Wo` |
| a half | down | `(Wo − ox, Ho − oy)` | `Wo × Ho` |
| a quarter anticlockwise | left | `(oy, Wo − ox)` | `Ho × Wo` |

A turn never mirrors: it keeps every length, and what ran clockwise still
runs clockwise. `ember_geom::Turn` has all four, so that a machine whose
rotary lies the other way can be served by "none" or "a half"; for the S1
only the two quarter turns make sense.

## 3. A cylinder: the wrap

A cylinder `D` across is `π D` round. A design `W` wide covers

```
wrap = W / (π D)          as a fraction of the way round
     = 360° × W / (π D)   as an angle
```

A design meant to be seen from one side should cover well under half the
object, or its edges disappear round the sides. Emberline warns past a
configurable share, 40 percent unless told otherwise (brief section 4.4).
The widest design within the limit is `limit × π D`. A design of 100 percent
or more would meet itself, and is refused.

**The handle.** A handle is a strip of the surface that the laser cannot
reach and the design must stay off. It is described by where its middle is,
as an angle `φ` round the object from the design's centre line (180° for a
handle opposite the design), and by how wide a strip to keep clear, `w`,
measured round the surface. The distance round the surface from the design's
centre line to the handle's middle, going the shorter way, is
`φ' × π D / 360`, where `φ'` is `φ` brought into 0° to 180°. The design
reaches `W / 2` towards it and the strip reaches `w / 2` back, so

```
clearance = φ' × π D / 360 − W / 2 − w / 2
```

is the gap between them on the nearer side, and the gap on the other side is
larger. A clearance below zero means the design reaches into the strip. The
widest design that stays off the handle is `2 × (φ' × π D / 360 − w / 2)`.

### Worked example 1: a cylinder 88 mm across

| | |
|---|---|
| Round the cylinder | `π × 88 = 276.4602 mm` |
| A design 100 mm wide wraps | `100 / 276.4602 = 36.17 %`, which is `130.22°` |
| Widest design at 40 percent | `0.4 × 276.4602 = 110.584 mm` |
| A design 120 mm wide wraps | `43.41 %`: past the limit, a warning |
| Handle opposite the design, 40 mm strip, design 100 mm wide | half-way round is `138.2301 mm`; clearance `138.2301 − 50 − 20 = 68.230 mm` |
| Widest design that stays off that handle | `2 × (138.2301 − 20) = 236.460 mm` |

## 4. The cone

A tapered tumbler is a cone with its point cut off. Cut it along its axis:
the side, the height and the difference of the two radii make a right
triangle.

```
        Dt/2
      |------\
      |       \
    H |        \  L       L = √( H² + (Dt/2 − Db/2)² )
      |         \
      |----------\        sin α = |Dt − Db| / (2 L)
          Db/2            cos α = H / L        tan α = |Dt − Db| / (2 H)
```

The radius changes steadily along the side, so at a distance `s` down the
side from the top edge

```
r(s) = Dt/2 + (Db/2 − Dt/2) × s / L
```

`ObjectShape::Tapered` gives the height along the axis, because that is what
callipers and a ruler measure. Everything on the design is measured along
the side, so `L` and `s` are what the maths uses. For a tumbler the two
differ little (0.18 percent in the example below), but a warp that is right
to a tenth of a pixel cannot ignore it.

Past either end of the tapered section `r(s)` is carried on in a straight
line. A design that overhangs the section is still drawn, with a warning
that the object's real shape there is not known. Where `r(s)` would reach
zero the cone has closed and there is no surface; a design that reaches that
far is refused.

## 5. A design on a cone

A flat design cannot be laid on a cone with every line where it was. There
are two reasonable ways to place it, and they differ.

**Rows on circles (what Emberline does).** Each row of the design lies on a
circle round the tumbler, parallel to its rim. Along a row, `x` is the true
distance round the surface. Down the centre line of the design, `y` is the
true distance along the side. So a line of text stays level with the rim at
every height, which is how a printed tumbler wrap looks and what the brief
describes ("pre-scale each row").

What it costs: away from the centre line, the design is sheared a little.
The circles are smaller where the tumbler is narrower, so a line that is
straight down the design at a distance `a` from the centre line leans from
the tumbler's side by the angle

```
shear = a × sin α / r        (in radians)
```

It is zero on the centre line and largest at the design's left and right
edges. Areas are unchanged, widths are true on every row, and heights are
true on the centre line. For the tumbler of example 2 and a design 80 mm
wide, the shear at the edges is 3.5°.

**As a sticker (not built).** A cone unrolls flat, so a design can be laid
on it like a decal, with no distortion at all. Its rows then curve away from
the rim: on the same tumbler the ends of an 80 mm line sit 1.2 mm off the
circle through its middle. Text set that way looks crooked against the rim,
which is why wrap templates are drawn the first way. It is noted here as the
alternative that was weighed; nothing in version 1 offers it.

## 6. What the rotary does

The control software holds a distance `v` on the canvas, measured round the
object. The rotary turns that distance into an angle, and how it does so
depends on the mode.

**Chuck.** The object is gripped and turned about its axis. Studio asks for
the object's diameter or perimeter and turns the object through the angle
that would move a surface of that diameter by `v`:

```
θ = v / Rref          with  Rref = (the diameter typed into Studio) / 2
```

xTool's own figures say the same: for other software it gives the chuck's
resolution as 12 800 steps divided by the circumference of the object. Every
row of the object turns through the same angle, so a row of radius `r` moves
its surface by

```
a = θ × r = v × r / Rref
```

Where the object is wider than the reference it moves further than the
canvas says, and the engraving is stretched; where it is narrower, squeezed.
On a cone a square comes out as a trapezium, which is how xTool describes it
too ("Tips for using the L-shaped module of RA2 Pro").

**Roller.** The object lies on two driven rollers, whose surface moves by
`v`. Nothing is typed in. Where the object touches the rollers its surface
moves with them, so the object turns through `θ = v / r_drive`, where
`r_drive` is its radius at the place the rollers drive it. Every other row
moves by `v × r / r_drive`.

The brief's "surface travel is constant" is exactly true for a cylinder,
where every row has the radius at which it is driven. A cone is driven at
one radius and is wrong at every other, by the same rule as in the chuck.
So **the two modes have the same maths, with `Rref` meaning the radius typed
in for the chuck and the radius of the drive for the rollers**:

```
a = v × r / Rref
```

What differs is how well `Rref` is known. In the chuck it is the number on
the screen. On the rollers it is wherever the object happens to grip:

- lying on the rollers along its whole side, a cone slips everywhere but at
  one radius. If the pressure is even along the side, the turning forces
  balance when the rollers drive it at `r_drive = √((r1² + r2²) / 2)`, the
  root mean square of the radii at the two ends of the part that rests on
  them. Emberline uses that, and says it is an estimate;
- levelled, with the narrow end raised on the support module, it touches
  the rollers only at its wide end, and `r_drive` is the radius there.

That uncertainty, and the way a cone creeps along rollers as it turns, is
why the advisor (section 14) prefers the chuck for anything tapered.

## 7. The compensation

To engrave a point at the distance `a` round the surface from the centre
line, on a row of radius `r`, the output must hold it at

```
v = a × Rref / r
```

from the centre line. Each row of the design is therefore drawn wider or
narrower about the centre line by the **scale**

```
k(y) = Rref / r(t + y)
```

which is the brief's "reference diameter divided by local diameter". The
output is as wide as its widest row, `Wo = W × Rref / r_min`, where `r_min`
is the smallest radius under the design, and every other row is centred in
it. The design becomes a symmetrical trapezium, very nearly: the scale goes
as one over the radius, not in a straight line, so its two sides bow inwards
a little (by 0.05 mm at most on the cup of example 3). xTool's own remedy
draws them straight.

**Which diameter is the reference.** In the chuck it is Emberline's to
choose, because the owner types in whatever the job sheet says. Emberline
takes the diameter under the middle row of the design: the scale is then 1
at the middle, the output is as near to the design as it can be, and the
laser's lines are spread as evenly as the taper allows (below). It is also
what xTool asks for where its own software corrects a taper: "the diameter
or circumference at the engraving position". Any other diameter can be given
instead, such as one already measured and typed in.

**The laser's lines are not evenly spaced on a taper.** The output is turned
(section 2), so the laser's passes run along the object and the rotary steps
between them. A step is an angle, so on the surface two passes are

```
line interval × r / Rref
```

apart: further apart where the object is wide, closer where it is narrow.
Nothing in the artwork can change that; it is how a cone turns. The report
states the range, so that it is no surprise when the narrow end comes out
darker. With the middle row as the reference the spread is as small either
way as it can be.

### Worked example 2: a tumbler 88 mm across the top, 70 mm across the bottom, 150 mm tall

A design 80 mm wide and 100 mm tall, with its top edge 25 mm below the
tumbler's top edge, in the chuck.

| | |
|---|---|
| Side | `L = √(150² + 9²) = √22581 = 150.2698 mm` |
| Half-angle | `sin α = 9 / 150.2698 = 0.0598923`, `cos α = 0.9982048`, `α = 3.4336°` |
| Radius down the side | `r(s) = 44 − 9 s / 150.2698` |
| Under the top row, `s = 25` | `r = 42.5027`, diameter `85.0054 mm` |
| Under the middle row, `s = 75` | `r = 39.5081`, diameter `79.0162 mm` |
| Under the bottom row, `s = 125` | `r = 36.5135`, diameter `73.0269 mm` |
| Reference: the middle row | `Dref = 79.0162 mm`, perimeter `248.2366 mm`: the figure to type into Studio |
| Scale of the top row | `79.0162 / 85.0054 = 0.929543`: drawn `74.3634 mm` wide |
| Scale of the bottom row | `79.0162 / 73.0269 = 1.082014`: drawn `86.5611 mm` wide, the width of the output |
| Wrap | `29.96 %` (`107.84°`) on the top row, `34.87 %` (`125.53°`) on the bottom row |
| Spacing of the laser's lines | from `0.9242` of the line interval at the bottom row to `1.0758` at the top |
| Shear at the left and right edges | `40 × 0.0598923 / 39.5081 = 0.0606` radians, `3.47°` |

The point 10 mm from the left edge and 30 mm down the design is on the row
at `s = 55`, where `r = 40.7059` and `k = 0.970573`. It is drawn
`(10 − 40) × 0.970573 = −29.1172 mm` from the centre line of the output,
which is at `86.5611 / 2 = 43.2806`: at `ox = 14.1634`. Section 8 gives its
other coordinate.

### Worked example 3: a cup whose figures come out exactly

A cup 87 mm across the top, 70 mm across the bottom and 72 mm tall has a
side of exactly 72.5 mm, because 17, 144 and 145 are the sides of a right
triangle (halved: 8.5, 72 and 72.5). Its diameter falls by 3.4 mm for every
14.5 mm down the side: 87, 83.6, 80.2, 76.8, 73.4, 70.

A design 60 mm wide and 29 mm tall, 14.5 mm below the top edge, in the
chuck:

| | |
|---|---|
| Half-angle | `sin α = 17/145`, `cos α = 144/145`, `α = 6.7329°` |
| Diameters under the top, middle and bottom rows | `83.6`, `80.2`, `76.8 mm` |
| Reference | `80.2 mm` |
| Scale of the top row | `80.2 / 83.6 = 401/418 = 0.959330`: drawn `57.5598 mm` wide |
| Scale of the bottom row | `80.2 / 76.8 = 401/384 = 1.044271`: drawn `62.65625 mm` wide |
| The top-left corner of the design | at `ox = 62.65625 / 2 − 30 × 401/418 = 2.548221` |

## 8. Tilt

The laser's head travels level. The surface under it, the top line of the
object, may not be level, and then two things follow: the head covers more
of the surface than it travels, and the focus drifts (section 9).

Call the tilt of the surface under the laser `σ`. A distance `u` travelled
by the head is `u / cos σ` on the surface, so the length of the design along
the object is drawn shorter:

```
oy = y × cos σ
```

How large `σ` is depends on how the object is held.

**Level.** If the surface under the laser has been levelled, `σ = 0`. In
the chuck that takes the L-shaped module, which tilts the chuck; on the
rollers it takes the support module under the narrow end. xTool supplies a
mini level for the purpose.

**In the chuck, not levelled.** The axis is level, so the top line of a cone
leans by its half-angle: `σ = α`. From one end of the tapered section to the
other the surface drops by `L sin α`, which is the difference of the two
radii.

**On a flat surface.** A cone lying on a table rests on one line of its
side. Its axis leans by `α` and its top line by twice that: `σ = 2α`, and
the top drops by `L sin 2α` from end to end. Rollers hold the object in a
cradle, not on a table, and the cradle makes it worse (below). So `2α` is
**the least a cone can be tilted on rollers**, and what Emberline reports
when the rollers have not been measured.

**On the rollers.** Two rollers of radius `ρ`, their axes level and `2c`
apart. A round section of radius `r` resting on them has its centre

```
h(r) = √( (r + ρ)² − c² )
```

above the rollers' axes: the centre is `r + ρ` from each roller's axis, and
`c` to one side of it. (A section with `r + ρ ≤ c` falls between the
rollers.) Take the two ends of the tapered section to rest on the rollers,
each as a circle of its own radius. Their centres are `H` apart along the
axis and `h(r_wide) − h(r_narrow)` apart in height, so the axis leans by

```
sin τ = ( h(r_wide) − h(r_narrow) ) / H
```

and the top line by `σ = τ + α`.

This treats each end as a circle standing upright, which it is not quite:
the object is tilted, so the upright section through it is very slightly an
ellipse. The error is of the order of `α²`, a fraction of a percent for a
tumbler, and far less than the rollers can be measured to. It also takes the
object to touch the rollers along its length. A rigid cone would touch a
rigid roller at a point; the difference from touching all along is a few
hundredths of a millimetre, which the rollers' rubber takes up.

`h` grows faster than `r` (its slope is `(r + ρ) / h`, which is more than
1), so the wide end stands higher in the cradle than the difference of the
radii alone would put it: the tilt on rollers is always more than on a
table, as said above.

**To level it.** Raise the narrow end until the top line is level. Measured
at the narrow end of the tapered section, that is a rise of `L sin σ`, the
drop of the top line as it stands. Once level, the underside of the narrow
end is `L sin 2α` higher than the underside of the wide end, whatever holds
it.

### Worked example 4: the tumbler of example 2, tilted

In the chuck, axis level:

| | |
|---|---|
| Tilt of the surface | `σ = α = 3.4336°` |
| Drop of the surface over the tapered section | `150.2698 × 0.0598923 = 9.000 mm` |
| The design's 100 mm is drawn | `100 × 0.9982048 = 99.8205 mm` long |
| The point of example 2, 30 mm down | `oy = 30 × 0.9982048 = 29.9461` |

So the output, before it is turned, is `86.5611 × 99.8205 mm`, and the point
is at `(14.1634, 29.9461)`. With the tumbler's top at the right of the
rotary the output is turned a quarter clockwise: the page becomes
`99.8205 × 86.5611 mm` and the point lands at
`(99.8205 − 29.9461, 14.1634) = (69.8743, 14.1634)`. With its top at the
left, at `(29.9461, 86.5611 − 14.1634) = (29.9461, 72.3978)`.

On a flat surface: `σ = 2α = 6.8673°`, and the top drops by
`150.2698 × sin 6.8673° = 17.968 mm` from end to end.

On rollers, taking for the sake of the sum rollers 20 mm across with their
axes 50 mm apart (`ρ = 10`, `c = 25`; these are not the RA2's figures, which
have to be measured):

| | |
|---|---|
| Wide end, `r = 44` | `h = √(54² − 25²) = √2291 = 47.8644` |
| Narrow end, `r = 35` | `h = √(45² − 25²) = √1400 = 37.4166` |
| Axis | `sin τ = (47.8644 − 37.4166) / 150 = 0.0696521`, `τ = 3.9940°` |
| Surface | `σ = 3.9940° + 3.4336° = 7.4276°` |
| Drop of the top line, and the rise that levels it | `150.2698 × sin 7.4276° = 19.426 mm` |
| Once level, the underside of the narrow end is higher by | `150.2698 × sin 6.8673° = 17.968 mm` |

A second case in which every figure is exact: a cup 82 mm across the top,
60 mm across the bottom and 60 mm tall has a side of 61 mm (11, 60, 61). On
rollers 20 mm across with axes 48 mm apart, `h(41) = √(51² − 24²) = 45` and
`h(30) = √(40² − 24²) = 32`, so `sin τ = 13/60`.

## 9. Focus

The S1 focuses once, where the owner measures, and holds that height. Over a
surface tilted by `σ` the surface rises or falls by

```
span = Hd × sin σ
```

from the top row of the design to the bottom. Focused at the middle row, the
laser is out of focus by at most half of that at either end.

xTool states a depth of focus for its modules, the range of heights over
which a material "can be processed" (`xtool-facts.md`, "Depth of focus"):
about 4 mm to 6 mm for its blue diode modules, and for the infrared module
either 1 mm or 3.6 mm depending on the page. Emberline warns when the span
across the design is more than the depth of focus of the module in use,
taking the smaller published figure each time: **4 mm for a blue module, 1 mm
for the infrared one**. The figure can be set to anything else. A span
within it is still reported: sharpness falls off before marking stops.

For example 2 in the chuck with its axis level, the span over the design's
100 mm is `100 × 0.0598923 = 5.989 mm`, 3.0 mm either side of the middle:
more than 4 mm, so Emberline warns and says how to level it. The same
tumbler with a design 50 mm tall has a span of 2.995 mm and passes. For
example 3, the span is `29 × 17/145 = 3.4 mm` exactly.

A cylinder is level in both modes, and a levelled cone has no span.

## 10. The warp in full

Putting sections 5 to 8 together. The numbers the warp is made from:

| | |
|---|---|
| `W`, `Hd` | the design |
| `r_top = r(t)`, `r_bot = r(t + Hd)` | the object's radius under the design's top and bottom rows |
| `Rref` | the reference radius |
| `cos σ` | the cosine of the surface's tilt |
| the turn | section 2 |

With `r(y) = r_top + (r_bot − r_top) × y / Hd` and `k(y) = Rref / r(y)`:

```
Wo = W × Rref / min(r_top, r_bot)        Ho = Hd × cos σ

design → output, before the turn:
    ox = Wo / 2 + (x − W / 2) × k(y)
    oy = y × cos σ

output → design, after undoing the turn:
    y = oy / cos σ
    x = W / 2 + (ox − Wo / 2) / k(y)
```

then the turn of section 2. Each direction is a closed formula and the exact
inverse of the other, so the round trip of brief section 7 ("within a tenth
of a pixel") holds to the limits of the arithmetic: the tests find it within
a millionth of a millionth of a millimetre.

Properties the tests hold it to:

- every point of the design lands within the output page;
- nothing folds: a point further right or further down in the design is
  further right or further down in the output before the turn;
- the corners of the output beside the narrow rows hold nothing of the
  design: `design_point` there returns an `x` outside `0..W`, which whoever
  makes a raster leaves blank;
- on a cylinder with its own diameter as the reference, `k` is exactly 1 on
  every row and the warp is the turn and nothing else, to the last bit; not
  turned, it is the identity and says so;
- both directions answer for any point and never fail. Where the cone has
  closed, the answer is not a finite point, which the trait says to treat as
  blank.

A test also checks the warp against the machine, not against itself. It
places the design on the cone in three dimensions (rows on circles, true
distances round them), then separately works out where the laser strikes for
a point of the output (the object turned by `v / Rref`, the head moved along
a top line tilted by `σ`), and asks that the two agree.

## 11. Vector artwork

A raster is warped by `ember-photo`, which asks `design_point` for the
centre of each output pixel. Vector artwork is warped here,
`ember_geom::vector::warp_art`, through `output_point`, and works with any
warp, not only this crate's.

Moving only the points that define a path is not enough. A straight line of
the design is, in general, a curve in the output: only the rows and the
centre line of a tapered design stay straight, and even its side edges bend
a little. And a Bézier curve's control points do not go where its curve
goes. So each segment is followed along its length:

1. **If the warp treats the segment as a straight-ruled map does** (a turn,
   an even scaling, a row of a tapered design), moving its defining points
   is exact. This is tried first and kept when the result agrees with the
   true curve to within a millionth of a micrometre. A cylinder's artwork
   therefore comes out as the same paths, turned, with not a node added.
2. **Otherwise the segment is fitted with cubic curves.** A piece of the
   true curve is replaced by the cubic that has the same end points and the
   same direction and speed at both ends, the direction found by moving a
   ten-thousandth of a millimetre along the path through the warp. The cubic
   is compared with the true curve at seven places between its ends; if any
   is further off than the tolerance, the piece is halved and each half
   fitted again.

The error of such a fit falls with the fourth power of the length of the
piece, so halving a piece makes it sixteen times closer. Small shapes, such
as the letters of a name, keep the nodes they had. A curve that sweeps
across much of a tapered design takes more: a circle 70 mm across on the
tumbler of example 2, four curves in the design, is 8 curves within a tenth
of a millimetre and 32 within half a micrometre. Where two segments of the
design met smoothly, their warped pieces meet smoothly: both take their
direction at the join from the same calculation.

The tolerance is half a micrometre unless told otherwise. That is far below
anything a laser can show; it is chosen so that what is fitted can be
written in a file's four decimals without loss, and so that artwork touching
the edge of its page stays within the page as `VectorArt::validate` measures
it. For the same reason a piece that strays outside the output page by more
than that is halved again whatever the tolerance asked for.

A closed contour whose last point is not its first is closed in the design
by a straight line. That line is warped like any other, since the straight
line that would close the warped contour is not the same curve.

## 12. A flat piece on the bed

A design `W × Hd` with its top-left corner at `(X, Y)` on a bed `Bw × Bh`
has, between it and the four edges,

```
left = X        right  = Bw − (X + W)
top  = Y        bottom = Bh − (Y + Hd)
```

It is off the bed if any of the four is below zero, and breaks a margin `m`
if any is below `m`. Centred, `X = (Bw − W) / 2` and `Y = (Bh − Hd) / 2`.
The largest design of the same proportions that fits with the margin is the
design scaled by the smaller of `(Bw − 2m) / W` and `(Bh − 2m) / Hd`.

For the default bed of 498 × 319 mm: a design 200 × 100 mm at (20, 30) has
margins of 20 mm left, 30 mm top, `498 − 220 = 278 mm` right and
`319 − 130 = 189 mm` below. Centred, it sits at (149, 109.5). The largest
design of that shape with a 5 mm margin is `488 × 244 mm` (the width
decides: `488 / 200 = 2.44` against `309 / 100 = 3.09`).

The bed's size is one of the profile's unconfirmed figures, and the report
says so until it is confirmed.

## 13. Does it fit?

The question is whether the laser can focus on the surface to be engraved,
with the riser's base plate at one of its levels, and which level to use.

**The levels.** xTool publishes, for the riser base that supports the
conveyor feeder, the height of material each of its four levels takes
(`xtool-facts.md`, "The riser's four levels"):

| Level | Height of the surface above the base plate |
|---|---|
| A (highest) | 15.5 to 70.5 mm |
| B | 36.5 to 91.5 mm |
| C | 57.5 to 112.5 mm |
| D (lowest) | 78.5 to 133.5 mm |

Each is 55 mm from lowest to highest, which is how far the head can travel
to focus, and each level is 21 mm below the one before. The 133.5 mm of the
brief is level D's upper figure. These are published, not measured; the
owner's measurements replace them when there are some.

**The stack height.** What has to be known about the rotary is how high it
holds the surface.

*Chuck.* The chuck's axis is at a fixed height `A` above the base plate, so
a surface of radius `r` under the laser is at `A + r`. A tapered object held
with its axis level has its surface between `A + r_narrow` and
`A + r_wide`.

xTool also publishes which levels suit which diameters with the rotary
(`xtool-facts.md`): in the chuck, level C for 4 to 82.2 mm and level D for
14.2 to 100 mm. Two of those four figures can only come from the heights
above: `112.5 − 82.2 / 2 = 71.4` and `78.5 − 14.2 / 2 = 71.4`. Both give the
same height, so **xTool's table puts the chuck's axis 71.4 mm above the base
plate.** That is a figure derived from published ones, not a measurement.
Emberline uses it until the owner measures, and says where it comes from.

*Rollers.* An object lying on the rollers has its top at
`T(D) = D/2 + h(D/2)` above the rollers' axes (section 8). What the owner
can measure with a tape is the top of one known cylinder above the base
plate; any other diameter then follows from the difference of the two `T`s:

```
top(D) = top(D0) + T(D) − T(D0)
```

If the rollers themselves have not been measured, `T(D)` is taken as `D`, as
if the object lay on a flat surface at the rollers' height. That is right to
within a millimetre or two for objects near the measured one; a wider object
then stands a little higher than reckoned and a narrower one a little lower.
xTool's roller figures cannot be turned into a stack height the way the
chuck's can, because the rollers have three settings of their own and the
table does not say which was used.

*Flat.* A flat piece's surface is its thickness above the base plate, plus
whatever it lies on: xTool gives 26 mm for the honeycomb panel and 8 mm for
the slats.

**The check.** With the surface between `low` and `high` above the base
plate, a level that takes `min` to `max` fits if

```
room above = max − high ≥ margin        room below = low − min ≥ margin
```

The margin is 3 mm unless told otherwise: Emberline's own caution, for a
tape measure and a stack of parts. Where several levels fit, Emberline
recommends **the one with the most room at its tighter end**, so that an
error of measurement either way is least likely to matter. Where xTool's
table lists levels for the mode, only those are recommended: the table has
no level A or B for the chuck, and the likeliest reason is that the chuck
itself would not clear the machine there, which the heights alone cannot
show.

Without a stack height, the check falls back on xTool's table alone, and
recommends the listed level in whose range the object's diameters sit most
centrally.

### Worked example 5

The tumbler of example 2 in the chuck, with the published levels and the
derived axis height: the surface is between `71.4 + 35 = 106.4` and
`71.4 + 44 = 115.4 mm`.

| Level | Room above | Room below | |
|---|---|---|---|
| A | `70.5 − 115.4 = −44.9` | `106.4 − 15.5 = 90.9` | too tall |
| B | `91.5 − 115.4 = −23.9` | `106.4 − 36.5 = 69.9` | too tall |
| C | `112.5 − 115.4 = −2.9` | `106.4 − 57.5 = 48.9` | too tall by 2.9 mm |
| D | `133.5 − 115.4 = 18.1` | `106.4 − 78.5 = 27.9` | fits |

Level D, which is also the only one xTool's table lists for 88 mm in the
chuck.

A cylinder 60 mm across in the chuck has its surface at `101.4 mm`. Level C
has `11.1` above and `43.9` below; level D has `32.1` above and `22.9`
below. Both fit; D's tighter end has more room (22.9 against 11.1), so D is
recommended. xTool's table lists both.

On the rollers, suppose a straight tumbler 80 mm across has been measured
with its top 96 mm above the base plate. With the rollers themselves
unmeasured, the tumbler of example 2 is reckoned between
`96 + (70 − 80) = 86` and `96 + (88 − 80) = 104 mm`:

| Level | Room above | Room below | |
|---|---|---|---|
| B | `−12.5` | `49.5` | too tall |
| C | `8.5` | `28.5` | fits |
| D | `29.5` | `7.5` | fits |

Level C: its tighter end has 8.5 mm against D's 7.5. With rollers 20 mm
across and 50 mm apart, as in example 4, `T(80) = 83.3013`,
`T(88) = 91.8644` and `T(70) = 72.4166`, and the same tumbler stands between
`85.115` and `104.563 mm`: about a millimetre from the simpler reckoning.

## 14. Which rotary mode?

The advisor takes what the object is and the diameter ranges of the machine
profile's rotary (the RA2 Pro: roller 3 to 198 mm, chuck 0 to 100 mm, sphere
25 to 100 mm, ring 11 to 70 mm). A mode is possible when every diameter of
the object is within its range. Then:

| The object | Recommended | Why |
|---|---|---|
| flat | none | it lies on the bed |
| a sphere | sphere, if within its range | nothing else holds one |
| a ring | ring, if within its range | nothing else holds one |
| a cylinder | roller, if within its range; otherwise chuck | nothing has to be typed in and nothing gripped; the surface moves exactly as the canvas says |
| a cylinder with a handle | chuck, if within its range | a handle cannot pass over the rollers |
| a tapered tumbler | chuck, if within its range; otherwise roller, with a warning | in the chuck the correction is exact; on rollers a cone is driven at an uncertain radius and creeps along them |

For a sphere or a ring the advisor names the mode and stops there: version 1
builds no shape, fit check or warp for either (the owner, 2026-12-08).

## 15. What is assumed, and what to measure

**Assumed until an engraving confirms it**

- *The canvas's Y runs round the object, and what is on the canvas is seen
  unmirrored from the front of the machine* (section 2). To confirm: engrave
  a small "F" on a scrap cylinder from a file made with the top at the
  right. It should read upright with the cylinder stood on its left-hand
  end. If it does not, the turn that makes it read is the one to use, and
  the constant `AXIS_CONFIRMED` in `ember_geom::rotary` is where the result
  is recorded.
- *On rollers a cone is driven at the root-mean-square radius of the part
  that rests on them* (section 6): an idealisation, and the reason chuck
  mode is preferred for tapers.

**To measure, for the machine profile** (brief section 10, questions 1 and
2; Phase 2 adds them to the profile once measured):

| What | How | Until then |
|---|---|---|
| The surface heights each riser level takes | a flat block of known height at each level | xTool's published table |
| The height of the chuck's axis above the base plate | the top of a straight cylinder in the chuck, less half its diameter | 71.4 mm, derived from xTool's tables |
| The stack height on the rollers | the top of a straight cylinder of known diameter lying on the rollers, above the base plate, at the roller setting used | the fit check uses xTool's table of diameters |
| The rollers: their diameter and the distance between their axes at each of the RA2's three settings | callipers | tilt on rollers is reported as its least possible value |
| Depth of focus, if the published figures prove too generous or too strict | the legibility card at stepped heights | 4 mm blue, 1 mm infrared |

None of these stops a job. Each has a value to go on with that is published
or derived from what is published, and every report says which figures it
used and where they came from.
