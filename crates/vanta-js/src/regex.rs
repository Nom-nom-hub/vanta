//! Small first-party regular-expression parser and matcher for the Phase 6
//! JavaScript subset.
//!
//! The supported syntax covers literals, `.`, anchors `^`/`$`, character
//! classes and ranges, escapes (`\d`, `\w`, `\s`, `\n`, `\r`, `\t` and
//! escaped punctuation), groups, alternation, lookahead assertions, numbered
//! backreferences, and the usual `*`, `+`, `?`, `{m}`, `{m,}` and `{m,n}`
//! quantifiers. Lookbehind and named groups return a typed error instead of
//! being silently treated as literals.

/// Maximum number of matcher states produced by one node expansion.
const MAX_STATES: usize = 4096;
/// Maximum matcher recursion/backtracking steps for one search.
const MAX_STEPS: usize = 250_000;
/// Maximum repeat count for an unbounded or explicit quantifier.
const MAX_REPEAT: usize = 10_000;

/// Parsed regular-expression flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegexFlags {
    /// `g`: find all matches.
    pub global: bool,
    /// `i`: ASCII/Unicode caseless matching.
    pub ignore_case: bool,
    /// `m`: `^` and `$` match at line boundaries.
    pub multiline: bool,
    /// `s`: `.` matches line terminators too.
    pub dot_all: bool,
    /// `y`: sticky matching (kept for API compatibility).
    pub sticky: bool,
}

/// Regular-expression syntax or complexity failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegexError {
    /// Invalid pattern syntax.
    Syntax(String),
    /// Valid JavaScript feature outside this engine's subset.
    Unsupported(String),
    /// Backtracking or state limit exceeded.
    Complexity,
}

impl RegexError {
    /// Returns a short message suitable for a JavaScript `SyntaxError`.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Syntax(message) => format!("Invalid regular expression: {message}"),
            Self::Unsupported(feature) => {
                format!("Unsupported regular expression feature: {feature}")
            }
            Self::Complexity => "Regular expression is too complex".to_string(),
        }
    }
}

/// A compiled regular expression.
#[derive(Debug, Clone)]
pub struct CompiledRegex {
    /// Original pattern source.
    pub source: String,
    /// Original flag string (validated).
    pub flags_source: String,
    /// Parsed flags.
    pub flags: RegexFlags,
    expr: Node,
    capture_count: usize,
}

/// One successful regular-expression match.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexMatch {
    /// Start character index.
    pub start: usize,
    /// End character index (exclusive).
    pub end: usize,
    /// Captures (index 0 is the full match).
    pub captures: Vec<Option<(usize, usize)>>,
}

impl CompiledRegex {
    /// Finds the first match at or after the character index `from`.
    ///
    /// # Errors
    /// Returns [`RegexError::Complexity`] when the matcher exceeds its
    /// deterministic step/state limit.
    pub fn find(&self, text: &str, from: usize) -> Result<Option<RegexMatch>, RegexError> {
        let chars: Vec<char> = text.chars().collect();
        let start = from.min(chars.len());
        let last_candidate = if self.flags.sticky {
            start
        } else {
            chars.len()
        };
        for candidate in start..=last_candidate {
            let state = MatchState {
                pos: candidate,
                captures: vec![None; self.capture_count + 1],
            };
            let mut steps = 0usize;
            let states = match_node(&self.expr, &chars, state, self.flags, &mut steps)?;
            if let Some(best) = states.into_iter().next() {
                let mut captures = best.captures;
                captures[0] = Some((candidate, best.pos));
                return Ok(Some(RegexMatch {
                    start: candidate,
                    end: best.pos,
                    captures,
                }));
            }
        }
        Ok(None)
    }
}

