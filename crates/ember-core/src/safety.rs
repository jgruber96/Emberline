//! The do-not-laser list: materials that reputable sources say not to put
//! under a laser, and why (brief section 5).
//!
//! Lasers start fires, and some materials give off toxic or corrosive gas
//! when they burn. Emberline keeps a list of those and warns when a
//! material's name matches one. PVC and vinyl head it.
//!
//! The list is built from published sources and nothing else: every entry
//! names the pages it rests on, each of which was read on 2026-12-08, and
//! [`docs/do-not-laser.md`](https://github.com/jgruber96/Emberline/blob/main/docs/do-not-laser.md)
//! sets out what each page says, where the sources disagree, and what was
//! left off the list and why. A test holds this module and that document
//! together.
//!
//! Three things the list is not:
//!
//! - **It is not a list of what is safe.** A name that matches nothing has
//!   not been cleared. xTool's own safety page for the S1 says not to
//!   process a material you cannot identify at all, and that advice is not
//!   one this module can give by matching a name.
//! - **It is a warning, not a lock.** [`check`] says what matches; the
//!   command line and the app show it. Nothing here refuses a job.
//! - **It matches names, so it can be wrong both ways.** "PVC-free" in a
//!   name still matches PVC. An unlabelled offcut matches nothing.
//!
//! ```
//! use ember_core::safety;
//!
//! let matches = safety::check("White vinyl sticker sheet");
//! assert_eq!(matches[0].id, "pvc");
//! assert!(safety::check("Birch plywood").is_empty());
//! ```

use serde::Serialize;

use crate::material::Material;

/// A published page that the list rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Source {
    /// The key entries refer to it by.
    pub id: &'static str,
    /// Who published it.
    pub publisher: &'static str,
    /// Its title.
    pub title: &'static str,
    /// Where it is.
    pub url: &'static str,
    /// The date the page itself shows, in its own words; empty if it shows
    /// none.
    pub dated: &'static str,
}

/// A material that reputable sources say not to laser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DoNotLaser {
    /// A short key that stays the same if the wording changes.
    pub id: &'static str,
    /// What the material is called.
    pub name: &'static str,
    /// The names it is matched by: the words and phrases a material's name
    /// may contain, in lower case. They are the sources' own names for it,
    /// the trade names a source gives, and its ordinary synonyms and
    /// spellings; `docs/do-not-laser.md` says which is which.
    pub names: &'static [&'static str],
    /// What goes wrong, as the sources state it.
    pub danger: &'static str,
    /// What qualifies the entry: where sources disagree, or when the
    /// material is fine after all. Empty if nothing does.
    pub note: &'static str,
    /// The keys of the [`Source`]s that say so.
    pub sources: &'static [&'static str],
}

/// The date every source was read.
pub const SOURCES_READ: &str = "2026-12-08";

