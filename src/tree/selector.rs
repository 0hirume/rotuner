use globset::{GlobBuilder, GlobMatcher};
use miette::{IntoDiagnostic as _, Result, bail, miette};

use super::element::Element;

#[derive(Clone, Debug)]
pub(crate) struct Selector {
    steps: Vec<Step>,
    attribute: Option<String>,
}

#[derive(Clone, Debug)]
struct Step {
    deep: bool,
    name: Option<String>,
    predicates: Vec<Predicate>,
}

#[derive(Clone, Debug)]
enum Predicate {
    Attribute {
        name: String,
        pattern: Option<GlobMatcher>,
    },

    Lookup {
        name: String,
        source: Box<Selector>,
    },

    Child(Vec<Step>),

    Not(Box<Self>),
}

impl Selector {
    pub(crate) fn parse(source: &str) -> Result<Self> {
        let mut parser = Parser {
            characters: source.chars().collect(),
            position: 0,
        };

        let selector = parser
            .selector()
            .map_err(|error| miette!("Invalid selector {source:?}: {error}"))?;

        if parser.position != parser.characters.len() {
            return Err(miette!("Invalid selector {source:?}: unmatched }}"));
        }

        Ok(selector)
    }

    pub(crate) fn attribute(&self) -> Option<&str> {
        self.attribute.as_deref()
    }

    pub(crate) fn select(&self, root: &Element) -> Vec<Vec<usize>> {
        let mut current: Vec<Vec<usize>> = Vec::new();

        for (index, step) in self.steps.iter().enumerate() {
            let mut next = Vec::new();

            if index == 0 {
                if step.deep {
                    descendants(root, &mut Vec::new(), true, &mut |path, element| {
                        if step.accepts(element, root) {
                            next.push(path.to_vec());
                        }
                    });
                } else if step.accepts(root, root) {
                    next.push(Vec::new());
                }
            } else {
                for path in &current {
                    let Some(element) = root.at(path) else {
                        continue;
                    };

                    let mut prefix = path.clone();

                    if step.deep {
                        descendants(element, &mut prefix, false, &mut |found, child| {
                            if step.accepts(child, root) {
                                next.push(found.to_vec());
                            }
                        });
                    } else {
                        for (position, child) in element.children.iter().enumerate() {
                            if step.accepts(child, root) {
                                let mut found = path.clone();
                                found.push(position);
                                next.push(found);
                            }
                        }
                    }
                }
            }

            next.sort();
            next.dedup();
            current = next;
        }

        current
    }
}

impl Step {
    fn accepts(&self, element: &Element, root: &Element) -> bool {
        self.name.as_ref().is_none_or(|name| *name == element.name)
            && self
                .predicates
                .iter()
                .all(|predicate| predicate.holds(element, root))
    }
}

impl Predicate {
    fn holds(&self, element: &Element, root: &Element) -> bool {
        match self {
            Self::Attribute { name, pattern } => element.attribute(name).is_some_and(|value| {
                pattern
                    .as_ref()
                    .is_none_or(|pattern| pattern.is_match(value))
            }),

            Self::Lookup { name, source } => element.attribute(name).is_some_and(|value| {
                source.select(root).iter().any(|path| {
                    root.at(path)
                        .zip(source.attribute())
                        .and_then(|(found, attribute)| found.attribute(attribute))
                        == Some(value)
                })
            }),

            Self::Child(steps) => reaches(element, root, steps),

            Self::Not(predicate) => !predicate.holds(element, root),
        }
    }
}

fn reaches(element: &Element, root: &Element, steps: &[Step]) -> bool {
    let Some((step, rest)) = steps.split_first() else {
        return true;
    };

    element
        .children
        .iter()
        .any(|child| step.accepts(child, root) && reaches(child, root, rest))
}

