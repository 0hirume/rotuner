use std::borrow::Cow;

use miette::{IntoDiagnostic as _, Result, bail, miette};

use quick_xml::{
    Reader, XmlVersion,
    escape::escape,
    events::{BytesStart, Event},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Element {
    pub(crate) name: String,
    pub(crate) attributes: Vec<(String, String)>,
    pub(crate) children: Vec<Self>,
}

impl Element {
    pub(crate) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn set_attribute(&mut self, name: &str, value: &str) -> bool {
        if let Some((_, current)) = self.attributes.iter_mut().find(|(key, _)| key == name) {
            if current == value {
                return false;
            }

            value.clone_into(current);

            return true;
        }

        self.attributes.push((name.to_owned(), value.to_owned()));

        true
    }

    pub(crate) fn remove_attribute(&mut self, name: &str) -> bool {
        let before = self.attributes.len();
        self.attributes.retain(|(key, _)| key != name);

        self.attributes.len() != before
    }

    pub(crate) fn at(&self, path: &[usize]) -> Option<&Self> {
        path.iter()
            .try_fold(self, |element, index| element.children.get(*index))
    }

    pub(crate) fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        path.iter()
            .try_fold(self, |element, index| element.children.get_mut(*index))
    }

    pub(crate) fn parse(source: &str) -> Result<Self> {
        let mut reader = Reader::from_str(source);
        let mut stack: Vec<Self> = Vec::new();
        let mut root = None;

        loop {
            match reader.read_event().into_diagnostic()? {
                Event::Start(start) => stack.push(from_start(&start)?),
                Event::Empty(start) => attach(from_start(&start)?, &mut stack, &mut root)?,

                Event::End(_) => {
                    let done = stack
                        .pop()
                        .ok_or_else(|| miette!("Unbalanced XML closing tag"))?;

                    attach(done, &mut stack, &mut root)?;
                }

                Event::Text(text) if text.as_ref().trim().is_empty() => {}

                Event::Text(_)
                | Event::CData(_)
                | Event::GeneralRef(_)
                | Event::Comment(_)
                | Event::PI(_)
                | Event::DocType(_) => {
                    bail!("XML text, comments and processing instructions are not supported");
                }

                Event::Eof => break,
                Event::Decl(_) => {}
            }
        }

        if !stack.is_empty() {
            bail!("Incomplete XML document");
        }

        root.ok_or_else(|| miette!("The XML document is empty"))
    }

    pub(crate) fn render(&self) -> String {
        let mut output = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        self.write(0, &mut output);

        output
    }

    fn write(&self, depth: usize, output: &mut String) {
        output.push_str(&" ".repeat(depth * 4));
        output.push('<');
        output.push_str(&self.name);

        for (name, value) in &self.attributes {
            output.push(' ');
            output.push_str(name);
            output.push_str("=\"");
            output.push_str(&escape(value));
            output.push('"');
        }

        if self.children.is_empty() {
            output.push_str("/>\n");

            return;
        }

        output.push_str(">\n");

        for child in &self.children {
            child.write(depth + 1, output);
        }

        output.push_str(&" ".repeat(depth * 4));
        output.push_str("</");
        output.push_str(&self.name);
        output.push_str(">\n");
    }
}

fn attach(done: Element, stack: &mut [Element], root: &mut Option<Element>) -> Result<()> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(done);
    } else if root.replace(done).is_some() {
        bail!("The XML document has more than one root element");
    }

    Ok(())
}

fn from_start(start: &BytesStart<'_>) -> Result<Element> {
    let mut attributes = Vec::new();

    for attribute in start.attributes() {
        let attribute = attribute.into_diagnostic()?;

        attributes.push((
            attribute.key.as_ref().to_owned(),
            attribute
                .normalized_value(XmlVersion::Implicit1_0)
                .map(Cow::into_owned)
                .into_diagnostic()?,
        ));
    }

    Ok(Element {
        name: start.name().as_ref().to_owned(),
        attributes,
        children: Vec::new(),
    })
}