/// The pages the list rests on.
pub const SOURCES: [Source; 14] = [
    Source {
        id: "xtool-s1",
        publisher: "xTool Support Center",
        title: "S1 Safety First (Important)",
        url: "https://support.xtool.com/article/1037",
        dated: "Updated Apr 15, 2024",
    },
    Source {
        id: "xtool-d1",
        publisher: "xTool Support Center",
        title: "Safety Guide for xTool D1 Laser Cutting & Engraving",
        url: "https://support.xtool.com/article/354",
        dated: "Updated Jul 26, 2023",
    },
    Source {
        id: "xtool-plastics",
        publisher: "xTool Academy",
        title: "Laser Engraving Plastic: Safe Plastics, Lasers & Settings",
        url: "https://www.xtool.com/blogs/xtool-academy/laser-cutting-engraving-plastic",
        dated: "Updated on November 20, 2026",
    },
    Source {
        id: "xtool-materials",
        publisher: "xTool Academy",
        title: "The Complete Laser Cutting Materials List",
        url: "https://www.xtool.com/blogs/xtool-academy/laser-cutting-materials-list",
        dated: "Updated on November 05, 2026",
    },
    Source {
        id: "xtool-leather",
        publisher: "xTool Academy",
        title: "Laser Cutting Leather: Your Complete Guide",
        url: "https://www.xtool.com/blogs/xtool-academy/laser-cutting-leather",
        dated: "Updated on November 21, 2026",
    },
    Source {
        id: "trotec",
        publisher: "Trotec Laser",
        title: "Laser Technology in education",
        url: "https://www.troteclaser.com/static/ebook/2025-09-eBook-education-EN.pdf",
        dated: "Issue 09/2025",
    },
    Source {
        id: "thunder",
        publisher: "Thunder Laser USA",
        title: "Which Materials Are Not Suitable for Laser Cutting and Engraving?",
        url: "https://www.thunderlaserusa.com/blog/which-materials-are-not-suitable-for-laser-cutting-and-engraving",
        dated: "Published March 31, 2026; updated September 13, 2026",
    },
    Source {
        id: "omtech",
        publisher: "OMTech Help Center",
        title: "K40+ Desktop Laser: Safety First",
        url: "https://support.omtech.com/hc/en-us/articles/39395976026137-K40-Desktop-Laser-Safety-First",
        dated: "",
    },
    Source {
        id: "cmu",
        publisher: "Carnegie Mellon University, Environmental Health and Safety",
        title: "Laser Cutter Safety - Guideline",
        url: "https://www.cmu.edu/ehs/Guidelines/ehs-guideline-laser-cutter-safety-v.11.pdf",
        dated: "Revision 12, 11/09/2026",
    },
    Source {
        id: "mit",
        publisher: "Massachusetts Institute of Technology, Environment, Health and Safety",
        title: "Laser Cutter Safety Guidance",
        url: "https://ehs.mit.edu/wp-content/uploads/MITEHS_Laser_Cutter_Guidance.pdf",
        dated: "January 8, 2024",
    },
    Source {
        id: "umich",
        publisher: "University of Michigan, Environment, Health and Safety",
        title: "Makerspace Guideline",
        url: "https://ehs.umich.edu/wp-content/uploads/2018/09/MakerspaceGuideline.pdf",
        dated: "Revised 08/03/21",
    },
    Source {
        id: "ufl",
        publisher: "University of Florida, Environmental Health and Safety",
        title: "Laser Cutter Materials",
        url: "https://www.ehs.ufl.edu/wp-content/uploads/2021/06/Laser-Cutter-Materials.pdf",
        dated: "",
    },
    Source {
        id: "niosh-1997",
        publisher: "National Institute for Occupational Safety and Health (Kiefer and Moss, \
                    Journal of Laser Applications 9(1))",
        title: "Laser Generated Air Contaminants Released During Laser Cutting of Fabrics and \
                Polymers",
        url: "https://stacks.cdc.gov/view/cdc/189415",
        dated: "February 1997",
    },
    Source {
        id: "niosh-1999",
        publisher: "National Institute for Occupational Safety and Health",
        title: "Health Hazard Evaluation Report HETA 99-0109-2754",
        url: "https://stacks.cdc.gov/view/cdc/170986",
        dated: "October 1999",
    },
];

