//! Calibration: the four cards of brief section 4.6 as the app offers them,
//! read back, and the files of the one import check.
//!
//! The cards are `ember-sim`'s; this module says which card, for which
//! material and module, at which interval, and names the files. It writes
//! nothing: it returns each file's name and contents.

use serde::{Deserialize, Serialize};

use ember_core::error::{Error, Result};
use ember_core::geometry::Size;
use ember_core::id::ModuleId;
use ember_core::job::Operation;
use ember_core::machine::MachineProfile;
use ember_core::material::Material;
use ember_core::raster::{BurnRaster, Picture};
use ember_core::tone::ToneCurve;
use ember_core::units::{LineInterval, Mm};
use ember_core::vector::{Point as PathPoint, VectorArt};
use ember_core::warp::Identity;
use ember_photo::dither::Method;
use ember_photo::{Settings, Source, Target};
use ember_sim::card::dither::{self as dither_card, Panel};
use ember_sim::card::intervals::{self as interval_card, IntervalSpec};
use ember_sim::card::legibility::{self as legibility_card, LegibilitySpec};
use ember_sim::card::ramp::{self as ramp_card, RampSpec, RampTicket};
use ember_sim::card::{Artwork, Card};
use ember_sim::readback::{self, Reading};
use ember_trace::marks::{self, MarkedCard, Place};
use ember_trace::source::{Ink, Source as TraceSource};

use crate::draft::Point;
use crate::render::{self, Cancel, Drawn, View};

/// The cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    /// Steps from untouched to fully burned, read back for the tone curve.
    GreyRamp,
    /// The same tones in every dither method.
    DitherMethods,
    /// The same patch at several line intervals.
    LineIntervals,
    /// Lettering and lines from large to very small.
    Legibility,
}

impl CardKind {
    /// Every card, in the order they are offered.
    pub const ALL: [CardKind; 4] = [
        CardKind::GreyRamp,
        CardKind::DitherMethods,
        CardKind::LineIntervals,
        CardKind::Legibility,
    ];

    /// The name to show.
    pub const fn name(self) -> &'static str {
        match self {
            CardKind::GreyRamp => "Grey ramp",
            CardKind::DitherMethods => "Dither methods",
            CardKind::LineIntervals => "Line intervals",
            CardKind::Legibility => "Text and line widths",
        }
    }

    /// What burning it answers.
    pub const fn purpose(self) -> &'static str {
        match self {
            CardKind::GreyRamp => {
                "Steps from untouched to fully burned. Burn it, then read it back: it gives the \
                 material's tone curve and dot gain."
            }
            CardKind::DitherMethods => {
                "The same tones in every dither method, side by side, to see which one suits \
                 the material."
            }
            CardKind::LineIntervals => {
                "The same patch at several line intervals round the one that matches the spot, \
                 to find the finest one the material holds."
            }
            CardKind::Legibility => {
                "Lettering and lines from large to very small, to see what stays readable."
            }
        }
    }

    /// What the card is made for. A card made for two is two files.
    pub const fn operations(self) -> &'static [Operation] {
        match self {
            CardKind::GreyRamp => &[Operation::DitherEngrave, Operation::GrayscaleEngrave],
            CardKind::DitherMethods | CardKind::LineIntervals => &[Operation::DitherEngrave],
            CardKind::Legibility => &[Operation::FillEngrave, Operation::Score],
        }
    }
}

/// A card, and what it is made for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardSetup {
    /// Which card.
    pub card: CardKind,
    /// The material it is burned on: its name goes on the card, and the
    /// dither card is inverted for a material that burns light.
    pub material: Material,
    /// The laser module.
    pub module: ModuleId,
    /// The line interval, or `None` for the one that matches the module's
    /// spot.
    pub lines_per_cm: Option<u32>,
}

/// What the app lists of a card.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CardInfo {
    /// Which card.
    pub id: CardKind,
    /// Its name.
    pub name: &'static str,
    /// What burning it answers.
    pub purpose: &'static str,
    /// The size of its first file, which its preview is a view of.
    pub size_mm: Size,
    /// What it is made for.
    pub operations: Vec<Operation>,
    /// For the grey ramp, the burn each patch asks for, 0 to 1, from the
    /// patch of nothing; empty for the others.
    pub steps: Vec<f64>,
}

/// The side of one panel of the dither card, as the command line makes it.
const DITHER_PANEL_MM: (f64, f64) = (20.0, 16.0);