/// Compiles a pattern and flag string.
///
/// # Errors
/// Returns a typed error for invalid syntax, duplicate/unknown flags, or
/// regular-expression features outside the supported subset.
pub fn compile(pattern: &str, flags: &str) -> Result<CompiledRegex, RegexError> {
    let mut parsed = RegexFlags {
        global: false,
        ignore_case: false,
        multiline: false,
        dot_all: false,
        sticky: false,
    };
    for flag in flags.chars() {
        match flag {
            'g' => {
                if parsed.global {
                    return Err(RegexError::Syntax("duplicate flag 'g'".to_string()));
                }
                parsed.global = true;
            }
            'i' => {
                if parsed.ignore_case {
                    return Err(RegexError::Syntax("duplicate flag 'i'".to_string()));
                }
                parsed.ignore_case = true;
            }
            'm' => {
                if parsed.multiline {
                    return Err(RegexError::Syntax("duplicate flag 'm'".to_string()));
                }
                parsed.multiline = true;
            }
            's' => {
                if parsed.dot_all {
                    return Err(RegexError::Syntax("duplicate flag 's'".to_string()));
                }
                parsed.dot_all = true;
            }
            'u' => {}
            'y' => {
                if parsed.sticky {
                    return Err(RegexError::Syntax("duplicate flag 'y'".to_string()));
                }
                parsed.sticky = true;
            }
            other => {
                return Err(RegexError::Syntax(format!("invalid flag '{other}'")));
            }
        }
    }
    let mut parser = PatternParser {
        chars: pattern.chars().collect(),
        pos: 0,
        captures: 0,
        depth: 0,
    };
    let expr = parser.parse_alternation()?;
    if parser.pos < parser.chars.len() {
        return Err(RegexError::Syntax(format!(
            "unexpected character '{}'",
            parser.chars[parser.pos]
        )));
    }
    Ok(CompiledRegex {
        source: pattern.to_string(),
        flags_source: flags.to_string(),
        flags: parsed,
        expr,
        capture_count: parser.captures,
    })
}

#[derive(Debug, Clone)]
enum Node {
    Empty,
    Char(char),
    Any,
    Class(CharClass),
    AnchorStart,
    AnchorEnd,
    WordBoundary,
    Lookahead {
        inner: Box<Node>,
        positive: bool,
    },
    Backref(usize),
    Sequence(Vec<Node>),
    Alternation(Vec<Node>),
    Repeat {
        inner: Box<Node>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
    },
    Capture {
        index: usize,
        inner: Box<Node>,
    },
}

#[derive(Debug, Clone)]
struct CharClass {
    negated: bool,
    items: Vec<ClassItem>,
}

#[derive(Debug, Clone)]
enum ClassItem {
    Range(char, char),
    Literal(char),
    Digit(bool),
    Word(bool),
    Space(bool),
}

struct PatternParser {
    chars: Vec<char>,
    pos: usize,
    captures: usize,
    depth: usize,
}

