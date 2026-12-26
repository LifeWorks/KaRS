//! Syntax highlighting of Kappa text: a small tokenizer (not the parser:
//! it must never fail, and be cheap enough to run on every key stroke)
//! that splits the text into classed spans. The classes are the CSS
//! classes of style.css (`tok-*`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tok {
    Text,
    Comment,
    /// `%agent:`, `%init:`, ...
    Directive,
    /// `'rule name'`, `"file"`
    Str,
    Number,
    /// `[T]`, `[E]`, `[true]`, `[log]`, ...
    Primitive,
    /// an agent name (an identifier before `(`)
    Agent,
    /// `->`, `<->`, `@`, `|`, ...
    Operator,
    /// `$ADD`, `$DIN`, ... and keywords `do`, `repeat`, `alarm`
    Keyword,
}

impl Tok {
    pub fn class(self) -> &'static str {
        match self {
            Tok::Text => "tok-text",
            Tok::Comment => "tok-comment",
            Tok::Directive => "tok-directive",
            Tok::Str => "tok-string",
            Tok::Number => "tok-number",
            Tok::Primitive => "tok-primitive",
            Tok::Agent => "tok-agent",
            Tok::Operator => "tok-operator",
            Tok::Keyword => "tok-keyword",
        }
    }
}

const KEYWORDS: &[&str] = &["do", "repeat", "alarm", "inf", "until"];

fn is_id_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_id(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '+'
}

/// The spans of `text`, in order, covering all of it
pub fn tokenize(text: &str) -> Vec<(Tok, &str)> {
    let b: Vec<(usize, char)> = text.char_indices().collect();
    let at = |i: usize| b.get(i).map(|x| x.1);
    let off = |i: usize| b.get(i).map(|x| x.0).unwrap_or(text.len());
    let mut out: Vec<(Tok, &str)> = Vec::new();
    let mut push = |t: Tok, from: usize, to: usize| {
        let s = &text[off(from)..off(to)];
        if s.is_empty() {
            return;
        }
        match out.last_mut() {
            Some((lt, ls)) if *lt == t && t == Tok::Text => {
                // merge plain text (ls ends where s starts)
                let start = ls.as_ptr() as usize - text.as_ptr() as usize;
                *ls = &text[start..off(to)];
            }
            _ => out.push((t, s)),
        }
    };
    let mut i = 0;
    while i < b.len() {
        let c = b[i].1;
        let start = i;
        let tok = if c == '/' && at(i + 1) == Some('/') {
            while i < b.len() && b[i].1 != '\n' {
                i += 1;
            }
            Tok::Comment
        } else if c == '/' && at(i + 1) == Some('*') {
            i += 2;
            while i < b.len() && !(b[i].1 == '*' && at(i + 1) == Some('/')) {
                i += 1;
            }
            i = (i + 2).min(b.len());
            Tok::Comment
        } else if c == '%' && at(i + 1).is_some_and(is_id_start) {
            i += 1;
            while at(i).is_some_and(is_id) {
                i += 1;
            }
            if at(i) == Some(':') {
                i += 1;
            }
            Tok::Directive
        } else if c == '\'' || c == '"' {
            i += 1;
            while i < b.len() && b[i].1 != c && b[i].1 != '\n' {
                i += 1;
            }
            if at(i) == Some(c) {
                i += 1;
            }
            Tok::Str
        } else if c == '[' {
            let mut j = i + 1;
            while at(j).is_some_and(|c| c == ' ' || is_id(c) || c == '?' || c == ':') {
                j += 1;
            }
            let inner = text[off(i + 1)..off(j)].trim();
            let first = inner.chars().next();
            if at(j) == Some(']') && first.is_some_and(|c| c.is_ascii_alphabetic() || c == '?' || c == ':') {
                i = j + 1;
                Tok::Primitive
            } else {
                i += 1;
                Tok::Text
            }
        } else if c.is_ascii_digit() || (c == '.' && at(i + 1).is_some_and(|c| c.is_ascii_digit())) {
            while at(i).is_some_and(|c| c.is_ascii_digit() || c == '.') {
                i += 1;
            }
            if at(i).is_some_and(|c| c == 'e' || c == 'E') {
                let j = if at(i + 1).is_some_and(|c| c == '+' || c == '-') { i + 2 } else { i + 1 };
                if at(j).is_some_and(|c| c.is_ascii_digit()) {
                    i = j;
                    while at(i).is_some_and(|c| c.is_ascii_digit()) {
                        i += 1;
                    }
                }
            }
            Tok::Number
        } else if c == '$' && at(i + 1).is_some_and(is_id_start) {
            i += 1;
            while at(i).is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                i += 1;
            }
            Tok::Keyword
        } else if is_id_start(c) {
            while at(i).is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
                i += 1;
            }
            let w = &text[off(start)..off(i)];
            if at(i) == Some('(') {
                Tok::Agent
            } else if KEYWORDS.contains(&w) {
                Tok::Keyword
            } else {
                Tok::Text
            }
        } else if c == '-' && at(i + 1) == Some('>') {
            i += 2;
            Tok::Operator
        } else if c == '<' && at(i + 1) == Some('-') && at(i + 2) == Some('>') {
            i += 3;
            Tok::Operator
        } else if matches!(c, '@' | '|' | ';' | '=' | '+' | '*' | '^' | '<' | '>' | '&') {
            i += 1;
            Tok::Operator
        } else {
            i += 1;
            Tok::Text
        };
        push(tok, start, i);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spans_cover_the_text() {
        let src = include_str!("../../core/tests/models/abc.ka");
        let t = tokenize(src);
        assert_eq!(t.iter().map(|x| x.1).collect::<String>(), src);
        // and any prefix of it (the text while it is typed)
        for n in (0..src.len()).filter(|n| src.is_char_boundary(*n)).step_by(7) {
            let p = &src[..n];
            assert_eq!(tokenize(p).iter().map(|x| x.1).collect::<String>(), p);
        }
        assert_eq!(tokenize("").len(), 0);
        assert_eq!(tokenize("/* open").iter().map(|x| x.1).collect::<String>(), "/* open");
        assert_eq!(tokenize("'é ü").iter().map(|x| x.1).collect::<String>(), "'é ü");
    }

    #[test]
    fn classes() {
        let t = tokenize("%agent: A(x{u p}) // sig\n'r' A(x[.]) -> A(x[1]) @ 1.0E-4\n%obs: 'T' [T] + 2");
        let has = |tok: Tok, s: &str| t.iter().any(|x| *x == (tok, s));
        assert!(has(Tok::Directive, "%agent:"));
        assert!(has(Tok::Agent, "A"));
        assert!(has(Tok::Comment, "// sig"));
        assert!(has(Tok::Str, "'r'"));
        assert!(has(Tok::Operator, "->"));
        assert!(has(Tok::Number, "1.0E-4"));
        assert!(has(Tok::Primitive, "[T]"));
        assert!(!has(Tok::Primitive, "[.]"));
        assert!(!has(Tok::Primitive, "[1]"));
    }
}
