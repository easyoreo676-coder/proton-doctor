#[derive(Debug, Clone)]
pub enum Vdf {
    Str(String),
    Map(Vec<(String, Vdf)>),
}

enum Tok {
    Open,
    Close,
    Str(String),
}

struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
}

impl Lexer<'_> {
    fn next(&mut self) -> Option<Tok> {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"//") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                continue;
            }
            break;
        }
        let c = *self.s.get(self.i)?;
        self.i += 1;
        match c {
            b'{' => Some(Tok::Open),
            b'}' => Some(Tok::Close),
            b'"' => {
                let mut out = Vec::new();
                while let Some(&b) = self.s.get(self.i) {
                    self.i += 1;
                    match b {
                        b'"' => break,
                        b'\\' => {
                            let e = self.s.get(self.i).copied().unwrap_or(b'\\');
                            self.i += 1;
                            out.push(match e {
                                b'n' => b'\n',
                                b't' => b'\t',
                                other => other,
                            });
                        }
                        _ => out.push(b),
                    }
                }
                Some(Tok::Str(String::from_utf8_lossy(&out).into_owned()))
            }
            _ => {
                let start = self.i - 1;
                while self.i < self.s.len() && !matches!(self.s[self.i], b'{' | b'}' | b'"') && !self.s[self.i].is_ascii_whitespace() {
                    self.i += 1;
                }
                Some(Tok::Str(String::from_utf8_lossy(&self.s[start..self.i]).into_owned()))
            }
        }
    }

    fn map(&mut self, nested: bool) -> Option<Vec<(String, Vdf)>> {
        let mut out = Vec::new();
        loop {
            match self.next() {
                None if !nested => return Some(out),
                None => return None,
                Some(Tok::Close) if nested => return Some(out),
                Some(Tok::Close) | Some(Tok::Open) => return None,
                Some(Tok::Str(key)) => {
                    let value = match self.next()? {
                        Tok::Open => Vdf::Map(self.map(true)?),
                        Tok::Str(s) => Vdf::Str(s),
                        Tok::Close => return None,
                    };
                    out.push((key, value));
                }
            }
        }
    }
}

impl Vdf {
    pub fn parse(src: &str) -> Option<Vdf> {
        Lexer { s: src.as_bytes(), i: 0 }.map(false).map(Vdf::Map)
    }

    pub fn load(path: &std::path::Path) -> Option<Vdf> {
        Vdf::parse(&std::fs::read_to_string(path).ok()?)
    }

    pub fn get(&self, key: &str) -> Option<&Vdf> {
        self.entries().iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
    }

    pub fn at(&self, keys: &[&str]) -> Option<&Vdf> {
        keys.iter().try_fold(self, |v, k| v.get(k))
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            Vdf::Map(_) => None,
        }
    }

    pub fn entries(&self) -> &[(String, Vdf)] {
        match self {
            Vdf::Map(m) => m,
            Vdf::Str(_) => &[],
        }
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut Vdf> {
        match self {
            Vdf::Map(m) => m.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v),
            Vdf::Str(_) => None,
        }
    }

    pub fn child(&mut self, key: &str) -> Option<&mut Vdf> {
        if let Vdf::Map(m) = self {
            if !m.iter().any(|(k, _)| k.eq_ignore_ascii_case(key)) {
                m.push((key.into(), Vdf::Map(vec![])));
            }
        }
        self.get_mut(key)
    }

    pub fn path_mut(&mut self, keys: &[&str]) -> Option<&mut Vdf> {
        keys.iter().try_fold(self, |v, k| v.child(k))
    }

    pub fn set(&mut self, key: &str, value: Vdf) -> bool {
        match self.get_mut(key) {
            Some(v) => *v = value,
            None => match self {
                Vdf::Map(m) => m.push((key.into(), value)),
                Vdf::Str(_) => return false,
            },
        }
        true
    }

    pub fn remove(&mut self, key: &str) -> Option<Vdf> {
        let Vdf::Map(m) = self else { return None };
        let i = m.iter().position(|(k, _)| k.eq_ignore_ascii_case(key))?;
        Some(m.remove(i).1)
    }

    pub fn to_text(&self) -> String {
        fn q(s: &str) -> String {
            let mut o = String::with_capacity(s.len() + 2);
            o.push('"');
            for c in s.chars() {
                match c {
                    '"' => o.push_str("\\\""),
                    '\\' => o.push_str("\\\\"),
                    c => o.push(c),
                }
            }
            o.push('"');
            o
        }
        fn walk(m: &[(String, Vdf)], depth: usize, out: &mut String) {
            let pad = "\t".repeat(depth);
            for (k, v) in m {
                match v {
                    Vdf::Str(s) => out.push_str(&format!("{pad}{}\t\t{}\n", q(k), q(s))),
                    Vdf::Map(c) => {
                        out.push_str(&format!("{pad}{}\n{pad}{{\n", q(k)));
                        walk(c, depth + 1, out);
                        out.push_str(&format!("{pad}}}\n"));
                    }
                }
            }
        }
        let mut out = String::new();
        walk(self.entries(), 0, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Vdf;

    #[test]
    fn parses_nested_and_escapes() {
        let v = Vdf::parse("\"a\"\n{\n// hi\n\"Path\" \"C:\\\\x\"\n\"b\" { \"c\" \"1\" }\n}").unwrap();
        assert_eq!(v.at(&["A", "path"]).and_then(Vdf::as_str), Some("C:\\x"));
        assert_eq!(v.at(&["a", "b"]).and_then(|b| b.str("c")), Some("1"));
    }

    #[test]
    fn round_trips() {
        let src = "\"a\"\n{\n\t\"q\"\t\t\"say \\\"hi\\\" C:\\\\x\"\n\t\"b\"\n\t{\n\t\t\"c\"\t\t\"1\"\n\t}\n}\n";
        let mut v = Vdf::parse(src).unwrap();
        assert_eq!(v.to_text(), src);
        v.path_mut(&["a", "new", "deep"]).unwrap().set("k", Vdf::Str("v".into()));
        let back = Vdf::parse(&v.to_text()).unwrap();
        assert_eq!(back.at(&["a", "new", "deep", "k"]).and_then(Vdf::as_str), Some("v"));
        assert_eq!(back.at(&["a", "q"]).and_then(Vdf::as_str), Some("say \"hi\" C:\\x"));
    }
}