/// The module the setup names, from the profile.
fn module_of<'p>(
    setup: &CardSetup,
    profile: &'p MachineProfile,
) -> Result<&'p ember_core::machine::LaserModule> {
    profile.module(&setup.module).ok_or_else(|| {
        Error::invalid(
            "card",
            "module",
            format!("{} is not a module of {}", setup.module, profile.name),
        )
    })
}

/// The interval a card is made at: the one asked for, which must be
/// offered, or the one that matches the module's spot.
fn interval_of(setup: &CardSetup, profile: &MachineProfile) -> Result<LineInterval> {
    match setup.lines_per_cm {
        Some(lines) => LineInterval::offered(lines).map_err(|error| renamed(error, "lines_per_cm")),
        None => module_of(setup, profile)?.spot_matched_interval(),
    }
}

/// `error`, its problems put under `field`.
fn renamed(error: Error, field: &str) -> Error {
    match error {
        Error::Invalid { what, mut problems } => {
            for problem in &mut problems {
                problem.field = field.to_owned();
            }
            Error::Invalid { what, problems }
        }
        other => other,
    }
}

/// The card `setup` asks for, made for `operation`, with the ticket a
/// grey ramp is read back with.
pub fn make(
    setup: &CardSetup,
    operation: Operation,
    profile: &MachineProfile,
) -> Result<(Card, Option<RampTicket>)> {
    if !setup.card.operations().contains(&operation) {
        return Err(Error::invalid(
            "card",
            "operation",
            format!(
                "the {} card is not made for {operation}",
                setup.card.name().to_lowercase()
            ),
        ));
    }
    let module = module_of(setup, profile)?;
    let interval = interval_of(setup, profile)?;
    let note = Some(setup.material.name.clone());
    match setup.card {
        CardKind::GreyRamp => {
            let ramp = ramp_card::ramp(&RampSpec {
                note,
                ..RampSpec::new(operation, interval)
            })?;
            Ok((ramp.card, Some(ramp.ticket)))
        }
        CardKind::DitherMethods => {
            let panel_mm = Size::new(DITHER_PANEL_MM.0, DITHER_PANEL_MM.1);
            let picture = dither_card::target(interval, panel_mm)?;
            let source = Source::new(&picture);
            let target = Target {
                interval,
                operation: Operation::DitherEngrave,
                burn_result: setup.material.burn_result,
                tone_curve: None,
            };
            let page = Identity::new(panel_mm);
            let panels = Method::ALL
                .iter()
                .map(|&method| {
                    let mut settings = Settings::default();
                    settings.dither.method = method;
                    Ok(Panel {
                        label: method.label().to_uppercase(),
                        raster: ember_photo::process(&source, &settings, &page, &target)?,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok((dither_card::card(&panels, note.as_deref())?, None))
        }
        CardKind::LineIntervals => {
            let intervals = match setup.lines_per_cm {
                Some(_) => {
                    // Round the one asked for: coarser and finer, as for
                    // a spot of that height.
                    interval_card::around_the_spot(interval.get().get())?
                }
                None => interval_card::around_the_spot(module.effective_spot().height.get())?,
            };
            let card = interval_card::intervals(&IntervalSpec {
                operation,
                intervals,
                note,
            })?;
            Ok((card, None))
        }
        CardKind::Legibility => {
            let mut spec = LegibilitySpec::new(operation);
            spec.note = note;
            Ok((legibility_card::legibility(&spec)?, None))
        }
    }
}

/// The size of a card's file.
fn size_of(artwork: &Artwork) -> Size {
    match artwork {
        Artwork::Burn(raster) => raster.physical_size(),
        Artwork::Art(art) => art.size_mm,
    }
}

/// Every card, as made for the first of the profile's modules at the
/// interval that matches its spot.
pub fn cards(profile: &MachineProfile) -> Result<Vec<CardInfo>> {
    let module = profile.modules.first().ok_or_else(|| {
        Error::invalid(
            "machine profile",
            "modules",
            "must list at least one module",
        )
    })?;
    let material = Material::builtin()
        .into_iter()
        .next()
        .ok_or_else(|| Error::other("calibration", "there are no built-in materials"))?;
    CardKind::ALL
        .iter()
        .map(|&card| {
            let setup = CardSetup {
                card,
                material: material.clone(),
                module: module.id.clone(),
                lines_per_cm: None,
            };
            let (made, ticket) = make(&setup, card.operations()[0], profile)?;
            let size_mm = made
                .sheets
                .first()
                .map_or(Size::new(1.0, 1.0), |sheet| size_of(&sheet.artwork));
            Ok(CardInfo {
                id: card,
                name: card.name(),
                purpose: card.purpose(),
                size_mm,
                operations: card.operations().to_vec(),
                steps: ticket.map_or_else(Vec::new, |ticket| {
                    ticket.steps.iter().map(|step| step.burn).collect()
                }),
            })
        })
        .collect()
}

/// Draws a part of a card's first file as it goes to the laser: black
/// where it fires.
pub fn preview(
    setup: &CardSetup,
    profile: &MachineProfile,
    view: &View,
    cancel: Cancel<'_>,
) -> Result<Drawn> {
    render::check_view(view)?;
    let (card, _) = make(setup, setup.card.operations()[0], profile)?;
    render::stop_if(cancel)?;
    let sheet = card
        .sheets
        .first()
        .ok_or_else(|| Error::other("calibration", "the card has no file"))?;
    let image = match &sheet.artwork {
        Artwork::Burn(raster) => {
            let page = raster.physical_size();
            let mut image = render::sample_burn(raster, page, view)?;
            render::clear_outside(&mut image, page, view);
            image
        }
        Artwork::Art(art) => render::paths_drawn(art, |_| [0, 0, 0], view)?,
    };
    Ok(Drawn {
        picture: Picture::Rgba8(image),
        notes: Vec::new(),
    })
}

/// What a file of a card holds.
#[derive(Debug, Clone, PartialEq)]
pub enum CardContent {
    /// Vector artwork, for an SVG.
    Art(VectorArt),
    /// A raster for the laser, for a PNG.
    Burn(BurnRaster),
    /// What reading a grey ramp back needs to know of it, for a JSON
    /// document beside it: `emberline-cli sim read` takes it.
    Ticket(Box<RampTicket>),
}

/// One file of a card.
#[derive(Debug, Clone, PartialEq)]
pub struct CardFile {
    /// Its name, with its extension.
    pub name: String,
    /// What it holds.
    pub content: CardContent,
}

/// The files of a card, and what to do with them.
#[derive(Debug, Clone, PartialEq)]
pub struct CardFiles {
    /// The files, in the order they are written.
    pub files: Vec<CardFile>,
    /// What to do with them at the laser, a step to a line.
    pub next: Vec<String>,
}

/// The files a card comes to: one for each operation it is made for, and
/// for a grey ramp the ticket beside each. Each name starts with the
/// material's id, so that cards for two materials can share a folder.
pub fn files(setup: &CardSetup, profile: &MachineProfile) -> Result<CardFiles> {
    let mut files = Vec::new();
    let mut next: Vec<String> = Vec::new();
    for &operation in setup.card.operations() {
        let (card, ticket) = make(setup, operation, profile)?;
        let mut first = None;
        for sheet in card.sheets {
            let stem = format!("{}-{}", setup.material.id, sheet.name);
            first.get_or_insert_with(|| stem.clone());
            files.push(match sheet.artwork {
                Artwork::Burn(raster) => CardFile {
                    name: format!("{stem}.png"),
                    content: CardContent::Burn(raster),
                },
                Artwork::Art(art) => CardFile {
                    name: format!("{stem}.svg"),
                    content: CardContent::Art(art),
                },
            });
        }
        if let (Some(ticket), Some(stem)) = (ticket, first) {
            files.push(CardFile {
                name: format!("{stem}.json"),
                content: CardContent::Ticket(Box::new(ticket)),
            });
        }
        for step in card.steps {
            if !next.contains(&step) {
                next.push(step);
            }
        }
    }
    Ok(CardFiles { files, next })
}

/// One patch of a ramp read back.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct StepMark {
    /// What the patch asked of the laser, 0 to 1.
    pub burn: f64,
    /// The mark the curve gives it, 0 to 1.
    pub mark: f64,
}

/// A burned grey ramp, read back.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReadBack {
    /// The kind of raster the curve is for.
    pub operation: Operation,
    /// Each patch.
    pub steps: Vec<StepMark>,
    /// The material's tone curve.
    pub tone_curve: ToneCurve,
    /// How much stronger than asked a half burn came out.
    pub dot_gain: f64,
    /// What the person should know about the reading, in sentences.
    pub notes: Vec<String>,
}

/// The ticket of the grey ramp `setup` describes, made for `operation`.
fn ticket_of(
    setup: &CardSetup,
    operation: Operation,
    profile: &MachineProfile,
) -> Result<RampTicket> {
    if setup.card != CardKind::GreyRamp {
        return Err(Error::invalid(
            "card",
            "card",
            "only the grey ramp is read back",
        ));
    }
    let (_, ticket) = make(setup, operation, profile)?;
    ticket.ok_or_else(|| Error::other("calibration", "the grey ramp came without its ticket"))
}

fn read_back(reading: &Reading, ticket: &RampTicket, mut notes: Vec<String>) -> ReadBack {
    let steps = if reading.steps.is_empty() {
        ticket
            .steps
            .iter()
            .map(|step| StepMark {
                burn: step.burn,
                mark: reading.tone_curve.response(step.burn),
            })
            .collect()
    } else {
        reading
            .steps
            .iter()
            .map(|step| StepMark {
                burn: step.burn,
                mark: step.mark,
            })
            .collect()
    };
    if reading.turned {
        notes.push(
            "The card was upside down in the photo, and was read the other way up.".to_owned(),
        );
    }
    notes.extend(reading.warnings.iter().cloned());
    ReadBack {
        operation: reading.operation,
        steps,
        tone_curve: reading.tone_curve.clone(),
        dot_gain: reading.dot_gain(),
        notes,
    }
}

/// Where a grey ramp was found in a photo of it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FoundCard {
    /// The card's corners in the photo, in its pixels: the top-left (the
    /// corner of the larger square), top-right, bottom-right and
    /// bottom-left, whichever way the card is turned in the photo.
    pub corners: [Point; 4],
    /// Whether the card's sides were measured to a fraction of a pixel. If
    /// not, the corners may be a pixel or two out, and are worth a look.
    pub measured: bool,
}

/// What `ember_trace::marks` looks for: the ramp's corner squares, its
/// solid bars and the bare material beside its patches.
fn marked_card(ticket: &RampTicket) -> MarkedCard {
    let place = |area: &ember_sim::card::Area| Place {
        x: area.x,
        y: area.y,
        width: area.width,
        height: area.height,
    };
    MarkedCard {
        size_mm: ticket.size_mm,
        first_corner_mm: ticket.first_corner_mm,
        corner_mm: ticket.corner_mm,
        solid_mm: ticket
            .steps
            .iter()
            .flat_map(|step| step.full_mm.iter().map(place))
            .collect(),
        bare_mm: ticket
            .steps
            .iter()
            .flat_map(|step| step.untouched_mm.iter().map(place))
            .collect(),
    }
}

/// Looks for a burned grey ramp in a photo of it. `None` if it cannot be
/// found: then a person places its corners.
pub fn find_card(
    setup: &CardSetup,
    operation: Operation,
    photo: &Picture,
    profile: &MachineProfile,
) -> Result<Option<FoundCard>> {
    let ticket = ticket_of(setup, operation, profile)?;
    Ok(find_ramp(photo, &ticket))
}

/// Looks for the grey ramp `ticket` describes in a photo of it, as
/// [`find_card`] does: for the command line, which has the ticket.
pub fn find_ramp(photo: &Picture, ticket: &RampTicket) -> Option<FoundCard> {
    // The finder tries marks darker and lighter than the material both, so
    // which side is the ink makes no difference here.
    let source = TraceSource::new(photo, Ink::Dark);
    marks::find_card(&source, &marked_card(ticket)).map(|found| FoundCard {
        corners: found.corners.map(|corner| Point {
            x: corner.x,
            y: corner.y,
        }),
        measured: found.measured,
    })
}

/// Reads a burned grey ramp from a photo of it. `corners` are the card's
/// corners in the photo, in its pixels, as [`find_card`] gives them; with
/// none, the photo is taken to be cropped to the card.
pub fn read_photo(
    setup: &CardSetup,
    operation: Operation,
    photo: &Picture,
    corners: Option<[Point; 4]>,
    profile: &MachineProfile,
) -> Result<ReadBack> {
    let ticket = ticket_of(setup, operation, profile)?;
    let corners = corners.map(|corners| corners.map(|corner| PathPoint::new(corner.x, corner.y)));
    let reading = readback::read_ramp(photo, &ticket, corners)?;
    Ok(read_back(
        &reading,
        &ticket,
        vec![
            "Read from the photo: the untouched patch and the fully burned patch set the two \
             ends of the scale."
                .to_owned(),
        ],
    ))
}

/// Reads a burned grey ramp by eye: `first` is the first patch on which
/// anything shows, `last` the last that can still be told from the one
/// after it, both counted from the patch of nothing as 0.
pub fn read_steps(
    setup: &CardSetup,
    operation: Operation,
    first: usize,
    last: usize,
    profile: &MachineProfile,
) -> Result<ReadBack> {
    let ticket = ticket_of(setup, operation, profile)?;
    let reading = readback::read_taps(&ticket, first, last).map_err(|error| match error {
        Error::Invalid { what, mut problems } => {
            for problem in &mut problems {
                problem.field = match problem.field.as_str() {
                    "first" => "first_visible".to_owned(),
                    "last" => "last_distinct".to_owned(),
                    other => other.to_owned(),
                };
            }
            Error::Invalid { what, problems }
        }
        other => other,
    })?;
    Ok(read_back(
        &reading,
        &ticket,
        vec![
            "Read by eye from two patches: a straight line between them stands in for the \
             patches in between. A photo of the card reads every one."
                .to_owned(),
        ],
    ))
}

// ---------------------------------------------------------------------------
// The import check.

/// The side of the squares of the import check, in millimetres.
pub const IMPORT_SQUARE_MM: f64 = 100.0;

/// The interval of the import check's PNG, in lines per cm.
pub const IMPORT_LINES_PER_CM: u32 = 125;

/// One thing to look for once a calibration file is in the control
/// software.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImportCheck {
    /// Which check.
    pub id: &'static str,
    /// The files it is about.
    pub file: String,
    /// What to look for.
    pub look_for: String,
    /// What to do if it is not so, when there is something to do.
    pub if_not: Option<String>,
}