fn descendants(
    element: &Element,
    path: &mut Vec<usize>,
    include_self: bool,
    visit: &mut impl FnMut(&[usize], &Element),
) {
    if include_self {
        visit(path, element);
    }

    for (position, child) in element.children.iter().enumerate() {
        path.push(position);
        descendants(child, path, true, visit);
        path.pop();
    }
}

pub(crate) fn glob(pattern: &str) -> Result<GlobMatcher> {
    let glob = GlobBuilder::new(pattern)
        .backslash_escape(false)
        .build()
        .into_diagnostic()?;

    Ok(glob.compile_matcher())
}

struct Parser {
    characters: Vec<char>,
    position: usize,
}

impl Parser {
    fn selector(&mut self) -> Result<Selector> {
        let mut steps = Vec::new();
        let mut attribute = None;

        if self.characters.is_empty() {
            bail!("empty selector");
        }

        while self.position < self.characters.len() && self.peek() != Some('}') {
            if self.peek() != Some('/') {
                bail!("expected / at position {}", self.position);
            }

            self.position += 1;
            let deep = self.take('/');

            if self.peek() == Some('@') {
                if deep || steps.is_empty() {
                    bail!("an attribute must follow an element step");
                }

                self.position += 1;
                attribute = Some(self.identifier()?);

                if !matches!(self.peek(), None | Some('}')) {
                    bail!("an attribute must end the selector");
                }

                break;
            }

            steps.push(self.step(deep)?);
        }

        if steps.is_empty() {
            bail!("no element steps");
        }

        Ok(Selector { steps, attribute })
    }

    fn step(&mut self, deep: bool) -> Result<Step> {
        let name = self.name()?;
        let mut predicates = Vec::new();

        while self.peek() == Some('[') {
            self.position += 1;
            predicates.push(self.predicate()?);

            if !self.take(']') {
                bail!("expected ] at position {}", self.position);
            }
        }

        Ok(Step {
            deep,
            name,
            predicates,
        })
    }

    fn predicate(&mut self) -> Result<Predicate> {
        if self.take('!') {
            return Ok(Predicate::Not(Box::new(self.predicate()?)));
        }

        if self.take('@') {
            let name = self.identifier()?;

            if self.take('=') && self.take('{') {
                let source = self.selector()?;

                if source.attribute.is_none() || !self.take('}') {
                    bail!("a lookup is a selector ending in /@attribute, closed by }}");
                }

                return Ok(Predicate::Lookup {
                    name,
                    source: Box::new(source),
                });
            }

            let pattern = if self.characters.get(self.position - 1) == Some(&'=') {
                Some(glob(&self.quoted()?)?)
            } else {
                None
            };

            return Ok(Predicate::Attribute { name, pattern });
        }

        let mut steps = vec![self.step(false)?];

        while self.take('/') {
            steps.push(self.step(false)?);
        }

        Ok(Predicate::Child(steps))
    }

    fn name(&mut self) -> Result<Option<String>> {
        if self.take('*') {
            return Ok(None);
        }

        self.identifier().map(Some)
    }

    fn identifier(&mut self) -> Result<String> {
        let start = self.position;

        while self
            .peek()
            .is_some_and(|character| character.is_alphanumeric() || "_-:.".contains(character))
        {
            self.position += 1;
        }

        if start == self.position {
            bail!("expected a name at position {start}");
        }

        Ok(self.characters[start..self.position].iter().collect())
    }

    fn quoted(&mut self) -> Result<String> {
        let Some(quote) = self
            .peek()
            .filter(|character| matches!(character, '\'' | '"'))
        else {
            bail!("expected a quoted value at position {}", self.position);
        };

        self.position += 1;
        let start = self.position;

        while self.peek().is_some_and(|character| character != quote) {
            self.position += 1;
        }

        if self.peek().is_none() {
            bail!("unterminated quoted value");
        }

        let value = self.characters[start..self.position].iter().collect();
        self.position += 1;

        Ok(value)
    }

    fn peek(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    fn take(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.position += 1;

            return true;
        }

        false
    }
}
