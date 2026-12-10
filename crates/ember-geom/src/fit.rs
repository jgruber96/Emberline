//! Does it fit? Whether the laser can focus on the surface to be engraved
//! with the riser's base plate at one of its levels, and which level to use
//! (brief section 4.4).
//!
//! `docs/geometry.md`, "Does it fit?", derives the check and works three
//! examples, which are this module's tests. In short:
//!
//! - each level of the base plate takes surfaces within a span of heights
//!   above the plate ([`Levels`]); xTool publishes the spans for the S1's
//!   riser, and the owner's measurements replace them when there are some;
//! - the rotary holds the surface at a height that follows from its
//!   [`Stack`]: the chuck's axis height, or the measured top of one known
//!   cylinder on the rollers. These are the "rotary stack heights" of the
//!   brief, taken as inputs because they have not been measured yet;
//! - a level fits if the surface is within its span with a margin to spare,
//!   and where several fit, the one with the most room at its tighter end
//!   is recommended.

use serde::Serialize;

use ember_core::error::{Problems, Result};
use ember_core::machine::{MachineProfile, RotaryMode};
use ember_core::object::ObjectShape;
use ember_core::units::Mm;

use crate::notice::{self, Notice};
use crate::support::RollerCradle;
use crate::surface::Surface;
use crate::text::mm;

/// The room a level must have to spare above and below the surface, unless
/// another margin is asked for: Emberline's own caution, for a tape measure
/// and a stack of parts.
pub const DEFAULT_MARGIN_MM: f64 = 3.0;

/// The height of the RA2 Pro's chuck axis above the base plate, as xTool's
/// own tables put it: 71.4 mm.
///
/// It is derived, not measured. xTool lists level C of the S1's riser for
/// chuck diameters up to 82.2 mm and level D from 14.2 mm, and gives level
/// C surfaces up to 112.5 mm and level D surfaces from 78.5 mm:
/// `112.5 - 82.2 / 2` and `78.5 - 14.2 / 2` are both 71.4
/// (`docs/geometry.md`, section 13; `docs/xtool-facts.md`).
pub const XTOOL_RA2_PRO_CHUCK_AXIS_MM: f64 = 71.4;

/// Where xTool publishes the levels of the S1's riser and the diameters
/// each suits.
pub const XTOOL_S1_RISER_SOURCE: &str = "xTool, \"User Guide for xTool S1 Riser Base Supporting \
                                         Conveyor Feeder\" (support.xtool.com/article/1592)";

/// One level of the riser's base plate: the heights above the plate at
/// which the laser can focus with the plate there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlateLevel {
    /// What the level is called, such as `A`.
    pub name: String,
    /// The lowest surface the laser can focus on, above the plate.
    pub lowest_mm: Mm,
    /// The highest surface it can focus on, above the plate.
    pub highest_mm: Mm,
}

/// A line of a maker's table of which level suits which diameter.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct GuideRow {
    /// The rotary mode the line is for.
    pub mode: RotaryMode,
    /// The level it names.
    pub level: &'static str,
    /// The smallest diameter it gives for that level.
    pub min_diameter_mm: f64,
    /// The largest.
    pub max_diameter_mm: f64,
}

/// xTool's table for the RA2 on the S1's riser.
const XTOOL_S1_RISER_GUIDE: [GuideRow; 6] = [
    guide(RotaryMode::Roller, "A", 3.0, 60.0),
    guide(RotaryMode::Roller, "B", 4.0, 72.0),
    guide(RotaryMode::Roller, "C", 20.0, 88.0),
    guide(RotaryMode::Roller, "D", 50.0, 106.0),
    guide(RotaryMode::Chuck, "C", 4.0, 82.2),
    guide(RotaryMode::Chuck, "D", 14.2, 100.0),
];

const fn guide(mode: RotaryMode, level: &'static str, min: f64, max: f64) -> GuideRow {
    GuideRow {
        mode,
        level,
        min_diameter_mm: min,
        max_diameter_mm: max,
    }
}

/// The levels the base plate can be put at, highest first, and where the
/// figures come from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Levels {
    /// The levels, from the one nearest the laser to the one furthest.
    pub levels: Vec<PlateLevel>,
    /// Where the figures come from: a publication, or "measured".
    pub source: String,
    /// Whether these are levels of a riser. The rotary needs one on the S1.
    pub riser: bool,
    /// The maker's table of which level suits which diameter, if there is
    /// one for these levels.
    pub guide: Vec<GuideRow>,
}

impl Levels {
    /// The four levels of the xTool S1's riser base, as xTool publishes
    /// them, with its table of diameters for the RA2.
    pub fn xtool_s1_riser() -> Self {
        let level = |name: &str, lowest: f64, highest: f64| PlateLevel {
            name: name.to_owned(),
            lowest_mm: Mm::new(lowest),
            highest_mm: Mm::new(highest),
        };
        Self {
            levels: vec![
                level("A", 15.5, 70.5),
                level("B", 36.5, 91.5),
                level("C", 57.5, 112.5),
                level("D", 78.5, 133.5),
            ],
            source: XTOOL_S1_RISER_SOURCE.to_owned(),
            riser: true,
            guide: XTOOL_S1_RISER_GUIDE.to_vec(),
        }
    }

