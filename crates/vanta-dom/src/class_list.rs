use crate::document::Document;
use crate::error::DomError;
use crate::node::NodeId;

/// A DOMTokenList view for an element's `class` attribute.
///
/// The list reflects the current `class` attribute. Tokens are separated by
/// ASCII whitespace; empty tokens are ignored. Token mutations update the
/// attribute and remove it when the list becomes empty.
#[derive(Debug)]
pub struct ClassList<'a> {
    document: &'a mut Document,
    element: NodeId,
}

impl<'a> ClassList<'a> {
    pub(crate) fn new(document: &'a mut Document, element: NodeId) -> Result<Self, DomError> {
        let _ = document.attribute_names(element)?;
        Ok(Self { document, element })
    }

    fn tokens(&self) -> Result<Vec<String>, DomError> {
        let value = self
            .document
            .get_attribute(self.element, "class")?
            .unwrap_or_default();
        Ok(parse_tokens(&value))
    }

    fn store(&mut self, tokens: &[String]) -> Result<(), DomError> {
        if tokens.is_empty() {
            self.document.remove_attribute(self.element, "class")
        } else {
            self.document
                .set_attribute(self.element, "class", tokens.join(" "))
        }
    }

    /// Returns the number of tokens.
    pub fn length(&self) -> Result<usize, DomError> {
        Ok(self.tokens()?.len())
    }

    /// Returns the token at `index`, or `None` when out of range.
    pub fn item(&self, index: usize) -> Result<Option<String>, DomError> {
        Ok(self.tokens()?.into_iter().nth(index))
    }

    /// Returns true when the token exists.
    pub fn contains(&self, token: &str) -> Result<bool, DomError> {
        validate_token(token)?;
        Ok(self.tokens()?.iter().any(|item| item == token))
    }

    /// Appends tokens that are not already present.
    pub fn add(&mut self, tokens: &[&str]) -> Result<(), DomError> {
        for token in tokens {
            validate_token(token)?;
        }
        let mut current = self.tokens()?;
        for token in tokens {
            if !current.iter().any(|item| item == token) {
                current.push((*token).to_string());
            }
        }
        self.store(&current)
    }

    /// Removes tokens that are present.
    pub fn remove(&mut self, tokens: &[&str]) -> Result<(), DomError> {
        for token in tokens {
            validate_token(token)?;
        }
        let mut current = self.tokens()?;
        current.retain(|item| !tokens.iter().any(|token| item == token));
        self.store(&current)
    }

    /// Toggles `token`. Returns the new presence state. When `force` is
    /// provided, adds for `Some(true)` and removes for `Some(false)`.
    pub fn toggle(&mut self, token: &str, force: Option<bool>) -> Result<bool, DomError> {
        validate_token(token)?;
        let mut current = self.tokens()?;
        let present = current.iter().any(|item| item == token);
        let should_add = force.unwrap_or(!present);
        if should_add {
            if !present {
                current.push(token.to_string());
            }
        } else {
            current.retain(|item| item != token);
        }
        self.store(&current)?;
        Ok(should_add)
    }

    /// Replaces `old` with `new`. Returns true when a replacement happened.
    pub fn replace(&mut self, old: &str, new: &str) -> Result<bool, DomError> {
        validate_token(old)?;
        validate_token(new)?;
        let mut current = self.tokens()?;
        let Some(index) = current.iter().position(|item| item == old) else {
            return Ok(false);
        };
        current[index] = new.to_string();
        let mut deduped: Vec<String> = Vec::with_capacity(current.len());
        for token in current {
            if !deduped.iter().any(|item| item == &token) {
                deduped.push(token);
            }
        }
        self.store(&deduped)?;
        Ok(true)
    }

    /// Returns the current attribute value (empty string when absent).
    pub fn value(&self) -> Result<String, DomError> {
        Ok(self
            .document
            .get_attribute(self.element, "class")?
            .unwrap_or_default())
    }

    /// Sets the raw `class` attribute value.
    pub fn set_value(&mut self, value: &str) -> Result<(), DomError> {
        if value.is_empty() {
            self.document.remove_attribute(self.element, "class")
        } else {
            self.document.set_attribute(self.element, "class", value)
        }
    }

    /// Returns a snapshot of the tokens.
    pub fn to_vec(&self) -> Result<Vec<String>, DomError> {
        self.tokens()
    }
}

fn parse_tokens(value: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for token in value
        .split(['\t', '\n', '\u{000C}', '\r', ' '])
        .filter(|token| !token.is_empty())
    {
        if !tokens.iter().any(|existing| existing == token) {
            tokens.push(token.to_string());
        }
    }
    tokens
}

fn validate_token(token: &str) -> Result<(), DomError> {
    if token.is_empty() || token.chars().any(is_ascii_whitespace) {
        Err(DomError::InvalidCharacter)
    } else {
        Ok(())
    }
}

fn is_ascii_whitespace(ch: char) -> bool {
    matches!(ch, '\t' | '\n' | '\u{000C}' | '\r' | ' ')
}
