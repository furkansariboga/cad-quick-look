//! What the 3MF and AMF readers need from an XML parser: elements and
//! attributes without their namespace prefixes. External entities and document
//! types are never resolved.

use crate::model::{Error, Result};
use crate::scan;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

pub enum Node<'a> {
    Start(Element<'a>),
    End(Vec<u8>),
    Text(&'a [u8]),
}

pub struct Element<'a>(BytesStart<'a>);

impl Element<'_> {
    pub fn name(&self) -> &[u8] {
        self.0.local_name().into_inner().as_bytes()
    }
    pub fn attributes(&self, mut visit: impl FnMut(&[u8], &[u8])) {
        for a in self.0.attributes().with_checks(false).flatten() {
            visit(a.key.local_name().into_inner().as_bytes(), a.value.as_bytes());
        }
    }
    pub fn string(&self, name: &str) -> Option<String> {
        let mut found = None;
        self.attributes(|k, v| {
            if k == name.as_bytes() {
                let raw = scan::text(v);
                found = Some(quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or(raw));
            }
        });
        found
    }
    pub fn integer(&self, name: &str) -> Option<i64> {
        let mut found = None;
        self.attributes(|k, v| {
            if k == name.as_bytes() {
                found = scan::integer(v.trim_ascii());
            }
        });
        found
    }
}

pub struct Xml<'a>(Reader<&'a [u8]>);

impl<'a> Xml<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let mut reader = Reader::from_reader(data);
        reader.config_mut().expand_empty_elements = true;
        reader.config_mut().check_end_names = false;
        Xml(reader)
    }
    /// `None` at the end of the document.
    pub fn next(&mut self) -> Result<Option<Node<'a>>> {
        loop {
            return Ok(Some(match self.0.read_event() {
                Ok(Event::Start(e)) => Node::Start(Element(e)),
                Ok(Event::End(e)) => Node::End(e.local_name().into_inner().as_bytes().to_vec()),
                Ok(Event::Text(t)) => match t.into_inner() {
                    std::borrow::Cow::Borrowed(b) => Node::Text(b.as_bytes()),
                    std::borrow::Cow::Owned(_) => continue,
                },
                Ok(Event::Eof) => return Ok(None),
                Ok(_) => continue,
                Err(_) => return Err(Error::from("The XML in this file is damaged.")),
            }));
        }
    }
}
