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
//!   name still matches PVC, "non-chlorinated" matches the entry for
//!   chlorine, and a glass milk bottle matches the entry for the plastic
//!   kind. An unlabelled offcut matches nothing, and neither does a trade
//!   name the list has not heard of. [`DoNotLaser::matches`] says how names
//!   are compared.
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
            "fake leather",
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
               other sources that rule on it say not to.",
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
        names: &[
            "fiberglass",
            "fibreglass",
            "glass fibre",
            "glass fiber",
            "gfrp",
            "fr 4",
            "g 10",
        ],
        danger: "The resin that binds it burns into hazardous fumes, and the glass itself does \
                 not cut.",
        note: "Thunder Laser says thin sheet can be worked with heavy extraction, and that it \
               is not worth doing.",
        sources: &["xtool-plastics", "umich", "thunder"],
    },
    DoNotLaser {
        id: "carbon-fibre",
        name: "Carbon fibre in resin",
        names: &["carbon fiber", "carbon fibre", "cfrp"],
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
        names: &["chrome tanned", "chromium tanned", "chrome tan"],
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
    /// of [`DoNotLaser::names`] as a whole word or phrase.
    ///
    /// Names are compared leniently, because a warning missed costs more
    /// than one too many:
    ///
    /// - capitals, punctuation, accents and full-width letters make no
    ///   difference ("P.V.C.", "Téflon" and "ＰＶＣ" match);
    /// - letters and digits written together are taken apart ("PVC3mm",
    ///   "FR-4" and "FR4" are the same);
    /// - a plural matches its singular ("vinyls", "milk bottles");
    /// - a longer name matches written as one word or as several
    ///   ("polyvinylchloride", "fibre glass", "carbonfiber").
    ///
    /// A short name such as "abs" still has to stand as a word of its own:
    /// "slabs" and "absolute" do not match it. Ethylene-vinyl acetate (EVA
    /// foam) is not vinyl, and does not match it.
    pub fn matches(&self, name: &str) -> bool {
        Name::new(name).is(self)
    }
}

/// Phrases that contain a listed name and are another material altogether.
/// They are taken out of a name before it is compared.
const NOT_WHAT_THEY_SOUND_LIKE: [&str; 2] = [" ethylene vinyl acetate ", " vinyl acetate "];

/// The fewest letters a listed name must have to be looked for across the
/// gaps between words as well as within them.
const LONG_ENOUGH_TO_RUN_TOGETHER: usize = 8;

/// A material's name, in the forms names are compared in.
struct Name {
    /// The words, each between spaces.
    words: String,
    /// The same with plurals made singular.
    singular: String,
    /// The same with nothing between the words.
    run_together: String,
}

impl Name {
    fn new(name: &str) -> Self {
        let mut words = normalized(name);
        for phrase in NOT_WHAT_THEY_SOUND_LIKE {
            while let Some(at) = words.find(phrase) {
                words.replace_range(at..at + phrase.len(), " ");
            }
        }
        let mut singular = String::with_capacity(words.len());
        singular.push(' ');
        for word in words.split_whitespace() {
            let one = match word.strip_suffix('s') {
                Some(stem) if stem.chars().count() >= 3 && !stem.ends_with('s') => stem,
                _ => word,
            };
            singular.push_str(one);
            singular.push(' ');
        }
        let run_together = words.split_whitespace().collect();
        Self {
            words,
            singular,
            run_together,
        }
    }