/// The list, most serious and most certain first. PVC and vinyl head it, as
/// the brief asks.
pub const DO_NOT_LASER: [DoNotLaser; 15] = [
    DoNotLaser {
        id: "pvc",
        name: "PVC and vinyl",
        names: &[
            "pvc",
            "upvc",
            "cpvc",
            "vinyl",
            "polyvinyl chloride",
            "sintra",
            "cintra",
            "kydex",
            "forex",
            "komatex",
            "palight",
            "celtec",
        ],
        danger: "Gives off hydrogen chloride, which is toxic to breathe and becomes hydrochloric \
                 acid inside the machine, where it corrodes the optics and rails. xTool's safety \
                 page for the S1 says not to engrave or cut anything that contains it.",
        note: "",
        sources: &[
            "xtool-s1",
            "xtool-plastics",
            "xtool-materials",
            "thunder",
            "omtech",
            "mit",
            "cmu",
            "umich",
            "ufl",
            "niosh-1997",
            "niosh-1999",
        ],
    },
    DoNotLaser {
        id: "artificial-leather",
        name: "Artificial leather",
        names: &[
            "artificial leather",
            "faux leather",
            "synthetic leather",
            "imitation leather",
            "pleather",
            "leatherette",
            "vegan leather",
            "pu leather",
        ],
        danger: "Much of it is PVC on a fabric backing, and gives off the same corrosive gas as \
                 any other PVC.",
        note: "xTool's leather guide says artificial leather with no PVC or vinyl in it can be \
               cut. Use one only if its maker says what it is made of.",
        sources: &[
            "xtool-leather",
            "xtool-plastics",
            "xtool-d1",
            "xtool-materials",
            "thunder",
            "trotec",
            "umich",
        ],
    },
    DoNotLaser {
        id: "halogens",
        name: "Other materials that contain chlorine or another halogen",
        names: &[
            "neoprene",
            "pvb",
            "polyvinyl butyral",
            "chlorinated",
            "halogenated",
            "flame retardant",
            "fire retardant",
        ],
        danger: "Gives off corrosive, toxic gases, as PVC does. Neoprene is one such material, \
                 and so are flame-retardant materials that contain bromine.",
        note: "",
        sources: &["xtool-s1", "mit", "ufl", "trotec", "omtech"],
    },
    DoNotLaser {
        id: "ptfe",
        name: "PTFE (Teflon) and other fluoropolymers",
        names: &["ptfe", "teflon", "fluoropolymer"],
        danger: "Gives off hydrogen fluoride and other fluorine compounds; breathing the fumes \
                 causes polymer fume fever.",
        note: "The University of Michigan's list permits thin sheet with good ventilation. The \
               other sources say not to.",
        sources: &[
            "xtool-plastics",
            "thunder",
            "cmu",
            "ufl",
            "trotec",
            "omtech",
        ],
    },
    DoNotLaser {
        id: "foam",
        name: "Polystyrene and polypropylene foam",
        names: &[
            "polystyrene",
            "styrofoam",
            "foam core",
            "foamcore",
            "foam board",
            "polypropylene foam",
        ],
        danger: "Catches fire readily and melts rather than cuts: a leading cause of fires in \
                 laser cutters. Polystyrene also gives off styrene.",
        note: "",
        sources: &[
            "xtool-plastics",
            "xtool-materials",
            "xtool-d1",
            "umich",
            "ufl",
            "mit",
        ],
    },
    DoNotLaser {
        id: "abs",
        name: "ABS",
        names: &["abs", "acrylonitrile butadiene styrene"],
        danger: "Gives off hydrogen cyanide and styrene; it melts, leaves a sticky deposit and \
                 tends to catch fire.",
        note: "Contested. Thunder Laser calls it workable with strong extraction, and OMTech's \
               page lists it as safe to use; xTool's guide says to mark it with an ultraviolet \
               laser only, never a diode.",
        sources: &["xtool-plastics", "xtool-d1", "umich", "ufl"],
    },
    DoNotLaser {
        id: "polycarbonate",
        name: "Polycarbonate",
        names: &["polycarbonate", "lexan", "makrolon"],
        danger: "Cuts very poorly: it discolours, chars and catches fire, and its smoke is \
                 harmful.",
        note: "Contested. Thunder Laser calls it a poor cut rather than a danger, and xTool's \
               guide for the D1 lists thin sheet as cuttable.",
        sources: &[
            "xtool-s1",
            "xtool-materials",
            "xtool-d1",
            "xtool-plastics",
            "umich",
            "mit",
            "cmu",
            "omtech",
        ],
    },
    DoNotLaser {
        id: "hdpe",
        name: "HDPE",
        names: &["hdpe", "high density polyethylene", "milk bottle"],
        danger: "Melts into a sticky mass and catches fire easily.",
        note: "Contested. OMTech's page lists it as safe to use.",
        sources: &["xtool-materials", "xtool-plastics", "xtool-d1", "umich"],
    },
    DoNotLaser {
        id: "fibreglass",
        name: "Fibreglass",
        names: &["fiberglass", "fibreglass", "glass fibre", "glass fiber"],
        danger: "The resin that binds it burns into hazardous fumes, and the glass itself does \
                 not cut.",
        note: "Thunder Laser says thin sheet can be worked with heavy extraction, and that it \
               is not worth doing.",
        sources: &["xtool-plastics", "umich", "thunder"],
    },
    DoNotLaser {
        id: "carbon-fibre",
        name: "Carbon fibre in resin",
        names: &["carbon fiber", "carbon fibre"],
        danger: "The resin or coating gives off noxious fumes.",
        note: "The University of Michigan's list permits bare carbon fibre with no coating; \
               Thunder Laser calls the coated kind workable with extraction.",
        sources: &[
            "xtool-plastics",
            "xtool-materials",
            "xtool-d1",
            "umich",
            "trotec",
        ],
    },
    DoNotLaser {
        id: "resins",
        name: "Epoxy and phenolic resins",
        names: &["epoxy", "phenolic"],
        danger: "Burn into hazardous fumes.",
        note: "",
        sources: &["trotec", "omtech", "xtool-plastics"],
    },
    DoNotLaser {
        id: "beryllium",
        name: "Beryllium oxide and beryllium alloys",
        names: &["beryllium", "beryllia"],
        danger: "Its dust and fume cause chronic beryllium disease, a disease of the lungs.",
        note: "",
        sources: &["thunder", "trotec", "omtech"],
    },
    DoNotLaser {
        id: "galvanized",
        name: "Galvanized metal",
        names: &["galvanized", "galvanised"],
        danger: "The zinc coating vaporizes into zinc oxide fumes, which cause metal fume fever.",
        note: "",
        sources: &["xtool-materials", "thunder"],
    },
    DoNotLaser {
        id: "chrome-tanned-leather",
        name: "Chrome-tanned leather",
        names: &["chrome tanned", "chromium tanned"],
        danger: "Tanned with chromium salts. The sources that give a reason name chromium(VI) \
                 in the fumes.",
        note: "Contested. xTool's guides say to avoid it without saying why, and Thunder Laser \
               calls it workable with extraction. Vegetable-tanned leather is the safe choice.",
        sources: &["xtool-leather", "xtool-materials", "trotec", "thunder"],
    },
    DoNotLaser {
        id: "polyurethane",
        name: "Polyurethane",
        names: &["polyurethane"],
        danger: "Gives off hydrogen cyanide and isocyanates.",
        note: "xTool's pages disagree: its plastics guide says never, and its leather guide \
               says polyurethane-based artificial leather can be cut.",
        sources: &["xtool-plastics", "ufl"],
    },
];

