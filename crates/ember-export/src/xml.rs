//! A small XML reader: enough to check that a file Emberline wrote is
//! well-formed, and to read it back.
//!
//! The export contract (brief section 7) begins "every SVG parses". Checking
//! that takes a parser that was not written to accept whatever the writer
//! happens to produce, so this one follows the XML 1.0 specification for
//! everything it reads: names, attributes, the five named entities and
//! character references, comments, processing instructions, and the rule
//! that tags nest and match. What it leaves out it refuses outright rather
//! than skipping: a document type declaration (which can define entities)
//! and CDATA sections. An XML parser from elsewhere would be a dependency
//! outside the plumbing the brief allows, for a format Emberline uses in
//! one narrow way.

use std::fmt;

/// An element with its attributes, in the order written, and its child
/// elements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    pub name: String,
    /// `(name, value)`, with entities and character references resolved.
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// Whether there is any text directly inside the element other than
    /// white space.
    pub has_text: bool,
}

impl Element {
    /// The value of the attribute called `name`, if the element has one.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(attribute, _)| attribute == name)
            .map(|(_, value)| value.as_str())
    }
}

/// What is wrong with a document and where: line and column, both from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct XmlError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} at line {} column {}",
            self.message, self.line, self.column
        )
    }
}

/// Parses a whole document and returns its root element.
pub(crate) fn parse(text: &str) -> Result<Element, XmlError> {
    let mut reader = Reader { text, at: 0 };
    // A byte-order mark is allowed before everything else.
    if reader.rest().starts_with('\u{FEFF}') {
        reader.at += '\u{FEFF}'.len_utf8();
    }
    if reader.rest().starts_with("<?xml") {
        reader.skip_until("?>", "the XML declaration is not closed")?;
    }
    reader.skip_between_elements()?;
    if reader.at_end() {
        return Err(reader.error("the document has no element"));
    }
    let root = reader.element()?;
    reader.skip_between_elements()?;
    if !reader.at_end() {
        return Err(reader.error("there is something after the document's one root element"));
    }
    Ok(root)
}