impl PatternParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_n(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn enter(&mut self) -> Result<(), RegexError> {
        self.depth += 1;
        if self.depth > 128 {
            return Err(RegexError::Unsupported(
                "nesting deeper than 128 groups".to_string(),
            ));
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn parse_alternation(&mut self) -> Result<Node, RegexError> {
        let mut branches = vec![self.parse_sequence()?];
        while self.peek() == Some('|') {
            self.bump();
            branches.push(self.parse_sequence()?);
        }
        if branches.len() == 1 {
            Ok(branches.remove(0))
        } else {
            Ok(Node::Alternation(branches))
        }
    }

    fn parse_sequence(&mut self) -> Result<Node, RegexError> {
        let mut items = Vec::new();
        while let Some(ch) = self.peek() {
            if ch == '|' || ch == ')' {
                break;
            }
            let atom = self.parse_atom()?;
            let node = self.parse_quantifier(atom)?;
            items.push(node);
        }
        match items.len() {
            0 => Ok(Node::Empty),
            1 => Ok(items.remove(0)),
            _ => Ok(Node::Sequence(items)),
        }
    }

    fn parse_atom(&mut self) -> Result<Node, RegexError> {
        let Some(ch) = self.bump() else {
            return Ok(Node::Empty);
        };
        match ch {
            '^' => Ok(Node::AnchorStart),
            '$' => Ok(Node::AnchorEnd),
            '.' => Ok(Node::Any),
            '(' => {
                if self.peek() == Some('?') {
                    self.bump();
                    match self.peek() {
                        Some(':') => {
                            self.bump();
                        }
                        Some('=') | Some('!') => {
                            let positive = self.peek() == Some('=');
                            self.bump();
                            self.enter()?;
                            let inner = self.parse_alternation()?;
                            if self.bump() != Some(')') {
                                return Err(RegexError::Syntax("missing ')'".to_string()));
                            }
                            self.leave();
                            return Ok(Node::Lookahead {
                                inner: Box::new(inner),
                                positive,
                            });
                        }
                        Some('<') => {
                            return Err(RegexError::Unsupported(
                                "lookbehind assertions and named groups".to_string(),
                            ));
                        }
                        _ => {
                            return Err(RegexError::Unsupported(
                                "special group syntax".to_string(),
                            ));
                        }
                    }
                    self.enter()?;
                    let inner = self.parse_alternation()?;
                    if self.bump() != Some(')') {
                        return Err(RegexError::Syntax("missing ')'".to_string()));
                    }
                    self.leave();
                    Ok(inner)
                } else {
                    self.captures += 1;
                    let index = self.captures;
                    self.enter()?;
                    let inner = self.parse_alternation()?;
                    if self.bump() != Some(')') {
                        return Err(RegexError::Syntax("missing ')'".to_string()));
                    }
                    self.leave();
                    Ok(Node::Capture {
                        index,
                        inner: Box::new(inner),
                    })
                }
            }
            '[' => self.parse_class(),
            '\\' => self.parse_escape(),
            '*' | '+' | '?' => Err(RegexError::Syntax(format!(
                "nothing to repeat before '{ch}'"
            ))),
            ')' => Err(RegexError::Syntax("unmatched ')'".to_string())),
            other => Ok(Node::Char(other)),
        }
    }

    fn parse_escape(&mut self) -> Result<Node, RegexError> {
        let Some(ch) = self.bump() else {
            return Err(RegexError::Syntax("trailing backslash".to_string()));
        };
        match ch {
            'd' => Ok(Node::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Digit(false)],
            })),
            'D' => Ok(Node::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Digit(true)],
            })),
            'w' => Ok(Node::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Word(false)],
            })),
            'W' => Ok(Node::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Word(true)],
            })),
            's' => Ok(Node::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Space(false)],
            })),
            'S' => Ok(Node::Class(CharClass {
                negated: false,
                items: vec![ClassItem::Space(true)],
            })),
            'b' => Ok(Node::WordBoundary),
            'n' => Ok(Node::Char('\n')),
            'r' => Ok(Node::Char('\r')),
            't' => Ok(Node::Char('\t')),
            'f' => Ok(Node::Char('\u{000C}')),
            'v' => Ok(Node::Char('\u{000B}')),
            '0' => Ok(Node::Char('\0')),
            '1'..='9' => {
                let mut index = ch.to_digit(10).unwrap_or(0) as usize;
                while let Some(next) = self.peek() {
                    if let Some(digit) = next.to_digit(10) {
                        self.bump();
                        index = index.saturating_mul(10).saturating_add(digit as usize);
                    } else {
                        break;
                    }
                }
                Ok(Node::Backref(index))
            }
            'x' => {
                let value = self.parse_hex_digits(2)?;
                Ok(Node::Char(value))
            }
            'u' => {
                let value = self.parse_hex_digits(4)?;
                Ok(Node::Char(value))
            }
            other => Ok(Node::Char(other)),
        }
    }

    fn parse_hex_digits(&mut self, count: usize) -> Result<char, RegexError> {
        let mut value = 0u32;
        for _ in 0..count {
            let Some(ch) = self.bump() else {
                return Err(RegexError::Syntax("incomplete hex escape".to_string()));
            };
            let Some(digit) = ch.to_digit(16) else {
                return Err(RegexError::Syntax(format!("invalid hex digit '{ch}'")));
            };
            value = value * 16 + digit;
        }
        char::from_u32(value).ok_or_else(|| RegexError::Syntax("invalid code point".to_string()))
    }

    fn parse_class(&mut self) -> Result<Node, RegexError> {
        let mut negated = false;
        if self.peek() == Some('^') {
            negated = true;
            self.bump();
        }
        let mut items = Vec::new();
        let mut first = true;
        loop {
            let Some(ch) = self.peek() else {
                return Err(RegexError::Syntax(
                    "unterminated character class".to_string(),
                ));
            };
            if ch == ']' && !first {
                self.bump();
                break;
            }
            first = false;
            let start = self.parse_class_item()?;
            if let ClassItem::Literal(start_char) = start
                && self.peek() == Some('-')
                && self.peek_n(1).is_some_and(|next| next != ']')
            {
                self.bump();
                match self.parse_class_item()? {
                    ClassItem::Literal(end_char) => {
                        if start_char > end_char {
                            return Err(RegexError::Syntax(
                                "character class range is out of order".to_string(),
                            ));
                        }
                        items.push(ClassItem::Range(start_char, end_char));
                        continue;
                    }
                    other => {
                        items.push(ClassItem::Literal(start_char));
                        items.push(ClassItem::Literal('-'));
                        items.push(other);
                        continue;
                    }
                }
            }
            items.push(start);
        }
        Ok(Node::Class(CharClass { negated, items }))
    }

    fn parse_class_item(&mut self) -> Result<ClassItem, RegexError> {
        let Some(ch) = self.bump() else {
            return Err(RegexError::Syntax(
                "unterminated character class".to_string(),
            ));
        };
        if ch != '\\' {
            return Ok(ClassItem::Literal(ch));
        }
        let Some(escaped) = self.bump() else {
            return Err(RegexError::Syntax("trailing backslash".to_string()));
        };
        match escaped {
            'd' => Ok(ClassItem::Digit(false)),
            'D' => Ok(ClassItem::Digit(true)),
            'w' => Ok(ClassItem::Word(false)),
            'W' => Ok(ClassItem::Word(true)),
            's' => Ok(ClassItem::Space(false)),
            'S' => Ok(ClassItem::Space(true)),
            'n' => Ok(ClassItem::Literal('\n')),
            'r' => Ok(ClassItem::Literal('\r')),
            't' => Ok(ClassItem::Literal('\t')),
            'b' => Ok(ClassItem::Literal('\u{0008}')),
            '1'..='9' => Err(RegexError::Unsupported(
                "backreferences in character classes".to_string(),
            )),
            other => Ok(ClassItem::Literal(other)),
        }
    }

    fn parse_quantifier(&mut self, atom: Node) -> Result<Node, RegexError> {
        let (min, max) = match self.peek() {
            Some('*') => {
                self.bump();
                (0, None)
            }
            Some('+') => {
                self.bump();
                (1, None)
            }
            Some('?') => {
                self.bump();
                (0, Some(1))
            }
            Some('{') => {
                let saved = self.pos;
                self.bump();
                match self.parse_braced_quantifier() {
                    Some(bounds) => bounds,
                    None => {
                        self.pos = saved;
                        return Ok(atom);
                    }
                }
            }
            _ => return Ok(atom),
        };
        let mut greedy = true;
        if self.peek() == Some('?') {
            self.bump();
            greedy = false;
        }
        Ok(Node::Repeat {
            inner: Box::new(atom),
            min,
            max,
            greedy,
        })
    }

    fn parse_braced_quantifier(&mut self) -> Option<(usize, Option<usize>)> {
        let mut min = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                min.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        if min.is_empty() {
            return None;
        }
        let min_value = min.parse::<usize>().ok()?;
        match self.peek() {
            Some('}') => {
                self.bump();
                Some((min_value, Some(min_value)))
            }
            Some(',') => {
                self.bump();
                let mut max = String::new();
                while let Some(ch) = self.peek() {
                    if ch.is_ascii_digit() {
                        max.push(ch);
                        self.bump();
                    } else {
                        break;
                    }
                }
                if self.peek() != Some('}') {
                    return None;
                }
                self.bump();
                if max.is_empty() {
                    Some((min_value, None))
                } else {
                    let max_value = max.parse::<usize>().ok()?;
                    if max_value < min_value {
                        return None;
                    }
                    Some((min_value, Some(max_value)))
                }
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
struct MatchState {
    pos: usize,
    captures: Vec<Option<(usize, usize)>>,
}

fn match_node(
    node: &Node,
    chars: &[char],
    state: MatchState,
    flags: RegexFlags,
    steps: &mut usize,
) -> Result<Vec<MatchState>, RegexError> {
    *steps += 1;
    if *steps > MAX_STEPS {
        return Err(RegexError::Complexity);
    }
    match node {
        Node::Empty => Ok(vec![state]),
        Node::Char(expected) => match chars.get(state.pos) {
            Some(actual) if chars_equal(*actual, *expected, flags) => Ok(vec![MatchState {
                pos: state.pos + 1,
                captures: state.captures,
            }]),
            _ => Ok(Vec::new()),
        },
        Node::Any => match chars.get(state.pos) {
            Some(ch) if flags.dot_all || !matches!(ch, '\n' | '\r' | '\u{2028}' | '\u{2029}') => {
                Ok(vec![MatchState {
                    pos: state.pos + 1,
                    captures: state.captures,
                }])
            }
            _ => Ok(Vec::new()),
        },
        Node::Class(class) => match chars.get(state.pos) {
            Some(ch) if class_matches(class, *ch, flags) => Ok(vec![MatchState {
                pos: state.pos + 1,
                captures: state.captures,
            }]),
            _ => Ok(Vec::new()),
        },
        Node::AnchorStart => {
            let at_start = state.pos == 0
                || (flags.multiline && chars.get(state.pos.wrapping_sub(1)) == Some(&'\n'));
            if at_start {
                Ok(vec![state])
            } else {
                Ok(Vec::new())
            }
        }
        Node::AnchorEnd => {
            let at_end = state.pos == chars.len()
                || (flags.multiline && chars.get(state.pos) == Some(&'\n'));
            if at_end {
                Ok(vec![state])
            } else {
                Ok(Vec::new())
            }
        }
        Node::WordBoundary => {
            let left = state
                .pos
                .checked_sub(1)
                .and_then(|index| chars.get(index))
                .is_some_and(|ch| is_word(*ch));
            let right = chars.get(state.pos).is_some_and(|ch| is_word(*ch));
            if left != right {
                Ok(vec![state])
            } else {
                Ok(Vec::new())
            }
        }
        Node::Lookahead { inner, positive } => {
            let result = match_node(inner, chars, state.clone(), flags, steps)?;
            let matched = !result.is_empty();
            if matched == *positive {
                Ok(vec![state])
            } else {
                Ok(Vec::new())
            }
        }
        Node::Backref(index) => {
            let Some(Some((start, end))) = state.captures.get(*index).copied() else {
                return Ok(Vec::new());
            };
            let captured = &chars[start..end];
            if state.pos + captured.len() > chars.len() {
                return Ok(Vec::new());
            }
            let slice = &chars[state.pos..state.pos + captured.len()];
            let matches = slice
                .iter()
                .zip(captured.iter())
                .all(|(a, b)| chars_equal(*a, *b, flags));
            if matches {
                Ok(vec![MatchState {
                    pos: state.pos + captured.len(),
                    captures: state.captures,
                }])
            } else {
                Ok(Vec::new())
            }
        }
        Node::Sequence(items) => {
            let mut states = vec![state];
            for item in items {
                let mut next = Vec::new();
                for current in states {
                    next.extend(match_node(item, chars, current, flags, steps)?);
                    if next.len() > MAX_STATES {
                        return Err(RegexError::Complexity);
                    }
                }
                states = next;
                if states.is_empty() {
                    break;
                }
            }
            Ok(states)
        }
        Node::Alternation(branches) => {
            let mut states = Vec::new();
            for branch in branches {
                states.extend(match_node(branch, chars, state.clone(), flags, steps)?);
                if states.len() > MAX_STATES {
                    return Err(RegexError::Complexity);
                }
            }
            Ok(states)
        }
        Node::Repeat {
            inner,
            min,
            max,
            greedy,
        } => {
            let start_pos = state.pos;
            let mut levels: Vec<Vec<MatchState>> = vec![vec![state]];
            let limit = max.unwrap_or_else(|| (chars.len() - start_pos + 1).min(MAX_REPEAT));
            for _ in 0..limit.min(MAX_REPEAT) {
                let mut next = Vec::new();
                for current in levels.last().cloned().unwrap_or_default() {
                    next.extend(match_node(inner, chars, current, flags, steps)?);
                    if next.len() > MAX_STATES {
                        return Err(RegexError::Complexity);
                    }
                }
                if next.is_empty() {
                    break;
                }
                if next.len() == 1
                    && next[0].pos == start_pos
                    && levels.len() > 1
                    && levels
                        .last()
                        .is_some_and(|level| level.len() == 1 && level[0].pos == start_pos)
                {
                    break;
                }
                levels.push(next);
            }
            let mut out = Vec::new();
            if *greedy {
                for (count, level) in levels.iter().enumerate().rev() {
                    if count >= *min {
                        out.extend(level.clone());
                    }
                }
            } else {
                for (count, level) in levels.iter().enumerate() {
                    if count >= *min {
                        out.extend(level.clone());
                    }
                }
            }
            if out.len() > MAX_STATES {
                return Err(RegexError::Complexity);
            }
            Ok(out)
        }
        Node::Capture { index, inner } => {
            let start = state.pos;
            let mut states = match_node(inner, chars, state, flags, steps)?;
            for item in &mut states {
                if *index < item.captures.len() {
                    item.captures[*index] = Some((start, item.pos));
                }
            }
            Ok(states)
        }
    }
}

fn chars_equal(left: char, right: char, flags: RegexFlags) -> bool {
    if left == right {
        return true;
    }
    if !flags.ignore_case {
        return false;
    }
    left.to_lowercase().eq(right.to_lowercase())
}

fn is_word(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn class_matches(class: &CharClass, ch: char, flags: RegexFlags) -> bool {
    let mut matched = false;
    for item in &class.items {
        let item_match = match item {
            ClassItem::Literal(expected) => chars_equal(ch, *expected, flags),
            ClassItem::Range(start, end) => {
                if flags.ignore_case {
                    let ch_lower = ch.to_ascii_lowercase();
                    let start_lower = start.to_ascii_lowercase();
                    let end_lower = end.to_ascii_lowercase();
                    (start_lower..=end_lower).contains(&ch_lower)
                } else {
                    (*start..=*end).contains(&ch)
                }
            }
            ClassItem::Digit(negated) => ch.is_ascii_digit() ^ negated,
            ClassItem::Word(negated) => is_word(ch) ^ negated,
            ClassItem::Space(negated) => ch.is_whitespace() ^ negated,
        };
        if item_match {
            matched = true;
            break;
        }
    }
    if class.negated { !matched } else { matched }
}
