//! The layout of `weasel fmt` (§ 14.2): one layout for every file, without options.
//!
//! The formatter works on the tokens of a file and keeps its line structure: it changes
//! the spaces inside a line, the indentation and a few line breaks (blocks, statements,
//! bodies without braces), and keeps the other line breaks, at most one blank line in a
//! row, and the comments. A file with a syntax error is not formatted.

use crate::diag::Result;
use crate::lexer::{self, Token, TokenKind as K};
use crate::source::FileId;

/// The text of `text` in the layout of WaSL, or its first syntax error.
pub fn format(file: FileId, text: &str) -> Result<String> {
    let tokens = lexer::tokenize(file, text)?;
    crate::parser::parse(tokens.clone())?;
    Ok(Formatter::new(text, tokens).run())
}

/// What an open `{`, `(`, `[` or `<` is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Open {
    /// A block of code, whose statements end with `;`.
    Code,
    /// The body of a `record`, `enum`, `variant`, `flags` or `resource`, whose items
    /// end with `,` (or are functions, for a resource).
    Decl,
    /// `(`, `[` or the `{` of a literal: the output line where it opened, and the
    /// indentation of that line.
    Group(usize, usize),
    /// The `<` of a type, like a group.
    Type(usize, usize),
}

struct Formatter<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    out: String,
    /// The output line, counted from 0.
    line: usize,
    stack: Vec<Open>,
    /// The kind of block that the next `{` at this depth opens, set by a keyword.
    pending: Option<(usize, Open)>,
    /// The depth of the condition of `if`, `while`, `for` or `match` being read.
    condition: Option<usize>,
    /// A body without braces starts at the next token.
    braceless_next: bool,
    /// The depth of the body without braces being written.
    braceless: Option<usize>,
    /// The statement of the current line is not finished: a new line continues it.
    open_statement: bool,
    /// The tokens `}`, `>` and `>>` that closed a literal or a type.
    closed: Vec<usize>,
    /// The indentation of the output line.
    line_indent: usize,
    /// Inside the package path of `use`, `import` or `export`.
    path: bool,
}

impl<'a> Formatter<'a> {
    fn new(text: &'a str, tokens: Vec<Token>) -> Self {
        Formatter {
            text,
            tokens,
            out: String::new(),
            line: 0,
            stack: Vec::new(),
            pending: None,
            condition: None,
            braceless_next: false,
            braceless: None,
            open_statement: false,
            closed: Vec::new(),
            line_indent: 0,
            path: false,
        }
    }