/// The names of the import check's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportNames {
    /// The square, as an SVG.
    pub square_svg: String,
    /// The eight layer colours, filled.
    pub filled_svg: String,
    /// The eight layer colours, scored.
    pub scored_svg: String,
    /// The square, as a PNG.
    pub square_png: String,
}

impl ImportNames {
    /// The names for squares of `size_mm`.
    pub fn new(size_mm: f64) -> Self {
        Self {
            square_svg: format!("square-{}mm.svg", crate::check::plain(size_mm)),
            filled_svg: "layers-filled.svg".to_owned(),
            scored_svg: "layers-scored.svg".to_owned(),
            square_png: format!("square-{}mm.png", crate::check::plain(size_mm)),
        }
    }
}

/// What to look for with each file, for squares of `size_mm` and a PNG
/// that engraves at `raster`, the size asked for snapped to whole lines.
/// The two settings named are xTool's own labels (`docs/xtool-facts.md`).
pub fn import_checks(names: &ImportNames, size_mm: f64, raster: Size) -> Vec<ImportCheck> {
    let size = crate::check::plain(size_mm);
    let hundredths = |mm: Mm| crate::check::plain((mm.get() * 100.0).round() / 100.0);
    vec![
        ImportCheck {
            id: "svg_size",
            file: names.square_svg.clone(),
            look_for: format!(
                "It should measure {size} x {size} mm, with its corner mark at the top left."
            ),
            if_not: Some(
                "Change \"DPI value for SVG import\" under Import Setting and import it again."
                    .to_owned(),
            ),
        },
        ImportCheck {
            id: "layers",
            file: format!("{} and {}", names.filled_svg, names.scored_svg),
            look_for: "Eight squares, black first. Each should be on a layer of its own. \
                       Engraved as a fill, the black one should keep the hole in its middle."
                .to_owned(),
            if_not: None,
        },
        ImportCheck {
            id: "png_size",
            file: names.square_png.clone(),
            look_for: format!(
                "It should measure {} x {} mm. Its three fine patches are lines and dots one \
                 pixel wide: engraved pixel for pixel (bitmap mode \"Passthrough\") they come \
                 out even; resampled, they show bands.",
                hundredths(raster.width),
                hundredths(raster.height)
            ),
            if_not: None,
        },
    ]
}