    /// The machine with no riser: one level, its own base plate, taking
    /// anything up to the profile's tallest object.
    pub fn machine_alone(profile: &MachineProfile) -> Self {
        Self {
            levels: vec![PlateLevel {
                name: "bed".to_owned(),
                lowest_mm: Mm::ZERO,
                highest_mm: profile.max_object_height_mm,
            }],
            source: format!("the machine profile of {}", profile.name),
            riser: false,
            guide: Vec::new(),
        }
    }

    /// The levels to go on for the machine of `profile`: xTool's published
    /// ones if it has a riser with four positions, the machine's own bed if
    /// it has no riser, and none if it has some other riser, whose levels
    /// have to be measured.
    pub fn for_profile(profile: &MachineProfile) -> Option<Self> {
        match &profile.riser {
            None => Some(Self::machine_alone(profile)),
            Some(riser) if riser.base_plate_positions == 4 => Some(Self::xtool_s1_riser()),
            Some(_) => None,
        }
    }

    /// Measured levels: the tallest surface the laser can focus on at each
    /// position of the riser's base plate, highest position first, and how
    /// far the head can travel down from there to focus. They are named A,
    /// B, C and so on.
    pub fn measured(highest: &[Mm], focus_travel: Mm) -> Result<Self> {
        let mut problems = Problems::new();
        problems.require(
            !highest.is_empty() && highest.len() <= 26,
            "clearances",
            "give one height for each position of the base plate",
        );
        for (index, height) in highest.iter().enumerate() {
            problems.require_positive(&format!("clearances[{index}]"), height.get());
        }
        problems.require_positive("focus_travel", focus_travel.get());
        problems.finish("riser levels")?;
        let levels = highest
            .iter()
            .zip('A'..='Z')
            .map(|(&highest_mm, letter)| PlateLevel {
                name: letter.to_string(),
                lowest_mm: highest_mm - focus_travel,
                highest_mm,
            })
            .collect();
        Ok(Self {
            levels,
            source: "measured".to_owned(),
            riser: true,
            guide: Vec::new(),
        })
    }
}

/// How high the rotary holds an object: the "stack height" of brief section
/// 10, question 2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stack {
    /// The chuck: its axis is this far above the base plate.
    Chuck {
        /// The height of the chuck's axis above the base plate.
        axis_height_mm: Mm,
    },
    /// The rollers: a straight cylinder of a known diameter lying on them
    /// has its top this far above the base plate.
    Rollers {
        /// The diameter of the cylinder that was measured.
        reference_diameter_mm: Mm,
        /// The height of its top above the base plate.
        reference_top_mm: Mm,
        /// The rollers themselves, if they have been measured. Without
        /// them an object is reckoned as if it lay on a flat surface at the
        /// rollers' height, which is right to a millimetre or two for
        /// objects near the measured one.
        cradle: Option<RollerCradle>,
    },
}

impl Stack {
    /// The RA2 Pro's chuck, at the axis height xTool's tables imply
    /// ([`XTOOL_RA2_PRO_CHUCK_AXIS_MM`]).
    pub const fn xtool_ra2_pro_chuck() -> Self {
        Stack::Chuck {
            axis_height_mm: Mm::new(XTOOL_RA2_PRO_CHUCK_AXIS_MM),
        }
    }

    /// The chuck's stack from the measured top of a straight cylinder held
    /// in it: the top, less half the cylinder's diameter.
    pub fn chuck_from_top(diameter: Mm, top: Mm) -> Self {
        Stack::Chuck {
            axis_height_mm: top - diameter / 2.0,
        }
    }

    /// The mode this stack is for.
    pub const fn mode(&self) -> RotaryMode {
        match self {
            Stack::Chuck { .. } => RotaryMode::Chuck,
            Stack::Rollers { .. } => RotaryMode::Roller,
        }
    }

    /// How high the top of a round section `diameter` across stands above
    /// the base plate, or `None` if it would drop between the rollers.
    pub fn top(&self, diameter: Mm) -> Option<Mm> {
        match *self {
            Stack::Chuck { axis_height_mm } => Some(axis_height_mm + diameter / 2.0),
            Stack::Rollers {
                reference_diameter_mm,
                reference_top_mm,
                cradle,
            } => {
                // How high a section's top stands above the rollers' axes,
                // or above a flat surface if the rollers are not known.
                let above = |diameter: Mm| match cradle {
                    Some(cradle) => cradle.top_height(diameter / 2.0),
                    None => Some(diameter),
                };
                Some(reference_top_mm + above(diameter)? - above(reference_diameter_mm)?)
            }
        }
    }

    fn collect(&self, problems: &mut Problems) {
        match self {
            Stack::Chuck { axis_height_mm } => {
                problems.require_positive("axis_height_mm", axis_height_mm.get());
            }
            Stack::Rollers {
                reference_diameter_mm,
                reference_top_mm,
                cradle,
            } => {
                problems.require_positive("reference_diameter_mm", reference_diameter_mm.get());
                problems.require_positive("reference_top_mm", reference_top_mm.get());
                if let Some(cradle) = cradle {
                    problems.scope("cradle", |p| cradle.collect(p));
                }
            }
        }
    }
}

/// What is to be fitted under the laser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FitObject {
    /// A flat piece lying on the base plate, or on something that lies on
    /// it.
    Flat {
        /// How thick the piece is.
        thickness_mm: Mm,
        /// The height of whatever it lies on: xTool gives 26 mm for the
        /// honeycomb panel and 8 mm for the slats; zero for the bare plate.
        underlay_mm: Mm,
    },
    /// A cylinder or a tapered tumbler on the rotary.
    Round {
        /// The object.
        object: ObjectShape,
        /// How it is held.
        mode: RotaryMode,
    },
}