    fn source(&self, i: usize) -> &'a str {
        let span = self.tokens[i].span;
        &self.text[span.start as usize..span.end as usize]
    }

    fn kind(&self, i: usize) -> &K {
        &self.tokens[i].kind
    }

    /// The text between token `i - 1` and token `i`.
    fn gap(&self, i: usize) -> &'a str {
        let start = if i == 0 {
            0
        } else {
            self.tokens[i - 1].span.end as usize
        };
        &self.text[start..self.tokens[i].span.start as usize]
    }

    fn run(mut self) -> String {
        let uses = self.sorted_uses();
        let first = uses.as_ref().map_or(0, |(_, next)| *next);
        if let Some((lines, _)) = &uses {
            // The comments at the start of the file stay before the `use` items.
            let (_, blank) = self.comments(0, true);
            if blank {
                self.out.push('\n');
            }
            for line in lines {
                self.out.push_str(line);
                self.out.push('\n');
            }
            self.out.push('\n');
            self.line = self.out.matches('\n').count();
        }
        let count = self.tokens.len();
        for i in first..count {
            if matches!(self.kind(i), K::Eof) {
                self.comments(i, true);
                break;
            }
            self.token(i);
        }
        let mut out = self.out.trim_end().to_string();
        out.push('\n');
        out
    }

    /// The `use` items at the start of the file, sorted, one per line, and the index of
    /// the token after them. Comments among them keep them as they are.
    fn sorted_uses(&self) -> Option<(Vec<String>, usize)> {
        let mut items = Vec::new();
        let mut i = 0;
        while matches!(self.kind(i), K::Use) {
            if i > 0 && self.gap(i).contains("//") {
                return None;
            }
            let start = i;
            while !matches!(self.kind(i), K::Semi | K::Eof) {
                i += 1;
            }
            let words: Vec<&str> = (start..i).map(|k| self.source(k)).collect();
            let mut line = String::new();
            for (k, w) in words.iter().enumerate() {
                let spaced = matches!(*w, "use" | "as")
                    || (k > 0 && matches!(words[k - 1], "use" | "as"));
                if k > 0 && spaced {
                    line.push(' ');
                }
                line.push_str(w);
            }
            line.push(';');
            items.push(line);
            i += 1;
        }
        if items.is_empty() {
            return None;
        }
        items.sort();
        Some((items, i))
    }

    fn depth(&self) -> usize {
        self.stack.len()
    }

    /// The blocks open, and the lines where the open groups started, for an indentation.
    fn indent(&self) -> usize {
        let blocks = self
            .stack
            .iter()
            .filter(|o| matches!(o, Open::Code | Open::Decl))
            .count();
        let mut lines: Vec<usize> = self
            .stack
            .iter()
            .filter_map(|o| match o {
                Open::Group(l, _) | Open::Type(l, _) => Some(*l),
                _ => None,
            })
            .collect();
        lines.dedup();
        let groups = lines.len();
        let extra = if groups == 0 && (self.open_statement || self.braceless.is_some()) {
            1
        } else {
            0
        };
        blocks + groups + extra
    }

    fn newline(&mut self, blank: bool) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        if self.out.is_empty() {
            return;
        }
        if !self.out.ends_with('\n') {
            self.out.push('\n');
            self.line += 1;
        }
        if blank && !self.out.ends_with("\n\n") {
            self.out.push('\n');
            self.line += 1;
        }
    }

    fn at_line_start(&self) -> bool {
        self.out.is_empty() || self.out.ends_with('\n')
    }

    fn write_indented(&mut self, text: &str, indent: usize) {
        if self.at_line_start() {
            self.line_indent = indent;
            for _ in 0..indent {
                self.out.push_str("  ");
            }
        }
        self.out.push_str(text);
    }

    /// Writes the comments before token `i`; returns whether the original text had a
    /// line break right before the token, and a blank line.
    fn comments(&mut self, i: usize, end: bool) -> (bool, bool) {
        let gap = self.gap(i);
        let mut newline = false;
        let blank;
        let mut rest = gap;
        // After a comment, its own line break is already written.
        let mut written = 0;
        loop {
            let Some(at) = rest.find("//") else {
                let breaks = rest.matches('\n').count() + written;
                newline |= breaks > 0;
                blank = breaks > 1;
                break;
            };
            let before = &rest[..at];
            let breaks = before.matches('\n').count() + written;
            let end_of_comment = rest[at..].find('\n').map_or(rest.len(), |e| at + e);
            let comment = rest[at..end_of_comment].trim_end();
            if breaks == 0 && !self.at_line_start() {
                // A comment at the end of a line of code.
                self.out.push(' ');
                self.out.push_str(comment);
            } else {
                self.newline(breaks > 1);
                let indent = if end { 0 } else { self.comment_indent(i) };
                self.write_indented(comment, indent);
            }
            self.newline(false);
            newline = true;
            written = 1;
            rest = &rest[end_of_comment..];
            // The line break that ends the comment is written.
            if let Some(stripped) = rest.strip_prefix('\n') {
                rest = stripped;
            }
        }
        (newline, blank)
    }

    /// The indentation of a comment on its own line before token `i`: the one of the
    /// line of the token, inside the block that a `}` closes.
    fn comment_indent(&self, _i: usize) -> usize {
        self.indent()
    }

    /// Whether token `i` ends a value, after which `-` is binary and `(` a call.
    fn ends_value(&self, i: usize) -> bool {
        matches!(
            self.kind(i),
            K::Ident(_)
                | K::Int(_)
                | K::Float(_)
                | K::Str(_)
                | K::Char(_)
                | K::Type(_)
                | K::True
                | K::False
                | K::SelfKw
                | K::RParen
                | K::RBracket
                | K::Question
                | K::Underscore
                | K::Constructor
                | K::KwChar
                | K::KwString
                | K::KwList
                | K::KwTuple
                | K::KwStream
                | K::KwFuture
                | K::KwStreamWriter
                | K::KwFutureWriter
                | K::KwOption
                | K::KwResult
                | K::Borrow
                | K::KwTask
        ) || (matches!(self.kind(i), K::Return) && i > 0 && matches!(self.kind(i - 1), K::Dot))
            || (matches!(self.kind(i), K::RBrace | K::Gt | K::Shr) && self.closed_group(i))
    }

    /// Whether token `i`, a `}`, `>` or `>>`, closed a literal or a type rather than a
    /// block or a comparison. Recorded while writing.
    fn closed_group(&self, i: usize) -> bool {
        self.closed.contains(&i)
    }

    /// Whether `<` at token `i` opens the parameters of a type.
    fn opens_type(&self, i: usize) -> bool {
        i > 0
            && matches!(
                self.kind(i - 1),
                K::KwList
                    | K::KwTuple
                    | K::KwStream
                    | K::KwFuture
                    | K::KwStreamWriter
                    | K::KwFutureWriter
                    | K::KwOption
                    | K::KwResult
                    | K::Borrow
            )
    }

    fn token(&mut self, i: usize) {
        let kind = self.kind(i).clone();
        let (had_newline, had_blank) = self.comments(i, false);
        let prev = (i > 0).then(|| self.kind(i - 1).clone());

        // Closing brackets leave the stack before the line of the token is indented.
        let closing_block =
            matches!(kind, K::RBrace) && matches!(self.stack.last(), Some(Open::Code | Open::Decl));
        let closing_group = matches!(kind, K::RParen | K::RBracket)
            || (matches!(kind, K::RBrace) && !closing_block)
            || (matches!(kind, K::Gt | K::Shr)
                && matches!(self.stack.last(), Some(Open::Type(..))));
        let mut closing_indent = None;
        if closing_group {
            let pops = if matches!(kind, K::Shr) { 2 } else { 1 };
            for _ in 0..pops {
                if let Some(Open::Group(_, indent) | Open::Type(_, indent)) = self.stack.last() {
                    closing_indent = Some(*indent);
                    self.stack.pop();
                }
            }
            if matches!(kind, K::RBrace | K::Gt | K::Shr) {
                self.closed.push(i);
            }
        }
        if closing_block {
            self.stack.pop();
            self.open_statement = false;
        }

        // Line breaks.
        let joined_else = matches!(kind, K::Else) && i > 0 && self.block_closed_at(i - 1);
        let forced = if self.braceless_next {
            Some(false)
        } else if closing_block && !matches!(prev, Some(K::LBrace)) {
            Some(had_blank)
        } else {
            None
        };
        if let Some(blank) = forced {
            self.newline(blank && !self.out.is_empty());
        } else if matches!(kind, K::LBrace) && self.block_pending() {
            // `{` of a block stays at the end of its line.
        } else if joined_else {
        } else if had_newline {
            self.newline(had_blank);
        }
        if self.braceless_next {
            self.braceless_next = false;
            self.braceless = Some(self.depth());
        }

        // Spaces inside a line.
        let text = self.source(i);
        if self.at_line_start() {
            let indent = closing_indent.unwrap_or_else(|| self.indent());
            self.write_indented(text, indent);
        } else {
            if self.space_before(i, &kind, prev.as_ref()) {
                self.out.push(' ');
            }
            self.out.push_str(text);
        }

        // What the token opens and ends.
        match kind {
            K::Use | K::Import | K::Export => self.path = true,
            K::Semi | K::LBrace | K::As => self.path = false,
            _ => {}
        }
        match kind {
            K::World | K::Interface | K::Func | K::Constructor | K::Export | K::Case => {
                self.pending = Some((self.depth(), Open::Code));
            }
            K::Record | K::Enum | K::Variant | K::Flags | K::Resource => {
                self.pending = Some((self.depth(), Open::Decl));
            }
            K::If | K::While | K::For | K::Match => {
                self.pending = Some((self.depth(), Open::Code));
                self.condition = Some(self.depth());
            }
            K::Else => {
                if !matches!(self.kind(i + 1), K::LBrace | K::If) {
                    self.pending = None;
                    self.braceless_next = true;
                } else {
                    self.pending = Some((self.depth(), Open::Code));
                }
            }
            K::LBrace => match self.pending {
                Some((d, open)) if d == self.depth() && self.group_depth() == 0 => {
                    self.pending = None;
                    self.stack.push(open);
                    self.open_statement = false;
                    if !matches!(self.kind(i + 1), K::RBrace) {
                        self.end_line(i);
                    }
                    return;
                }
                _ => self.stack.push(Open::Group(self.line, self.line_indent)),
            },
            K::LParen | K::LBracket => self.stack.push(Open::Group(self.line, self.line_indent)),
            K::Lt if self.opens_type(i) => self.stack.push(Open::Type(self.line, self.line_indent)),
            K::RParen => {
                if self.condition == Some(self.depth()) {
                    self.condition = None;
                    if !matches!(self.kind(i + 1), K::LBrace) {
                        self.pending = None;
                        self.braceless_next = true;
                    }
                }
            }
            K::Semi if self.group_depth() == 0 => {
                if self.pending.is_some_and(|(d, _)| d == self.depth()) {
                    self.pending = None;
                }
                self.braceless = None;
                self.open_statement = false;
                self.end_line(i);
                return;
            }
            K::Comma
                if self.group_depth() == 0 && matches!(self.stack.last(), Some(Open::Decl)) =>
            {
                self.open_statement = false;
                self.end_line(i);
                return;
            }
            K::RBrace if closing_block => {
                let next = self.kind(i + 1).clone();
                if !matches!(next, K::Else | K::Eof) {
                    self.end_line(i);
                }
                return;
            }
            _ => {}
        }
        self.open_statement = true;
    }

    /// Ends the output line after token `i`, unless a comment follows it on its line.
    fn end_line(&mut self, i: usize) {
        let gap = self.gap(i + 1);
        let line = gap.split('\n').next().unwrap_or("");
        if !line.contains("//") {
            self.newline(false);
        }
    }

    fn block_pending(&self) -> bool {
        self.pending.is_some_and(|(d, _)| d == self.depth())
    }

    fn block_closed_at(&self, i: usize) -> bool {
        matches!(self.kind(i), K::RBrace) && !self.closed.contains(&i)
    }

    /// The open groups inside the innermost block.
    fn group_depth(&self) -> usize {
        self.stack
            .iter()
            .rev()
            .take_while(|o| matches!(o, Open::Group(..) | Open::Type(..)))
            .count()
    }

    fn space_before(&self, i: usize, kind: &K, prev: Option<&K>) -> bool {
        let Some(prev) = prev else { return false };
        // A package path, such as `wasi:http/types@0.3.0`.
        if self.path
            && !matches!(kind, K::LBrace | K::As)
            && !matches!(prev, K::Use | K::Import | K::Export | K::As)
        {
            return false;
        }
        // After an opening bracket, a unary operator, `.` and `::`.
        if matches!(prev, K::LParen | K::LBracket | K::Dot | K::ColonColon) {
            return false;
        }
        if matches!(prev, K::Lt) && self.after_type_open(i) {
            return false;
        }
        if matches!(prev, K::Bang) {
            return false;
        }
        if matches!(prev, K::Minus) && i >= 2 && !self.ends_value(i - 2) {
            return false;
        }
        match kind {
            K::RParen
            | K::RBracket
            | K::Comma
            | K::Semi
            | K::Dot
            | K::Question
            | K::Colon
            | K::ColonColon => false,
            K::RBrace => true,
            K::LParen | K::LBracket => !self.ends_value(i - 1),
            K::Lt if self.opens_type(i) => false,
            K::Gt | K::Shr if self.closed.contains(&i) => false,
            _ => true,
        }
    }

    /// Whether token `i` directly follows the `<` of a type.
    fn after_type_open(&self, i: usize) -> bool {
        i >= 2 && self.opens_type(i - 1)
    }
}