/// The files of the import check: a square of `size_mm` as an SVG and as a
/// PNG at `lines_per_cm`, and the eight layer colours filled and scored;
/// with what to look for in each.
pub fn import_files(size_mm: f64, lines_per_cm: u32) -> Result<(Vec<CardFile>, Vec<ImportCheck>)> {
    let side = Mm::new(size_mm);
    let pitch = LineInterval::offered(lines_per_cm)?;
    let names = ImportNames::new(size_mm);
    let raster = ember_export::calibration::raster_square(side, pitch)?;
    let checks = import_checks(&names, size_mm, raster.physical_size());
    let files = vec![
        CardFile {
            name: names.square_svg,
            content: CardContent::Art(ember_export::calibration::square(side)?),
        },
        CardFile {
            name: names.filled_svg,
            content: CardContent::Art(ember_export::calibration::layer_swatches(
                Operation::FillEngrave,
            )?),
        },
        CardFile {
            name: names.scored_svg,
            content: CardContent::Art(ember_export::calibration::layer_swatches(Operation::Score)?),
        },
        CardFile {
            name: names.square_png,
            content: CardContent::Burn(raster),
        },
    ];
    Ok((files, checks))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(card: CardKind) -> CardSetup {
        let profile = MachineProfile::xtool_s1();
        CardSetup {
            card,
            material: Material::builtin().into_iter().next().unwrap(),
            module: profile.modules[0].id.clone(),
            lines_per_cm: None,
        }
    }

    #[test]
    fn every_card_is_made_and_listed() {
        let profile = MachineProfile::xtool_s1();
        let cards = cards(&profile).unwrap();
        assert_eq!(cards.len(), 4);
        assert_eq!(cards[0].steps.first(), Some(&0.0));
        assert_eq!(cards[0].steps.last(), Some(&1.0));
        for card in &cards {
            assert!(card.size_mm.width.get() > 10.0, "{card:?}");
            let made = files(&setup(card.id), &profile).unwrap();
            assert!(!made.files.is_empty() && !made.next.is_empty(), "{card:?}");
            for file in &made.files {
                assert!(
                    file.name
                        .starts_with(&setup(card.id).material.id.to_string())
                );
            }
        }
        // The ramp is two files and a ticket for each.
        let ramp = files(&setup(CardKind::GreyRamp), &profile).unwrap();
        let tickets = ramp
            .files
            .iter()
            .filter(|f| matches!(f.content, CardContent::Ticket(_)))
            .count();
        assert_eq!(tickets, 2);
    }

    #[test]
    fn a_ramp_read_by_eye_names_the_fields_the_app_asked_with() {
        let profile = MachineProfile::xtool_s1();
        let ramp = setup(CardKind::GreyRamp);
        let read = read_steps(&ramp, Operation::DitherEngrave, 3, 15, &profile).unwrap();
        assert_eq!(read.steps.len(), 21);
        assert_eq!(read.steps[0].mark, 0.0);
        assert_eq!(read.steps[20].mark, 1.0);
        let error = read_steps(&ramp, Operation::DitherEngrave, 0, 15, &profile).unwrap_err();
        assert_eq!(error.problems()[0].field, "first_visible");
        let error = read_steps(&ramp, Operation::Score, 3, 15, &profile).unwrap_err();
        assert_eq!(error.problems()[0].field, "operation");
        let other = setup(CardKind::Legibility);
        assert!(read_steps(&other, Operation::FillEngrave, 3, 15, &profile).is_err());
    }

    #[test]
    fn an_interval_not_offered_is_a_problem_of_the_setup() {
        let profile = MachineProfile::xtool_s1();
        let mut ramp = setup(CardKind::GreyRamp);
        ramp.lines_per_cm = Some(5);
        let error = files(&ramp, &profile).unwrap_err();
        assert_eq!(error.problems()[0].field, "lines_per_cm");
    }

    #[test]
    fn a_card_preview_is_black_where_the_laser_fires() {
        let profile = MachineProfile::xtool_s1();
        let info = &cards(&profile).unwrap()[0];
        let view = View {
            area: crate::draft::Rect {
                x: 0.0,
                y: 0.0,
                width: info.size_mm.width.get(),
                height: info.size_mm.height.get(),
            },
            size_px: ember_core::geometry::PixelSize::new(200, 150),
        };
        let drawn = preview(&setup(CardKind::GreyRamp), &profile, &view, &|| false).unwrap();
        let Picture::Rgba8(image) = drawn.picture else {
            panic!("an RGBA preview")
        };
        let darkest = image.as_slice().iter().map(|p| p[0]).min().unwrap();
        let lightest = image.as_slice().iter().map(|p| p[0]).max().unwrap();
        assert!(darkest < 40 && lightest > 215, "{darkest} {lightest}");
    }

    #[test]
    fn the_import_check_says_what_each_file_should_measure() {
        let (files, checks) = import_files(100.0, 125).unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "square-100mm.svg",
                "layers-filled.svg",
                "layers-scored.svg",
                "square-100mm.png"
            ]
        );
        assert!(checks[0].look_for.contains("100 x 100 mm"));
        assert!(
            checks[2].look_for.contains("100 x 100 mm"),
            "{}",
            checks[2].look_for
        );
        let odd = import_checks(&ImportNames::new(33.3), 33.3, Size::new(33.36, 33.36));
        assert!(odd[0].look_for.contains("33.3 x 33.3 mm"));
        assert!(odd[2].look_for.contains("33.36 x 33.36 mm"));
    }

    // ---- A grey ramp found in a photo of it, and read.

    mod photographed {
        use super::*;
        use ember_core::raster::BurnPixels;
        use ember_core::vector::Point as PathPoint;
        use ember_fixtures::paper::{
            Homography, Lighting, Shot, busy_desk, photograph, photograph_over,
        };
        use ember_fixtures::render::Plane;

        /// Pixels per millimetre the burned card is drawn at.
        const PX_PER_MM: f64 = 10.0;
        /// Bare material round the card, in millimetres.
        const MARGIN_MM: f64 = 12.0;

        /// The grey ramp for dots, burned: the share of each pixel the
        /// laser marked, on a piece of material larger than the card.
        fn burned(profile: &MachineProfile) -> (Plane, RampTicket) {
            let (card, ticket) = make(
                &setup(CardKind::GreyRamp),
                Operation::DitherEngrave,
                profile,
            )
            .unwrap();
            let ticket = ticket.expect("a ramp comes with its ticket");
            let Artwork::Burn(raster) = &card.sheets[0].artwork else {
                panic!("a ramp is a raster");
            };
            let pitch = raster.physical_size().width.get() / f64::from(raster.size().width);
            let on = |x: u32, y: u32| -> f64 {
                match &raster.pixels {
                    BurnPixels::Dithered(bits) => {
                        f64::from(u8::from(bits.get(x, y).copied().unwrap_or(false)))
                    }
                    BurnPixels::Grayscale(levels) => {
                        f64::from(levels.get(x, y).copied().unwrap_or(0)) / 255.0
                    }
                }
            };
            let size = |mm: f64| ((mm + 2.0 * MARGIN_MM) * PX_PER_MM) as u32;
            let (width, height) = (ticket.size_mm.width.get(), ticket.size_mm.height.get());
            // Each pixel of the plane is the mean of the laser's pixels in it.
            let plane = Plane::from_fn(size(width), size(height), |x, y| {
                let mm = |at: u32| f64::from(at) / PX_PER_MM - MARGIN_MM;
                let first = |mm: f64| (mm / pitch).floor().max(0.0) as u32;
                let (left, top) = (first(mm(x)), first(mm(y)));
                let (right, bottom) = (first(mm(x + 1)), first(mm(y + 1)));
                let (mut sum, mut count) = (0.0, 0.0);
                for ry in top..bottom.max(top + 1) {
                    for rx in left..right.max(left + 1) {
                        let inside =
                            mm(x) >= 0.0 && mm(y) >= 0.0 && mm(x) < width && mm(y) < height;
                        sum += if inside { on(rx, ry) } else { 0.0 };
                        count += 1.0;
                    }
                }
                sum / count
            })
            .unwrap();
            (plane, ticket)
        }

        fn shot(corners: [PathPoint; 4]) -> Shot {
            Shot {
                width: 1600,
                height: 1200,
                paper: 0.62,
                ink: 0.06,
                desk: 0.25,
                lighting: Lighting::EVEN,
                blur_passes: 1,
                noise: 0.008,
                corners: Some(corners),
                seed: 5,
            }
        }

        /// Where the card's corners are in a photo taken with `corners`.
        fn truth(plane: &Plane, ticket: &RampTicket, corners: [PathPoint; 4]) -> [PathPoint; 4] {
            let to_photo = Homography::rectangle_to_quad(
                f64::from(plane.width()),
                f64::from(plane.height()),
                corners,
            )
            .unwrap();
            let (width, height) = (ticket.size_mm.width.get(), ticket.size_mm.height.get());
            [(0.0, 0.0), (width, 0.0), (width, height), (0.0, height)].map(|(x, y)| {
                to_photo.apply(PathPoint::new(
                    (x + MARGIN_MM) * PX_PER_MM,
                    (y + MARGIN_MM) * PX_PER_MM,
                ))
            })
        }

        /// Finds the card in `photo`, holds its corners to the truth, and
        /// reads it at the corners found: the reading is the one the true
        /// corners give.
        fn found_and_read(
            photo: ember_core::raster::GrayImage,
            truth: [PathPoint; 4],
            within: f64,
        ) {
            let profile = MachineProfile::xtool_s1();
            let setup = setup(CardKind::GreyRamp);
            let photo = Picture::Gray8(photo);
            let found = find_card(&setup, Operation::DitherEngrave, &photo, &profile)
                .unwrap()
                .expect("the card is found");
            assert!(found.measured, "{found:?}");
            for (index, (corner, truth)) in found.corners.iter().zip(truth).enumerate() {
                let off = PathPoint::new(corner.x, corner.y).distance(truth);
                assert!(
                    off <= within,
                    "corner {index} is {off:.2} px out: {found:?}"
                );
            }
            let read = read_photo(
                &setup,
                Operation::DitherEngrave,
                &photo,
                Some(found.corners),
                &profile,
            )
            .unwrap();
            let truly = truth.map(|corner| Point {
                x: corner.x,
                y: corner.y,
            });
            let expected = read_photo(
                &setup,
                Operation::DitherEngrave,
                &photo,
                Some(truly),
                &profile,
            )
            .unwrap();
            assert!(
                !read.notes.iter().any(|note| note.contains("upside down")),
                "{:?}",
                read.notes
            );
            for (step, expected) in read.steps.iter().zip(&expected.steps) {
                assert!(
                    (step.mark - expected.mark).abs() < 0.02,
                    "at {}: {} where the true corners read {}",
                    step.burn,
                    step.mark,
                    expected.mark
                );
            }
        }

        const SLANTED: [PathPoint; 4] = [
            PathPoint::new(260.0, 260.0),
            PathPoint::new(1380.0, 180.0),
            PathPoint::new(1450.0, 900.0),
            PathPoint::new(190.0, 960.0),
        ];

        #[test]
        fn a_ramp_photographed_at_an_angle_is_found_and_read() {
            let (plane, ticket) = burned(&MachineProfile::xtool_s1());
            let photo = photograph(&plane, &shot(SLANTED)).unwrap();
            found_and_read(photo, truth(&plane, &ticket, SLANTED), 1.0);
        }

        #[test]
        fn a_ramp_in_uneven_light_is_found_and_read() {
            let (plane, ticket) = burned(&MachineProfile::xtool_s1());
            let mut dim = shot(SLANTED);
            dim.lighting = Lighting {
                near: 1.0,
                far: 0.4,
                direction: PathPoint::new(1.0, 0.3),
                vignette: 0.3,
            };
            let photo = photograph(&plane, &dim).unwrap();
            found_and_read(photo, truth(&plane, &ticket, SLANTED), 1.0);
        }

        #[test]
        fn a_ramp_turned_in_the_photo_is_found_the_right_way_up() {
            let (plane, ticket) = burned(&MachineProfile::xtool_s1());
            // Half a turn: the card upside down. The read-back would turn
            // it itself, from a photo cropped to it; found, it never has to.
            let mut turned = SLANTED;
            turned.rotate_left(2);
            let photo = photograph(&plane, &shot(turned)).unwrap();
            found_and_read(photo, truth(&plane, &ticket, turned), 1.0);
            // A quarter turn, the card standing on end in a photo taken
            // the other way round.
            let standing = [
                PathPoint::new(1050.0, 120.0),
                PathPoint::new(1120.0, 1100.0),
                PathPoint::new(480.0, 1150.0),
                PathPoint::new(420.0, 90.0),
            ];
            let photo = photograph(&plane, &shot(standing)).unwrap();
            found_and_read(photo, truth(&plane, &ticket, standing), 1.0);
        }

        #[test]
        fn a_ramp_on_a_busy_desk_is_found_and_read() {
            let (plane, ticket) = burned(&MachineProfile::xtool_s1());
            let middle = PathPoint::new(800.0, 600.0);
            let smaller = SLANTED.map(|corner| middle + (corner - middle) * 0.75);
            for seed in [7, 8] {
                let desk = busy_desk(1600, 1200, seed).unwrap();
                let photo = photograph_over(&plane, &shot(smaller), &desk).unwrap();
                found_and_read(photo, truth(&plane, &ticket, smaller), 1.0);
            }
        }

        #[test]
        fn a_photo_without_the_ramp_finds_nothing() {
            let profile = MachineProfile::xtool_s1();
            let desk = busy_desk(1600, 1200, 9).unwrap();
            let photo = Picture::Gray8(
                photograph(
                    &desk,
                    &Shot {
                        corners: None,
                        ..shot(SLANTED)
                    },
                )
                .unwrap(),
            );
            let found = find_card(
                &setup(CardKind::GreyRamp),
                Operation::DitherEngrave,
                &photo,
                &profile,
            )
            .unwrap();
            assert_eq!(found, None);
            // Only the grey ramp is looked for.
            assert!(
                find_card(
                    &setup(CardKind::DitherMethods),
                    Operation::DitherEngrave,
                    &photo,
                    &profile
                )
                .is_err()
            );
        }
    }
}