/// A fit check to make.
#[derive(Debug, Clone, PartialEq)]
pub struct FitSetup {
    /// What is to be fitted.
    pub object: FitObject,
    /// How high the rotary holds it, if that has been measured. Without
    /// it, the chuck goes by the height xTool's tables imply where those
    /// tables apply, and the rollers by the tables alone.
    pub stack: Option<Stack>,
    /// The levels of the base plate.
    pub levels: Levels,
    /// The room a level must have to spare above and below the surface.
    pub margin_mm: Mm,
}

/// How one level of the base plate takes the object.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LevelFit {
    /// The level's name.
    pub name: String,
    /// The lowest surface the level takes.
    pub lowest_mm: Mm,
    /// The highest surface it takes.
    pub highest_mm: Mm,
    /// The room between the highest part of the surface and the highest
    /// the level takes; below zero, the object is too tall by that much.
    /// Absent when the surface's height is not known.
    pub room_above_mm: Option<Mm>,
    /// The room between the lowest the level takes and the lowest part of
    /// the surface; below zero, the surface is too far from the laser by
    /// that much. Absent when the surface's height is not known.
    pub room_below_mm: Option<Mm>,
    /// Whether the surface is within the level's span with the margin to
    /// spare. Absent when the surface's height is not known.
    pub fits: Option<bool>,
    /// Whether the maker's table lists this level for this mode and these
    /// diameters. Absent when there is no table, or for a flat piece.
    pub listed: Option<bool>,
}

/// What a fit check comes to.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FitReport {
    /// The height above the base plate of the lowest part of the surface
    /// to be engraved, if it is known.
    pub lowest_surface_mm: Option<Mm>,
    /// The height of its highest part.
    pub highest_surface_mm: Option<Mm>,
    /// Where the stack height comes from, if one was used.
    pub stack_source: Option<String>,
    /// Where the levels' figures come from.
    pub levels_source: String,
    /// The margin asked for.
    pub margin_mm: Mm,
    /// Each level, highest first.
    pub levels: Vec<LevelFit>,
    /// The level to use, if any fits.
    pub recommended: Option<String>,
    /// What the check found, in words.
    pub notices: Vec<Notice>,
}

impl FitReport {
    /// Whether a level fits.
    pub fn is_ok(&self) -> bool {
        notice::no_problems(&self.notices)
    }

    /// `Ok` if a level fits, otherwise an error that lists what stops it.
    pub fn require_ok(&self) -> Result<()> {
        notice::refuse_problems("fit", &self.notices)
    }
}

impl FitSetup {
    /// A check of `object` against `levels`, with the usual margin and no
    /// measured stack.
    pub fn new(object: FitObject, levels: Levels) -> Self {
        Self {
            object,
            stack: None,
            levels,
            margin_mm: Mm::new(DEFAULT_MARGIN_MM),
        }
    }

    fn validate(&self) -> Result<()> {
        let mut problems = Problems::new();
        match &self.object {
            FitObject::Flat {
                thickness_mm,
                underlay_mm,
            } => {
                problems.require_positive("thickness_mm", thickness_mm.get());
                problems.require_non_negative("underlay_mm", underlay_mm.get());
                problems.require(
                    self.stack.is_none(),
                    "stack",
                    "a flat piece is not held by the rotary",
                );
            }
            FitObject::Round { object, mode } => {
                if let Err(error) = object.validate() {
                    for problem in error.problems() {
                        problems.add(
                            &format!("object.{}", problem.field),
                            problem.message.clone(),
                        );
                    }
                }
                problems.require(
                    object.needs_rotary(),
                    "object.shape",
                    "a flat object is not held by the rotary; give its thickness instead",
                );
                problems.require(
                    matches!(mode, RotaryMode::Roller | RotaryMode::Chuck),
                    "mode",
                    format!("no fit check is built for the {mode} mode in version 1"),
                );
                if let Some(stack) = &self.stack {
                    problems.scope("stack", |p| {
                        stack.collect(p);
                        p.require(
                            stack.mode() == *mode,
                            "",
                            format!("is for the {} mode, not the {mode} mode", stack.mode()),
                        );
                    });
                }
            }
        }
        problems.require(
            !self.levels.levels.is_empty(),
            "levels",
            "must have at least one level",
        );
        for (index, level) in self.levels.levels.iter().enumerate() {
            problems.require(
                level.highest_mm.is_finite()
                    && level.lowest_mm.is_finite()
                    && level.highest_mm > level.lowest_mm,
                &format!("levels[{index}]"),
                "its highest surface must be above its lowest",
            );
        }
        problems.require_non_negative("margin_mm", self.margin_mm.get());
        problems.finish("fit check")
    }

