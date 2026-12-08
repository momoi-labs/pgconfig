//! Just enough of Perl's data syntax to read `guc_parameters.dat`: a list of
//! `{ key => 'value', ... }` entries with `#` comments.

use std::collections::HashMap;

/// Parses a `guc_parameters.dat` file into its entries.
pub(crate) fn parse(source: &str) -> Result<Vec<HashMap<String, String>>, String> {
    let mut parser = Parser { source, at: 0 };
    parser.skip()?;
    parser.expect("[")?;
    let mut entries = Vec::new();
    loop {
        parser.skip()?;
        if parser.eat("]") {
            break;
        }
        entries.push(parser.entry()?);
        parser.skip()?;
        if !parser.eat(",") {
            parser.skip()?;
            if parser.eat("]") {
                break;
            }
            return Err(parser.unexpected("`,` or `]`"));
        }
    }
    parser.skip()?;
    if !parser.rest().is_empty() {
        return Err(parser.unexpected("end of file"));
    }
    Ok(entries)
}

struct Parser<'a> {
    source: &'a str,
    at: usize,
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.at..]
    }

    fn skip(&mut self) -> Result<(), String> {
        loop {
            let bytes = self.source.as_bytes();
            while self.at < bytes.len() && bytes[self.at].is_ascii_whitespace() {
                self.at += 1;
            }
            if self.rest().starts_with('#') {
                self.at += self.rest().find('\n').unwrap_or(self.rest().len());
            } else if self.rest().starts_with("/*") {
                let end = self.rest()[2..]
                    .find("*/")
                    .ok_or("an unclosed block comment")?;
                self.at += end + 4;
            } else {
                return Ok(());
            }
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        if self.rest().starts_with(token) {
            self.at += token.len();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str) -> Result<(), String> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.unexpected(token))
        }
    }

    fn unexpected(&self, expected: &str) -> String {
        let preview: String = self.rest().chars().take(20).collect();
        format!("expected {expected} at {preview:?}")
    }

    fn entry(&mut self) -> Result<HashMap<String, String>, String> {
        self.expect("{")?;
        let mut fields = HashMap::new();
        loop {
            self.skip()?;
            if self.eat("}") {
                return Ok(fields);
            }
            let key = self.ident()?;
            self.skip()?;
            self.expect("=>")?;
            self.skip()?;
            let value = self.string()?;
            if fields.insert(key.to_string(), value).is_some() {
                return Err(format!("duplicate field {key:?}"));
            }
            self.skip()?;
            if !self.eat(",") {
                self.skip()?;
                self.expect("}")?;
                return Ok(fields);
            }
        }
    }

    fn ident(&mut self) -> Result<&'a str, String> {
        let bytes = self.source.as_bytes();
        let start = self.at;
        if bytes
            .get(start)
            .is_none_or(|b| !(b.is_ascii_alphabetic() || *b == b'_'))
        {
            return Err(self.unexpected("a field name"));
        }
        self.at += 1;
        while self.at < bytes.len()
            && (bytes[self.at].is_ascii_alphanumeric() || bytes[self.at] == b'_')
        {
            self.at += 1;
        }
        Ok(&self.source[start..self.at])
    }

    /// A Perl single-quoted string: only `\\` and `\'` are escape sequences.
    fn string(&mut self) -> Result<String, String> {
        self.expect("'")?;
        let mut value = String::new();
        let mut chars = self.rest().char_indices();
        while let Some((offset, c)) = chars.next() {
            match c {
                '\\' => {
                    let (_, next) = chars.next().ok_or("an unclosed string")?;
                    match next {
                        '\\' | '\'' => value.push(next),
                        other => {
                            value.push('\\');
                            value.push(other);
                        }
                    }
                }
                '\'' => {
                    self.at += offset + 1;
                    return Ok(value);
                }
                c => value.push(c),
            }
        }
        Err("an unclosed string".into())
    }
}