impl DoNotLaser {
    /// The sources this entry rests on.
    pub fn sources(&self) -> impl Iterator<Item = &'static Source> {
        self.sources.iter().filter_map(|id| source(id))
    }

    /// Whether `name` is a name for this material: whether it contains one
    /// of [`DoNotLaser::names`] as a whole word or phrase, whatever its
    /// capitals and punctuation.
    pub fn matches(&self, name: &str) -> bool {
        let name = normalized(name);
        self.names
            .iter()
            .any(|term| name.contains(&format!(" {term} ")))
    }
}

/// The source with the key `id`, if there is one.
pub fn source(id: &str) -> Option<&'static Source> {
    SOURCES.iter().find(|source| source.id == id)
}

/// The entries of the list that a material's name matches, in the list's
/// order; none if it matches nothing. Matching nothing does not make a
/// material safe: see the [module documentation](self).
pub fn check(name: &str) -> Vec<&'static DoNotLaser> {
    DO_NOT_LASER
        .iter()
        .filter(|entry| entry.matches(name))
        .collect()
}

/// `name` in the form names are compared in: lower case, every run of
/// anything but letters and digits turned into one space, and a space at
/// each end, so that a term can be looked for as a whole word.
fn normalized(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 2);
    out.push(' ');
    for character in name.chars().flat_map(char::to_lowercase) {
        if character.is_alphanumeric() {
            out.push(character);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

impl Material {
    /// The entries of the do-not-laser list that this material's name
    /// matches. Show them to the person before anything is engraved.
    pub fn do_not_laser(&self) -> Vec<&'static DoNotLaser> {
        check(&self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The document that cites the sources, as committed.
    const DOCUMENT: &str = include_str!("../../../docs/do-not-laser.md");

    fn ids(name: &str) -> Vec<&'static str> {
        check(name).iter().map(|entry| entry.id).collect()
    }

    #[test]
    fn pvc_and_vinyl_head_the_list() {
        assert_eq!(DO_NOT_LASER[0].id, "pvc");
        assert_eq!(DO_NOT_LASER[0].name, "PVC and vinyl");
        for name in [
            "PVC",
            "pvc pipe",
            "White vinyl sticker sheet",
            "Self-adhesive Vinyl",
            "uPVC",
            "Polyvinyl chloride (rigid)",
            "Sintra board, 3 mm",
            "Kydex",
        ] {
            assert_eq!(ids(name), ["pvc"], "{name}");
        }
    }

    #[test]
    fn a_name_matches_as_whole_words_whatever_its_capitals_and_punctuation() {
        assert_eq!(ids("ABS"), ["abs"]);
        assert_eq!(ids("abs plastic, black"), ["abs"]);
        assert_eq!(ids("Acrylonitrile-Butadiene-Styrene"), ["abs"]);
        // The letters inside another word are not the material.
        for innocent in ["Cabs", "absolute black granite", "Labs", "slabs of slate"] {
            assert!(check(innocent).is_empty(), "{innocent}");
        }
        assert_eq!(ids("LEXAN (polycarbonate)"), ["polycarbonate"]);
        assert_eq!(ids("Foam-core board"), ["foam"]);
        assert_eq!(ids("  styrofoam  "), ["foam"]);
        assert_eq!(ids("Chrome-Tanned Leather"), ["chrome-tanned-leather"]);
        assert_eq!(ids("Galvanised steel"), ["galvanized"]);
        assert_eq!(ids("galvanized-steel tag"), ["galvanized"]);
        assert_eq!(ids("PTFE tape"), ["ptfe"]);
        assert_eq!(ids("Carbon fibre plate"), ["carbon-fibre"]);
        assert_eq!(ids("carbon-fiber sheet"), ["carbon-fibre"]);
        assert_eq!(ids("Epoxy resin coaster"), ["resins"]);
        assert_eq!(ids("Neoprene"), ["halogens"]);
        assert_eq!(ids("HDPE cutting board"), ["hdpe"]);
        assert_eq!(ids("milk-bottle plastic"), ["hdpe"]);
        assert_eq!(ids("Fiberglass"), ["fibreglass"]);
        assert_eq!(ids("Beryllium copper"), ["beryllium"]);
    }

    #[test]
    fn leather_is_fine_and_its_look_alikes_are_not() {
        assert!(check("Leather").is_empty());
        assert!(check("Vegetable-tanned leather").is_empty());
        assert_eq!(ids("Faux leather"), ["artificial-leather"]);
        assert_eq!(ids("PU leather patch"), ["artificial-leather"]);
        assert_eq!(ids("Pleather"), ["artificial-leather"]);
        assert_eq!(ids("vegan leather tag"), ["artificial-leather"]);
    }

    #[test]
    fn a_name_can_match_more_than_one_entry_and_each_only_once() {
        assert_eq!(ids("PVC vinyl banner"), ["pvc"]);
        assert_eq!(ids("Polyurethane foam core"), ["foam", "polyurethane"]);
        // A name that says it has no PVC still mentions PVC, and is shown
        // the entry: the list matches names and says so.
        assert_eq!(ids("PVC-free faux leather"), ["pvc", "artificial-leather"]);
        assert_eq!(
            ids("flame retardant ABS"),
            ["halogens", "abs"],
            "in the list's order"
        );
    }

    #[test]
    fn what_matches_nothing_is_not_listed() {
        for name in [
            "",
            "   ",
            "Wood",
            "Birch plywood",
            "Slate coaster",
            "Glass",
            "Anodized aluminium",
            "Stainless steel",
            "Acrylic",
            "Cardboard",
            "Carbon steel",
            "Polyester felt",
            "Vinegar-aged oak",
        ] {
            assert!(check(name).is_empty(), "{name:?} matched {:?}", ids(name));
        }
    }

    /// The materials Emberline ships with are ones it prepares artwork for.
    #[test]
    fn no_built_in_material_is_on_the_list() {
        for material in Material::builtin() {
            assert!(
                material.do_not_laser().is_empty(),
                "{} matched {:?}",
                material.name,
                ids(&material.name)
            );
        }
        let mut vinyl = Material::builtin().remove(0);
        vinyl.name = "Adhesive vinyl".to_owned();
        assert_eq!(vinyl.do_not_laser()[0].id, "pvc");
    }

    #[test]
    fn the_list_is_well_formed() {
        for (index, entry) in DO_NOT_LASER.iter().enumerate() {
            assert!(!entry.id.is_empty() && !entry.name.is_empty());
            assert!(
                entry.danger.ends_with('.'),
                "{}: the danger is a sentence",
                entry.id
            );
            assert!(
                entry.note.is_empty() || entry.note.ends_with('.'),
                "{}: the note is a sentence",
                entry.id
            );
            assert!(
                DO_NOT_LASER[..index]
                    .iter()
                    .all(|other| other.id != entry.id),
                "{} is listed twice",
                entry.id
            );
            assert!(!entry.names.is_empty(), "{} has no names", entry.id);
            for term in entry.names {
                // A term is compared with a normalized name, so it has to
                // be in that form itself.
                assert_eq!(
                    normalized(term),
                    format!(" {term} "),
                    "{}: the name {term:?} is not in lower case with single spaces",
                    entry.id
                );
                // And it belongs to one entry only.
                let owners = DO_NOT_LASER
                    .iter()
                    .filter(|other| other.names.contains(term))
                    .count();
                assert_eq!(owners, 1, "{term:?} is a name of {owners} entries");
            }
            // Every entry matches its own names.
            for term in entry.names {
                assert!(entry.matches(term), "{} does not match {term:?}", entry.id);
            }
        }
    }

    #[test]
    fn every_entry_rests_on_at_least_two_sources_and_every_source_is_used() {
        for entry in &DO_NOT_LASER {
            assert!(
                entry.sources.len() >= 2,
                "{} rests on {} source",
                entry.id,
                entry.sources.len()
            );
            for id in entry.sources {
                assert!(
                    source(id).is_some(),
                    "{}: no source called {id:?}",
                    entry.id
                );
            }
            assert_eq!(entry.sources().count(), entry.sources.len(), "{}", entry.id);
            // Sources of more than one publisher, so that no entry is one
            // organisation's opinion repeated.
            let mut publishers: Vec<&str> = entry
                .sources()
                .map(|source| source.publisher.split(',').next().unwrap_or(""))
                .map(|publisher| {
                    if publisher.starts_with("xTool") {
                        "xTool"
                    } else {
                        publisher
                    }
                })
                .collect();
            publishers.sort_unstable();
            publishers.dedup();
            assert!(
                publishers.len() >= 2,
                "{} rests on one publisher: {publishers:?}",
                entry.id
            );
        }
        for (index, source) in SOURCES.iter().enumerate() {
            assert!(source.url.starts_with("https://"), "{}", source.id);
            assert!(
                SOURCES[..index].iter().all(|other| other.id != source.id),
                "{} is listed twice",
                source.id
            );
            assert!(
                DO_NOT_LASER
                    .iter()
                    .any(|entry| entry.sources.contains(&source.id)),
                "nothing rests on {}",
                source.id
            );
        }
    }

    /// The brief asks that the sources be cited in the repository. The
    /// document that cites them and this list are two copies of the same
    /// facts; this is what keeps them one.
    #[test]
    fn the_document_cites_every_source_and_names_every_entry() {
        for source in &SOURCES {
            assert!(
                DOCUMENT.contains(source.url),
                "docs/do-not-laser.md does not give the address of {}",
                source.id
            );
            assert!(
                DOCUMENT.contains(source.title),
                "docs/do-not-laser.md does not give the title of {}",
                source.id
            );
            assert!(
                DOCUMENT.contains(&format!("`{}`", source.id)),
                "docs/do-not-laser.md does not name the source {}",
                source.id
            );
        }
        for entry in &DO_NOT_LASER {
            assert!(
                DOCUMENT.contains(&format!("### {}", entry.name)),
                "docs/do-not-laser.md has no section for {}",
                entry.name
            );
            // The section lists the same sources as the entry.
            let section = DOCUMENT
                .split(&format!("### {}\n", entry.name))
                .nth(1)
                .and_then(|rest| rest.split("\n### ").next())
                .unwrap_or("");
            for id in entry.sources {
                assert!(
                    section.contains(&format!("`{id}`")),
                    "the section for {} does not cite {id}",
                    entry.name
                );
            }
            for term in entry.names {
                assert!(
                    section.contains(&format!("`{term}`")),
                    "the section for {} does not list the name {term:?}",
                    entry.name
                );
            }
        }
        assert!(
            DOCUMENT.contains(SOURCES_READ),
            "the date the sources were read"
        );
    }

    #[test]
    fn an_entry_serializes_for_the_command_line_and_the_app() {
        let value = serde_json::to_value(DO_NOT_LASER[12]).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "id": "galvanized",
                "name": "Galvanized metal",
                "names": ["galvanized", "galvanised"],
                "danger": "The zinc coating vaporizes into zinc oxide fumes, which cause metal \
                           fume fever.",
                "note": "",
                "sources": ["xtool-materials", "thunder"]
            })
        );
        let source = serde_json::to_value(source("xtool-s1").unwrap()).unwrap();
        assert_eq!(source["url"], "https://support.xtool.com/article/1037");
        assert_eq!(source["dated"], "Updated Apr 15, 2024");
    }
}