struct Reader<'a> {
    text: &'a str,
    /// The byte offset of the next character to read.
    at: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn at_end(&self) -> bool {
        self.at >= self.text.len()
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn error(&self, message: impl Into<String>) -> XmlError {
        self.error_at(self.at, message)
    }

    fn error_at(&self, offset: usize, message: impl Into<String>) -> XmlError {
        let before = &self.text[..offset.min(self.text.len())];
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |last| last.chars().count())
            + 1;
        XmlError {
            line,
            column,
            message: message.into(),
        }
    }

    fn eat(&mut self, expected: &str) -> bool {
        if self.rest().starts_with(expected) {
            self.at += expected.len();
            true
        } else {
            false
        }
    }

    fn skip_white_space(&mut self) -> bool {
        let start = self.at;
        while let Some(character) = self.peek() {
            if !matches!(character, ' ' | '\t' | '\n' | '\r') {
                break;
            }
            self.at += character.len_utf8();
        }
        self.at > start
    }

    /// Moves past the next occurrence of `end`, which must exist.
    fn skip_until(&mut self, end: &str, otherwise: &str) -> Result<&'a str, XmlError> {
        match self.rest().find(end) {
            Some(offset) => {
                let skipped = &self.rest()[..offset];
                self.at += offset + end.len();
                Ok(skipped)
            }
            None => Err(self.error(otherwise)),
        }
    }

    /// Skips what may come between elements: white space, comments and
    /// processing instructions. Refuses what this reader does not take.
    fn skip_between_elements(&mut self) -> Result<(), XmlError> {
        loop {
            self.skip_white_space();
            if self.rest().starts_with("<!--") {
                self.comment()?;
            } else if self.rest().starts_with("<?") {
                self.at += 2;
                self.skip_until("?>", "a processing instruction is not closed")?;
            } else if self.rest().starts_with("<!DOCTYPE") {
                return Err(self.error("a document type declaration is not allowed here"));
            } else {
                return Ok(());
            }
        }
    }

    fn comment(&mut self) -> Result<(), XmlError> {
        let start = self.at;
        self.at += "<!--".len();
        let body = self.skip_until("-->", "a comment is not closed")?;
        // The specification forbids two hyphens inside a comment.
        if body.contains("--") || body.ends_with('-') {
            return Err(self.error_at(start, "a comment contains two hyphens in a row"));
        }
        Ok(())
    }

    fn name(&mut self) -> Result<String, XmlError> {
        let start = self.at;
        let is_start = |c: char| c.is_ascii_alphabetic() || c == '_' || c == ':' || !c.is_ascii();
        let is_part = |c: char| is_start(c) || c.is_ascii_digit() || c == '-' || c == '.';
        match self.peek() {
            Some(character) if is_start(character) => self.at += character.len_utf8(),
            _ => return Err(self.error("a name is expected here")),
        }
        while let Some(character) = self.peek() {
            if !is_part(character) {
                break;
            }
            self.at += character.len_utf8();
        }
        Ok(self.text[start..self.at].to_owned())
    }

    /// Reads one element, from its `<` to the end of its closing tag.
    fn element(&mut self) -> Result<Element, XmlError> {
        let opened_at = self.at;
        if !self.eat("<") {
            return Err(self.error("an element is expected here"));
        }
        let name = self.name()?;
        let mut attributes: Vec<(String, String)> = Vec::new();
        loop {
            let spaced = self.skip_white_space();
            if self.eat("/>") {
                return Ok(Element {
                    name,
                    attributes,
                    children: Vec::new(),
                    has_text: false,
                });
            }
            if self.eat(">") {
                break;
            }
            if self.at_end() {
                return Err(self.error_at(opened_at, format!("the tag <{name}> is not closed")));
            }
            if !spaced {
                return Err(self.error("white space is needed before an attribute"));
            }
            let attribute_at = self.at;
            let attribute = self.name()?;
            self.skip_white_space();
            if !self.eat("=") {
                return Err(self.error(format!("the attribute {attribute} has no value")));
            }
            self.skip_white_space();
            let value = self.attribute_value()?;
            if attributes
                .iter()
                .any(|(existing, _)| *existing == attribute)
            {
                return Err(self.error_at(
                    attribute_at,
                    format!("the attribute {attribute} is given twice"),
                ));
            }
            attributes.push((attribute, value));
        }

        let mut children = Vec::new();
        let mut has_text = false;
        loop {
            if self.at_end() {
                return Err(self.error_at(opened_at, format!("the element <{name}> is not closed")));
            }
            if self.rest().starts_with("</") {
                self.at += 2;
                let closing_at = self.at;
                let closing = self.name()?;
                if closing != name {
                    return Err(self.error_at(closing_at, format!("</{closing}> closes <{name}>")));
                }
                self.skip_white_space();
                if !self.eat(">") {
                    return Err(self.error(format!("the closing tag </{name}> is not finished")));
                }
                return Ok(Element {
                    name,
                    attributes,
                    children,
                    has_text,
                });
            }
            if self.rest().starts_with("<!--") {
                self.comment()?;
            } else if self.rest().starts_with("<![CDATA[") {
                return Err(self.error("a CDATA section is not allowed here"));
            } else if self.rest().starts_with("<!") {
                return Err(self.error("a declaration is not allowed inside an element"));
            } else if self.rest().starts_with("<?") {
                self.at += 2;
                self.skip_until("?>", "a processing instruction is not closed")?;
            } else if self.rest().starts_with('<') {
                children.push(self.element()?);
            } else {
                // Character data, up to the next tag.
                let end = self.rest().find('<').unwrap_or(self.rest().len());
                let data = &self.rest()[..end];
                let decoded = self.decode(data, self.at)?;
                if decoded
                    .chars()
                    .any(|c| !matches!(c, ' ' | '\t' | '\n' | '\r'))
                {
                    has_text = true;
                }
                self.at += end;
            }
        }
    }

    fn attribute_value(&mut self) -> Result<String, XmlError> {
        let quote = match self.peek() {
            Some(quote @ ('"' | '\'')) => quote,
            _ => return Err(self.error("an attribute's value must be in quotation marks")),
        };
        self.at += 1;
        let start = self.at;
        let Some(length) = self.rest().find(quote) else {
            return Err(self.error_at(start - 1, "an attribute's value is not closed"));
        };
        let raw = &self.rest()[..length];
        if let Some(offset) = raw.find('<') {
            return Err(self.error_at(start + offset, "a < is not allowed in an attribute's value"));
        }
        // The specification has a literal tab or line break in an attribute
        // read as a space; one written as a character reference is kept.
        let normalized: String = raw
            .chars()
            .map(|c| {
                if matches!(c, '\t' | '\n' | '\r') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let value = self.decode(&normalized, start)?;
        self.at += length + 1;
        Ok(value)
    }

    /// Resolves the entities and character references in `raw`, which
    /// begins at byte `offset` of the document.
    fn decode(&self, raw: &str, offset: usize) -> Result<String, XmlError> {
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(start) = rest.find('&') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let at = offset + (raw.len() - rest.len()) + start;
            let Some(end) = after.find(';') else {
                return Err(self.error_at(at, "an & does not begin an entity"));
            };
            let entity = &after[..end];
            let character = match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = if let Some(hex) = entity.strip_prefix("#x") {
                        u32::from_str_radix(hex, 16).ok()
                    } else if let Some(decimal) = entity.strip_prefix('#') {
                        decimal.parse::<u32>().ok()
                    } else {
                        return Err(
                            self.error_at(at, format!("the entity &{entity}; is not known"))
                        );
                    };
                    match code
                        .and_then(char::from_u32)
                        .filter(|&c| is_xml_character(c))
                    {
                        Some(character) => character,
                        None => {
                            return Err(self.error_at(
                                at,
                                format!("&{entity}; is not a character XML allows"),
                            ));
                        }
                    }
                }
            };
            out.push(character);
            rest = &after[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }
}