    fn is(&self, entry: &DoNotLaser) -> bool {
        entry.names.iter().any(|term| {
            // A listed name goes through the same folding as the name it
            // is compared with.
            let term = normalized(term);
            let joined: String = term.split_whitespace().collect();
            self.words.contains(&term)
                || self.singular.contains(&term)
                || (joined.chars().count() >= LONG_ENOUGH_TO_RUN_TOGETHER
                    && self.run_together.contains(&joined))
        })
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
    let name = Name::new(name);
    DO_NOT_LASER.iter().filter(|entry| name.is(entry)).collect()
}

/// A letter without its accent, for the accented letters of western
/// European languages; any other character as it is.
fn unaccented(character: char) -> char {
    match character {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

/// `name` in the form names are compared in: its words in lower case
/// without accents, each between single spaces, with a space at each end,
/// so that a term can be looked for as a whole word. A word ends wherever
/// something other than a letter or a digit stands, and between a letter
/// and a digit. Single letters in a row are one word: "P.V.C." and "p v c"
/// are "pvc".
fn normalized(name: &str) -> String {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        Letter,
        Digit,
    }
    let mut words: Vec<(String, Kind)> = Vec::new();
    let mut open = false;
    let folded = name
        .chars()
        // Full-width forms are the ASCII characters, moved.
        .map(|c| match c {
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            other => other,
        })
        .flat_map(char::to_lowercase)
        // Combining accents, which lower-casing can leave behind, are no
        // part of a word and do not end one.
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(unaccented);
    for character in folded {
        let kind = if character.is_numeric() {
            Kind::Digit
        } else if character.is_alphabetic() {
            Kind::Letter
        } else {
            open = false;
            continue;
        };
        match words.last_mut() {
            Some((word, last)) if open && *last == kind => word.push(character),
            _ => words.push((character.to_string(), kind)),
        }
        open = true;
    }
    let mut out = String::with_capacity(name.len() + 2);
    out.push(' ');
    let mut after_single_letter = false;
    for (word, kind) in &words {
        let single_letter = *kind == Kind::Letter && word.chars().count() == 1;
        if single_letter && after_single_letter {
            // Joined to the single letter before it.
            out.pop();
        }
        out.push_str(word);
        out.push(' ');
        after_single_letter = single_letter;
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

    /// A warning missed costs more than one too many, so the ways people
    /// really write a name all match.
    #[test]
    fn a_name_matches_however_it_is_written() {
        for (name, id) in [
            ("P.V.C.", "pvc"),
            ("P.V.C", "pvc"),
            ("p v c", "pvc"),
            ("PVCs", "pvc"),
            ("vinyls", "pvc"),
            ("PVC3mm", "pvc"),
            ("\u{ff30}\u{ff36}\u{ff23}", "pvc"),
            ("V\u{130}NYL", "pvc"),
            ("polyvinylchloride", "pvc"),
            ("Poly-vinyl chloride", "pvc"),
            ("T\u{e9}flon", "ptfe"),
            ("polycarbonates", "polycarbonate"),
            ("Milk bottles", "hdpe"),
            ("foam boards", "foam"),
            ("foamboard", "foam"),
            ("fibre glass", "fibreglass"),
            ("fiber glass", "fibreglass"),
            ("FR-4 board", "fibreglass"),
            ("FR4", "fibreglass"),
            ("G10", "fibreglass"),
            ("carbonfiber", "carbon-fibre"),
            ("CFRP", "carbon-fibre"),
            ("chrometanned leather", "chrome-tanned-leather"),
            ("chrome tan leather", "chrome-tanned-leather"),
            ("fake leather", "artificial-leather"),
        ] {
            assert!(ids(name).contains(&id), "{name:?} gave {:?}", ids(name));
        }
    }

    #[test]
    fn eva_foam_is_not_vinyl() {
        for name in [
            "EVA foam (ethylene-vinyl acetate)",
            "ethylene vinyl acetate",
            "Vinyl acetate sheet",
        ] {
            assert!(check(name).is_empty(), "{name}");
        }
        // Vinyl beside it is still vinyl.
        assert_eq!(ids("vinyl on ethylene-vinyl acetate"), ["pvc"]);
    }

    #[test]
    fn names_are_put_into_one_form() {
        assert_eq!(normalized("  P.V.C.  pipe, 3mm "), " pvc pipe 3 mm ");
        assert_eq!(normalized("FR-4"), " fr 4 ");
        assert_eq!(normalized("fr4"), " fr 4 ");
        assert_eq!(normalized("Grade A PVC"), " grade a pvc ");
        assert_eq!(normalized("..."), " ");
        assert_eq!(normalized(""), " ");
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
        // Nor is a plural of something else.
        for innocent in ["slabs", "glass", "brass tags", "moss", "canvas"] {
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
                // To the next entry, or for the last one to the next
                // part of the document.
                .and_then(|rest| rest.split("\n### ").next())
                .and_then(|rest| rest.split("\n## ").next())
                .unwrap_or("");
            assert!(!section.is_empty(), "{}", entry.name);
            assert!(
                !section.contains("## Sources"),
                "the section for {} runs into the list of sources",
                entry.name
            );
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