    /// Makes the check.
    pub fn check(&self) -> Result<FitReport> {
        self.validate()?;
        let mut notices = Vec::new();
        let margin = self.margin_mm;

        // The diameters of a round object, for the maker's table.
        let round = match &self.object {
            FitObject::Round { object, mode } => {
                let surface = Surface::of(object)?;
                Some((
                    *mode,
                    surface.narrow_radius() * 2.0,
                    surface.wide_radius() * 2.0,
                ))
            }
            FitObject::Flat { .. } => None,
        };
        if round.is_some() && !self.levels.riser {
            notices.push(Notice::problem(
                "rotary_needs_riser",
                "On the xTool S1 the rotary can only be used with the riser base, and the machine \
                 profile has none.",
            ));
        }

        // How high the surface to be engraved is, if that can be said.
        let mut stack_source = None;
        let heights: Option<(Mm, Mm)> = match (&self.object, round) {
            (
                FitObject::Flat {
                    thickness_mm,
                    underlay_mm,
                },
                _,
            ) => {
                let top = *thickness_mm + *underlay_mm;
                Some((top, top))
            }
            (_, Some((mode, narrow, wide))) => {
                let stack = match (self.stack, mode) {
                    (Some(stack), _) => {
                        stack_source = Some("measured".to_owned());
                        Some(stack)
                    }
                    // xTool's tables give the chuck's height, where they
                    // are the tables in use.
                    (None, RotaryMode::Chuck) if !self.levels.guide.is_empty() => {
                        stack_source = Some(format!(
                            "the chuck's axis taken as {} above the base plate, which is what \
                             xTool's tables imply; not measured",
                            mm(XTOOL_RA2_PRO_CHUCK_AXIS_MM)
                        ));
                        Some(Stack::xtool_ra2_pro_chuck())
                    }
                    (None, _) => None,
                };
                match stack {
                    Some(stack) => match (stack.top(narrow), stack.top(wide)) {
                        (Some(low), Some(high)) => {
                            if let Stack::Rollers { cradle: None, .. } = stack {
                                notices.push(Notice::note(
                                    "rollers_unmeasured",
                                    "The rollers themselves have not been measured, so the \
                                     object is reckoned as if it lay on a flat surface at their \
                                     height: right to a millimetre or two for objects near the \
                                     one that was measured.",
                                ));
                            }
                            Some((low, high))
                        }
                        _ => {
                            notices.push(Notice::problem(
                                "falls_between_rollers",
                                format!(
                                    "The object is {} across at its narrowest and would drop \
                                     between the rollers as they are set.",
                                    mm(narrow.get())
                                ),
                            ));
                            None
                        }
                    },
                    None => None,
                }
            }
            (FitObject::Round { .. }, None) => None,
        };

        // Each level: by heights where they are known, and by the maker's
        // table where there is one.
        let rows_for_mode: Vec<&GuideRow> = round.map_or_else(Vec::new, |(mode, _, _)| {
            self.levels
                .guide
                .iter()
                .filter(|row| row.mode == mode)
                .collect()
        });
        let row_for = |name: &str| rows_for_mode.iter().find(|row| row.level == name);
        let levels: Vec<LevelFit> = self
            .levels
            .levels
            .iter()
            .map(|level| {
                let rooms =
                    heights.map(|(low, high)| (level.highest_mm - high, low - level.lowest_mm));
                let listed = match round {
                    Some((_, narrow, wide)) if !self.levels.guide.is_empty() => {
                        Some(row_for(&level.name).is_some_and(|row| {
                            narrow.get() >= row.min_diameter_mm && wide.get() <= row.max_diameter_mm
                        }))
                    }
                    _ => None,
                };
                LevelFit {
                    name: level.name.clone(),
                    lowest_mm: level.lowest_mm,
                    highest_mm: level.highest_mm,
                    room_above_mm: rooms.map(|(above, _)| above),
                    room_below_mm: rooms.map(|(_, below)| below),
                    fits: rooms.map(|(above, below)| above >= margin && below >= margin),
                    listed,
                }
            })
            .collect();

        let recommended = self.recommend(&levels, heights, round, &rows_for_mode, &mut notices);
        if let Some(source) = &stack_source
            && source != "measured"
        {
            notices.push(Notice::note(
                "stack_from_table",
                format!(
                    "The height of the surface is worked out with {source}. Measure the top of a \
                     straight cylinder held in the chuck to replace it."
                ),
            ));
        }

        Ok(FitReport {
            lowest_surface_mm: heights.map(|(low, _)| low),
            highest_surface_mm: heights.map(|(_, high)| high),
            stack_source,
            levels_source: self.levels.source.clone(),
            margin_mm: margin,
            levels,
            recommended,
            notices,
        })
    }