/// Whether XML 1.0 allows the character in a document at all, written
/// directly or as a reference.
pub(crate) fn is_xml_character(character: char) -> bool {
    matches!(
        character,
        '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}'
    )
}

/// `text` as it has to be written inside an attribute's double quotation
/// marks so that it reads back as itself, or `None` if it holds a character
/// that XML cannot carry at all.
pub(crate) fn escape_attribute(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        if !is_xml_character(character) {
            return None;
        }
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            // Written out, these three would be read back as spaces.
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            other => out.push(other),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> String {
        parse(text).unwrap_err().to_string()
    }

    #[test]
    fn a_document_is_read_into_its_elements_and_attributes() {
        let root = parse(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!-- a drawing -->\n\
             <svg xmlns=\"http://www.w3.org/2000/svg\" width='10mm'>\n\
             \x20 <path d=\"M 0 0\" fill = \"none\"/>\n\
             \x20 <g><path d=\"\"></path></g>\n\
             </svg>\n",
        )
        .unwrap();
        assert_eq!(root.name, "svg");
        assert_eq!(
            root.attributes,
            [
                ("xmlns".to_owned(), "http://www.w3.org/2000/svg".to_owned()),
                ("width".to_owned(), "10mm".to_owned()),
            ]
        );
        assert_eq!(root.attribute("width"), Some("10mm"));
        assert_eq!(root.attribute("height"), None);
        assert!(!root.has_text);
        assert_eq!(root.children.len(), 2);
        assert_eq!(root.children[0].name, "path");
        assert_eq!(root.children[0].attribute("d"), Some("M 0 0"));
        assert_eq!(root.children[0].attribute("fill"), Some("none"));
        assert_eq!(root.children[1].name, "g");
        assert_eq!(root.children[1].children[0].attribute("d"), Some(""));
    }

    #[test]
    fn entities_and_character_references_are_resolved() {
        let root = parse("<a b=\"x &amp; y &lt;&gt; &quot;&apos; &#65;&#x42;&#10;end\"/>").unwrap();
        assert_eq!(root.attribute("b"), Some("x & y <> \"' AB\nend"));
        // A line break written out in an attribute is read as a space.
        let root = parse("<a b=\"one\ntwo\tthree\"/>").unwrap();
        assert_eq!(root.attribute("b"), Some("one two three"));
        // Text is noticed, white space is not.
        assert!(parse("<a> hello </a>").unwrap().has_text);
        assert!(parse("<a>&#65;</a>").unwrap().has_text);
        assert!(!parse("<a> \n\t </a>").unwrap().has_text);
        assert!(!parse("<a>&#32;</a>").unwrap().has_text);
    }

    #[test]
    fn a_byte_order_mark_comments_and_instructions_are_passed_over() {
        let root = parse("\u{FEFF}<?xml version=\"1.0\"?><?style sheet?><!--x--><a><!-- y --><?z?></a><!--end-->\n")
            .unwrap();
        assert_eq!(root.name, "a");
        assert!(root.children.is_empty());
    }

    #[test]
    fn what_is_not_well_formed_is_refused_with_its_place() {
        assert_eq!(
            message(""),
            "the document has no element at line 1 column 1"
        );
        assert_eq!(
            message("  \n  "),
            "the document has no element at line 2 column 3"
        );
        assert_eq!(
            message("<a><b></a></b>"),
            "</a> closes <b> at line 1 column 9"
        );
        assert_eq!(
            message("<a>\n<b>\n</a>"),
            "</a> closes <b> at line 3 column 3"
        );
        assert_eq!(
            message("<a><b/>"),
            "the element <a> is not closed at line 1 column 1"
        );
        assert_eq!(
            message("<a"),
            "the tag <a> is not closed at line 1 column 1"
        );
        assert_eq!(
            message("<a/><b/>"),
            "there is something after the document's one root element at line 1 column 5"
        );
        assert_eq!(
            message("<a/>trailing"),
            "there is something after the document's one root element at line 1 column 5"
        );
        assert_eq!(
            message("<a x=\"1\" x=\"2\"/>"),
            "the attribute x is given twice at line 1 column 10"
        );
        assert_eq!(
            message("<a x=1/>"),
            "an attribute's value must be in quotation marks at line 1 column 6"
        );
        assert_eq!(
            message("<a x/>"),
            "the attribute x has no value at line 1 column 5"
        );
        assert_eq!(
            message("<a x=\"1\"y=\"2\"/>"),
            "white space is needed before an attribute at line 1 column 9"
        );
        assert_eq!(
            message("<a x=\"1/>"),
            "an attribute's value is not closed at line 1 column 6"
        );
        assert_eq!(
            message("<a x=\"a<b\"/>"),
            "a < is not allowed in an attribute's value at line 1 column 8"
        );
        assert_eq!(
            message("<1a/>"),
            "a name is expected here at line 1 column 2"
        );
        assert_eq!(
            message("< a/>"),
            "a name is expected here at line 1 column 2"
        );
        assert_eq!(
            message("<a></a >x"),
            "there is something after the document's one root element at line 1 column 9"
        );
    }

    #[test]
    fn bad_entities_are_refused() {
        assert_eq!(
            message("<a b=\"&nbsp;\"/>"),
            "the entity &nbsp; is not known at line 1 column 7"
        );
        assert_eq!(
            message("<a b=\"fish & chips\"/>"),
            "an & does not begin an entity at line 1 column 12"
        );
        assert_eq!(
            message("<a b=\"&#0;\"/>"),
            "&#0; is not a character XML allows at line 1 column 7"
        );
        assert_eq!(
            message("<a b=\"&#xD800;\"/>"),
            "&#xD800; is not a character XML allows at line 1 column 7"
        );
        assert_eq!(
            message("<a b=\"&#x110000;\"/>"),
            "&#x110000; is not a character XML allows at line 1 column 7"
        );
        assert_eq!(
            message("<a>&bogus;</a>"),
            "the entity &bogus; is not known at line 1 column 4"
        );
    }

    #[test]
    fn what_this_reader_leaves_out_is_refused_not_skipped() {
        assert_eq!(
            message("<!DOCTYPE svg><svg/>"),
            "a document type declaration is not allowed here at line 1 column 1"
        );
        assert_eq!(
            message("<a><![CDATA[x]]></a>"),
            "a CDATA section is not allowed here at line 1 column 4"
        );
        assert_eq!(
            message("<a><!ENTITY x \"y\"></a>"),
            "a declaration is not allowed inside an element at line 1 column 4"
        );
        assert_eq!(
            message("<!-- a -- b --><a/>"),
            "a comment contains two hyphens in a row at line 1 column 1"
        );
        assert_eq!(
            message("<!-- open"),
            "a comment is not closed at line 1 column 5"
        );
        assert_eq!(
            message("<?xml version=\"1.0\""),
            "the XML declaration is not closed at line 1 column 1"
        );
    }

    #[test]
    fn names_may_carry_a_prefix_and_other_alphabets() {
        let root =
            parse("<svg:svg xmlns:svg=\"x\" data-layer.one=\"1\"><\u{e9}l\u{e9}ment/></svg:svg>")
                .unwrap();
        assert_eq!(root.name, "svg:svg");
        assert_eq!(root.attribute("data-layer.one"), Some("1"));
        assert_eq!(root.children[0].name, "\u{e9}l\u{e9}ment");
    }

    #[test]
    fn an_attribute_written_with_escapes_reads_back_as_itself() {
        for text in [
            "Outline",
            "Tom & Jerry <\"fast\"> 'slow'",
            "two\nlines\tand a tab\r",
            "  spaces kept  ",
            "caf\u{e9} \u{1F525} \u{4E2D}",
            "",
        ] {
            let escaped = escape_attribute(text).unwrap();
            let root = parse(&format!("<a b=\"{escaped}\"/>")).unwrap();
            assert_eq!(root.attribute("b"), Some(text), "{escaped}");
        }
        // Characters XML cannot hold in any form.
        for bad in ["bell\u{7}", "nul\0", "escape\u{1b}[0m", "\u{FFFE}"] {
            assert_eq!(escape_attribute(bad), None, "{bad:?}");
        }
    }
}