    /// The level to use, with a notice for whatever stands in the way.
    fn recommend(
        &self,
        levels: &[LevelFit],
        heights: Option<(Mm, Mm)>,
        round: Option<(RotaryMode, Mm, Mm)>,
        rows_for_mode: &[&GuideRow],
        notices: &mut Vec<Notice>,
    ) -> Option<String> {
        let Some((low, high)) = heights else {
            return self.recommend_from_table(levels, round, rows_for_mode, notices);
        };
        // Where the maker's table names levels for this mode, only those
        // are recommended: the table leaves out levels at which the rotary
        // itself may not clear the machine, which heights cannot show.
        let allowed = |level: &LevelFit| {
            rows_for_mode.is_empty() || rows_for_mode.iter().any(|row| row.level == level.name)
        };
        let tighter_end = |level: &LevelFit| {
            level
                .room_above_mm
                .unwrap_or(Mm::ZERO)
                .min(level.room_below_mm.unwrap_or(Mm::ZERO))
        };
        let mut best: Option<&LevelFit> = None;
        for level in levels {
            if level.fits == Some(true)
                && allowed(level)
                && best.is_none_or(|chosen| tighter_end(level) > tighter_end(chosen))
            {
                best = Some(level);
            }
        }
        if let Some(level) = best {
            if level.listed == Some(false) {
                notices.push(Notice::note(
                    "table_disagrees",
                    format!(
                        "By its height the surface fits level {}, which xTool's table does not \
                         list for this diameter. Go by a measurement, not by either figure.",
                        level.name
                    ),
                ));
            }
            return Some(level.name.clone());
        }
        // Nothing fits: say which way it misses, by the level that comes
        // nearest.
        let unlisted = levels
            .iter()
            .any(|level| level.fits == Some(true) && !allowed(level));
        let lowest_level = levels.last()?;
        let highest_level = levels.first()?;
        let message = if unlisted {
            "By its height the surface would fit a level that xTool's table does not list for \
             this rotary mode, and none that it does list. The rotary itself may not clear the \
             machine there."
                .to_owned()
        } else if high.get() > lowest_level.highest_mm.get() - self.margin_mm.get() {
            format!(
                "The surface is up to {} above the base plate, and the lowest level, {}, takes \
                 {} at most: too tall by {} with the {} margin.",
                mm(high.get()),
                lowest_level.name,
                mm(lowest_level.highest_mm.get()),
                mm((high - lowest_level.highest_mm + self.margin_mm).get()),
                mm(self.margin_mm.get())
            )
        } else if low.get() < highest_level.lowest_mm.get() + self.margin_mm.get() {
            format!(
                "The surface is as low as {} above the base plate, and the highest level, {}, \
                 takes nothing below {}: raise it by {} to keep the {} margin.",
                mm(low.get()),
                highest_level.name,
                mm(highest_level.lowest_mm.get()),
                mm((highest_level.lowest_mm + self.margin_mm - low).get()),
                mm(self.margin_mm.get())
            )
        } else {
            format!(
                "The surface runs from {} to {} above the base plate, which no one level takes \
                 with the {} margin: level it, or engrave less of its length.",
                mm(low.get()),
                mm(high.get()),
                mm(self.margin_mm.get())
            )
        };
        notices.push(Notice::problem("no_level_fits", message));
        None
    }

    /// The level the maker's table gives, when the surface's height is not
    /// known: the listed one in whose range the diameters sit most
    /// centrally.
    fn recommend_from_table(
        &self,
        levels: &[LevelFit],
        round: Option<(RotaryMode, Mm, Mm)>,
        rows_for_mode: &[&GuideRow],
        notices: &mut Vec<Notice>,
    ) -> Option<String> {
        let (mode, narrow, wide) = round?;
        if notice::has(notices, "falls_between_rollers") {
            return None;
        }
        if rows_for_mode.is_empty() {
            notices.push(Notice::problem(
                "stack_unknown",
                format!(
                    "How high the {mode} holds an object has not been measured, and there is no \
                     table to go by for these levels: measure the top of a straight cylinder of \
                     known diameter above the base plate."
                ),
            ));
            return None;
        }
        let mut best: Option<(&GuideRow, f64)> = None;
        for row in rows_for_mode {
            let listed = levels
                .iter()
                .any(|level| level.name == row.level && level.listed == Some(true));
            let room = (narrow.get() - row.min_diameter_mm).min(row.max_diameter_mm - wide.get());
            if listed && best.is_none_or(|(_, most)| room > most) {
                best = Some((row, room));
            }
        }
        match best {
            Some((row, _)) => {
                notices.push(Notice::note(
                    "fit_from_table_only",
                    format!(
                        "How high the {mode} holds an object has not been measured, so the level \
                         is taken from xTool's table of diameters alone. Measure the top of a \
                         straight cylinder lying on the rotary, above the base plate, for a check \
                         by height."
                    ),
                ));
                Some(row.level.to_owned())
            }
            None => {
                notices.push(Notice::problem(
                    "no_level_fits",
                    format!(
                        "xTool's table lists no level of the riser for the {mode} mode at {} to \
                         {} across.",
                        mm(narrow.get()),
                        mm(wide.get())
                    ),
                ));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Option<Mm>, b: f64) -> bool {
        a.is_some_and(|a| (a.get() - b).abs() < 1e-9)
    }

    fn tumbler() -> ObjectShape {
        ObjectShape::Tapered {
            top_diameter_mm: Mm::new(88.0),
            bottom_diameter_mm: Mm::new(70.0),
            height_mm: Mm::new(150.0),
        }
    }

    fn cylinder(diameter: f64) -> ObjectShape {
        ObjectShape::Cylinder {
            diameter_mm: Mm::new(diameter),
        }
    }

    fn round(object: ObjectShape, mode: RotaryMode) -> FitSetup {
        FitSetup::new(FitObject::Round { object, mode }, Levels::xtool_s1_riser())
    }

    fn codes(report: &FitReport) -> Vec<&'static str> {
        report.notices.iter().map(|notice| notice.code).collect()
    }

    fn level<'a>(report: &'a FitReport, name: &str) -> &'a LevelFit {
        report
            .levels
            .iter()
            .find(|level| level.name == name)
            .unwrap()
    }

    /// Worked example 5 of `docs/geometry.md`: the tumbler in the chuck.
    #[test]
    fn the_tumbler_in_the_chuck_takes_level_d() {
        let report = round(tumbler(), RotaryMode::Chuck).check().unwrap();
        assert!(close(report.lowest_surface_mm, 106.4));
        assert!(close(report.highest_surface_mm, 115.4));
        for (name, above, below, fits, listed) in [
            ("A", -44.9, 90.9, false, false),
            ("B", -23.9, 69.9, false, false),
            ("C", -2.9, 48.9, false, false),
            ("D", 18.1, 27.9, true, true),
        ] {
            let level = level(&report, name);
            assert!(close(level.room_above_mm, above), "{level:?}");
            assert!(close(level.room_below_mm, below), "{level:?}");
            assert_eq!(level.fits, Some(fits), "{name}");
            assert_eq!(level.listed, Some(listed), "{name}");
        }
        assert_eq!(report.recommended.as_deref(), Some("D"));
        assert!(report.is_ok());
        // The chuck's height is the one xTool's tables imply, and the
        // report says that it is not a measurement.
        assert_eq!(codes(&report), ["stack_from_table"]);
        assert!(
            report
                .stack_source
                .as_deref()
                .unwrap()
                .contains("71.4 mm above the base plate"),
        );
        assert!(
            report
                .levels_source
                .contains("support.xtool.com/article/1592")
        );
    }

    /// Worked example 5: a 60 mm cylinder in the chuck fits C and D; D has
    /// more room at its tighter end.
    #[test]
    fn where_two_levels_fit_the_one_with_more_room_at_its_tighter_end_is_chosen() {
        let report = round(cylinder(60.0), RotaryMode::Chuck).check().unwrap();
        assert!(close(report.highest_surface_mm, 101.4));
        assert_eq!(report.lowest_surface_mm, report.highest_surface_mm);
        let (c, d) = (level(&report, "C"), level(&report, "D"));
        assert!(close(c.room_above_mm, 11.1) && close(c.room_below_mm, 43.9));
        assert!(close(d.room_above_mm, 32.1) && close(d.room_below_mm, 22.9));
        assert_eq!((c.fits, d.fits), (Some(true), Some(true)));
        assert_eq!((c.listed, d.listed), (Some(true), Some(true)));
        assert_eq!(report.recommended.as_deref(), Some("D"));
    }

    /// The axis height of 71.4 mm is the one figure that makes the heights
    /// agree with xTool's table of chuck diameters: with it, each level
    /// takes exactly the diameters the table gives it.
    #[test]
    fn the_derived_axis_height_gives_back_the_published_table() {
        let fits = |diameter: f64, name: &str| -> bool {
            let mut setup = round(cylinder(diameter), RotaryMode::Chuck);
            setup.margin_mm = Mm::ZERO;
            let report = setup.check().unwrap();
            level(&report, name).fits == Some(true)
        };
        // Level C: up to 82.2 mm.
        assert!(fits(82.19, "C") && !fits(82.21, "C"));
        // Level D: from 14.2 mm, up to the chuck's own 100 mm.
        assert!(fits(14.21, "D") && !fits(14.19, "D"));
        assert!(fits(100.0, "D"));
        // Level A cannot take the chuck at all: its axis is above the
        // highest surface the level focuses on.
        assert!(!fits(1.0, "A"));
        assert!((112.5_f64 - 82.2 / 2.0 - XTOOL_RA2_PRO_CHUCK_AXIS_MM).abs() < 1e-9);
        assert!((78.5_f64 - 14.2 / 2.0 - XTOOL_RA2_PRO_CHUCK_AXIS_MM).abs() < 1e-9);
    }

    /// A small object in the chuck would fit level B by its height, but
    /// xTool's table has no level B for the chuck: only C and D are
    /// recommended.
    #[test]
    fn a_level_the_table_leaves_out_for_the_mode_is_not_recommended() {
        let report = round(cylinder(10.0), RotaryMode::Chuck).check().unwrap();
        assert_eq!(level(&report, "B").fits, Some(true));
        assert_eq!(report.recommended.as_deref(), Some("C"));
        // And where only an unlisted level fits, none is recommended: a
        // 4 mm rod has its top at 73.4 mm, which leaves 18.1 mm at level
        // B's tighter end and 15.9 mm at level C's.
        let mut tight = round(cylinder(4.0), RotaryMode::Chuck);
        tight.margin_mm = Mm::new(17.0);
        let report = tight.check().unwrap();
        assert_eq!(report.recommended, None);
        assert!(!report.is_ok());
        assert!(
            report.notices[0]
                .message
                .contains("does not list for this rotary mode"),
        );
    }

    /// Worked example 5: on the rollers, from the measured top of an 80 mm
    /// cylinder.
    #[test]
    fn the_tumbler_on_the_rollers_from_a_measured_top() {
        let mut setup = round(tumbler(), RotaryMode::Roller);
        setup.stack = Some(Stack::Rollers {
            reference_diameter_mm: Mm::new(80.0),
            reference_top_mm: Mm::new(96.0),
            cradle: None,
        });
        let report = setup.check().unwrap();
        assert!(close(report.lowest_surface_mm, 86.0));
        assert!(close(report.highest_surface_mm, 104.0));
        let (b, c, d) = (
            level(&report, "B"),
            level(&report, "C"),
            level(&report, "D"),
        );
        assert!(close(b.room_above_mm, -12.5) && close(b.room_below_mm, 49.5));
        assert!(close(c.room_above_mm, 8.5) && close(c.room_below_mm, 28.5));
        assert!(close(d.room_above_mm, 29.5) && close(d.room_below_mm, 7.5));
        assert_eq!(report.recommended.as_deref(), Some("C"));
        assert_eq!(report.stack_source.as_deref(), Some("measured"));
        assert_eq!(codes(&report), ["rollers_unmeasured"]);

        // With the rollers measured too: 20 mm across, 50 mm apart.
        setup.stack = Some(Stack::Rollers {
            reference_diameter_mm: Mm::new(80.0),
            reference_top_mm: Mm::new(96.0),
            cradle: Some(RollerCradle::new(Mm::new(20.0), Mm::new(50.0)).unwrap()),
        });
        let report = setup.check().unwrap();
        let (low, high) = (
            report.lowest_surface_mm.unwrap().get(),
            report.highest_surface_mm.unwrap().get(),
        );
        assert!((low - 85.115_303_678_517).abs() < 1e-6, "{low}");
        assert!((high - 104.563_121_585_875).abs() < 1e-6, "{high}");
        assert_eq!(report.recommended.as_deref(), Some("C"));
        assert!(codes(&report).is_empty());
    }

    /// With nothing measured on the rollers, xTool's table of diameters is
    /// all there is: the tumbler is listed for C and D, and sits more
    /// centrally in D's range.
    #[test]
    fn the_rollers_unmeasured_go_by_the_table() {
        let report = round(tumbler(), RotaryMode::Roller).check().unwrap();
        assert_eq!(report.lowest_surface_mm, None);
        assert_eq!(report.stack_source, None);
        let listed: Vec<(&str, Option<bool>)> = report
            .levels
            .iter()
            .map(|level| (level.name.as_str(), level.listed))
            .collect();
        assert_eq!(
            listed,
            [
                ("A", Some(false)),
                ("B", Some(false)),
                ("C", Some(true)),
                ("D", Some(true))
            ]
        );
        assert!(report.levels.iter().all(|level| level.fits.is_none()));
        // C takes 20 to 88: the 88 mm end has no room at all. D takes 50
        // to 106.
        assert_eq!(report.recommended.as_deref(), Some("D"));
        assert_eq!(codes(&report), ["fit_from_table_only"]);
        assert!(report.is_ok());

        // Too wide for any level the table lists.
        let report = round(cylinder(150.0), RotaryMode::Roller).check().unwrap();
        assert_eq!(report.recommended, None);
        assert_eq!(codes(&report), ["no_level_fits"]);
        assert!(!report.is_ok());
        let error = report.require_ok().unwrap_err();
        assert_eq!(error.problems()[0].field, "no_level_fits");
    }

    #[test]
    fn an_object_too_tall_or_too_low_fits_no_level_and_is_told_by_how_much() {
        // 100 mm in the chuck with a measured axis of 90 mm: the top is at
        // 140 mm, above level D's 133.5.
        let mut tall = round(cylinder(100.0), RotaryMode::Chuck);
        tall.stack = Some(Stack::Chuck {
            axis_height_mm: Mm::new(90.0),
        });
        let report = tall.check().unwrap();
        assert_eq!(report.recommended, None);
        assert_eq!(codes(&report), ["no_level_fits"]);
        assert!(
            report.notices[0]
                .message
                .contains("too tall by 9.5 mm with the 3 mm margin"),
            "{}",
            report.notices[0].message
        );

        // A thin flat piece on the riser's highest level is too far away.
        let flat = FitSetup::new(
            FitObject::Flat {
                thickness_mm: Mm::new(6.0),
                underlay_mm: Mm::ZERO,
            },
            Levels::xtool_s1_riser(),
        );
        let report = flat.check().unwrap();
        assert_eq!(report.recommended, None);
        assert!(
            report.notices[0]
                .message
                .contains("raise it by 12.5 mm to keep the 3 mm margin"),
            "{}",
            report.notices[0].message
        );
        // On the honeycomb panel, 26 mm high, it fits level A.
        let on_panel = FitSetup::new(
            FitObject::Flat {
                thickness_mm: Mm::new(6.0),
                underlay_mm: Mm::new(26.0),
            },
            Levels::xtool_s1_riser(),
        );
        let report = on_panel.check().unwrap();
        assert_eq!(report.recommended.as_deref(), Some("A"));
        assert!(level(&report, "A").listed.is_none());
        assert!(report.notices.is_empty());
    }

    #[test]
    fn the_levels_follow_the_machine_profile() {
        let profile = MachineProfile::default();
        let levels = Levels::for_profile(&profile).unwrap();
        assert_eq!(levels, Levels::xtool_s1_riser());
        // The brief's 133.5 mm is the top of the lowest level.
        assert_eq!(
            levels.levels.last().unwrap().highest_mm,
            profile.riser.as_ref().unwrap().max_object_height_mm
        );
        // Every level spans 55 mm, each 21 mm below the one before.
        for pair in levels.levels.windows(2) {
            assert_eq!(pair[0].highest_mm - pair[0].lowest_mm, Mm::new(55.0));
            assert_eq!(pair[1].highest_mm - pair[0].highest_mm, Mm::new(21.0));
        }

        // Without the riser: the machine's own bed, up to 42 mm, which
        // takes a flat piece and not the rotary.
        let mut bare = profile.clone();
        bare.riser = None;
        let levels = Levels::for_profile(&bare).unwrap();
        assert_eq!(levels.levels.len(), 1);
        assert_eq!(levels.levels[0].highest_mm, Mm::new(42.0));
        let board = FitSetup::new(
            FitObject::Flat {
                thickness_mm: Mm::new(18.0),
                underlay_mm: Mm::ZERO,
            },
            levels.clone(),
        );
        assert_eq!(board.check().unwrap().recommended.as_deref(), Some("bed"));
        let report = FitSetup::new(
            FitObject::Round {
                object: cylinder(30.0),
                mode: RotaryMode::Chuck,
            },
            levels,
        )
        .check()
        .unwrap();
        assert!(codes(&report).contains(&"rotary_needs_riser"));
        assert!(!report.is_ok());

        // Another riser has levels nobody has published.
        let mut other = profile;
        other.riser.as_mut().unwrap().base_plate_positions = 3;
        assert_eq!(Levels::for_profile(&other), None);
    }

    /// Measured levels replace the published ones. With no table to go by,
    /// the chuck needs its measured height too.
    #[test]
    fn measured_levels_and_a_measured_chuck() {
        let heights = [70.0, 91.0, 112.0, 133.0].map(Mm::new);
        let levels = Levels::measured(&heights, Mm::new(55.0)).unwrap();
        let names: Vec<&str> = levels
            .levels
            .iter()
            .map(|level| level.name.as_str())
            .collect();
        assert_eq!(names, ["A", "B", "C", "D"]);
        assert_eq!(levels.levels[0].lowest_mm, Mm::new(15.0));
        assert_eq!(levels.source, "measured");
        assert!(levels.guide.is_empty());

        let mut setup = FitSetup::new(
            FitObject::Round {
                object: tumbler(),
                mode: RotaryMode::Chuck,
            },
            levels,
        );
        let report = setup.check().unwrap();
        assert_eq!(codes(&report), ["stack_unknown"]);
        assert_eq!(report.recommended, None);

        // The top of a 60 mm cylinder in the chuck measured at 101 mm: the
        // axis is at 71 mm.
        setup.stack = Some(Stack::chuck_from_top(Mm::new(60.0), Mm::new(101.0)));
        assert_eq!(
            setup.stack,
            Some(Stack::Chuck {
                axis_height_mm: Mm::new(71.0)
            })
        );
        let report = setup.check().unwrap();
        assert!(close(report.highest_surface_mm, 115.0));
        assert_eq!(report.recommended.as_deref(), Some("D"));
        assert!(level(&report, "D").listed.is_none());
        assert!(report.notices.is_empty());

        assert!(Levels::measured(&[], Mm::new(55.0)).is_err());
        assert!(Levels::measured(&[Mm::new(-1.0)], Mm::new(0.0)).is_err());
    }

    #[test]
    fn a_check_that_makes_no_sense_is_refused() {
        let fields = |setup: FitSetup| -> Vec<String> {
            setup
                .check()
                .unwrap_err()
                .problems()
                .iter()
                .map(|problem| problem.field.clone())
                .collect()
        };
        let mut flat_on_rotary = round(ObjectShape::Flat, RotaryMode::Chuck);
        flat_on_rotary.margin_mm = Mm::new(-1.0);
        assert_eq!(fields(flat_on_rotary), ["object.shape", "margin_mm"]);
        assert_eq!(fields(round(cylinder(40.0), RotaryMode::Sphere)), ["mode"]);
        // A stack for the other mode.
        let mut wrong = round(cylinder(40.0), RotaryMode::Roller);
        wrong.stack = Some(Stack::xtool_ra2_pro_chuck());
        assert_eq!(fields(wrong), ["stack"]);
        let mut bad_stack = round(cylinder(40.0), RotaryMode::Chuck);
        bad_stack.stack = Some(Stack::Chuck {
            axis_height_mm: Mm::new(0.0),
        });
        assert_eq!(fields(bad_stack), ["stack.axis_height_mm"]);
        let thin = FitSetup::new(
            FitObject::Flat {
                thickness_mm: Mm::new(0.0),
                underlay_mm: Mm::new(-2.0),
            },
            Levels::xtool_s1_riser(),
        );
        assert_eq!(fields(thin), ["thickness_mm", "underlay_mm"]);
    }

    #[test]
    fn an_object_that_drops_between_the_rollers_does_not_fit() {
        let mut setup = round(cylinder(25.0), RotaryMode::Roller);
        setup.stack = Some(Stack::Rollers {
            reference_diameter_mm: Mm::new(80.0),
            reference_top_mm: Mm::new(96.0),
            cradle: Some(RollerCradle::new(Mm::new(20.0), Mm::new(50.0)).unwrap()),
        });
        let report = setup.check().unwrap();
        assert_eq!(codes(&report), ["falls_between_rollers"]);
        assert_eq!(report.recommended, None);
    }

    #[test]
    fn the_report_has_stable_json() {
        let report = round(tumbler(), RotaryMode::Chuck).check().unwrap();
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(value["recommended"], "D");
        assert_eq!(value["margin_mm"], 3.0);
        assert_eq!(value["levels"][3]["name"], "D");
        assert_eq!(value["levels"][3]["fits"], true);
        assert_eq!(value["levels"][3]["listed"], true);
        assert_eq!(value["levels"][3]["lowest_mm"], 78.5);
        assert_eq!(value["levels"][3]["highest_mm"], 133.5);
        assert!(value["levels"][0]["room_above_mm"].is_number());
        assert!(value["lowest_surface_mm"].is_number());
        assert!(value["stack_source"].is_string());
        assert_eq!(value["notices"][0]["code"], "stack_from_table");
        let unknown = round(tumbler(), RotaryMode::Roller).check().unwrap();
        let value = serde_json::to_value(&unknown).unwrap();
        assert!(value["lowest_surface_mm"].is_null());
        assert!(value["levels"][0]["fits"].is_null());
    }
}
