//! The files of the content as they are written: a tree of fields and words, each with what it points at. For whoever
//! tells of entries without knowing their kinds, so that a new kind or field needs no word there.

/// What a word in a file points at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Points {
    /// The entry of that name in a folder.
    At(&'static str),
    /// Every entry that carries the word as a tag.
    Wants,
    /// Nothing: it is a tag the entry carries itself.
    Carries,
}

/// A word that points at something, as it was met while reading.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Link {
    pub file: String,
    pub points: Points,
    pub word: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Node {
    /// A number, `true`, the name of a choice, or a word of a plan that is asked for: `$light`.
    Word(String),
    Text(String, Option<Points>),
    List(Vec<Self>),
    /// Values side by side in round brackets.
    Row(Vec<Self>),
    Fields(Vec<(String, Self)>),
    Pairs(Vec<(Self, Self)>),
    /// A choice with something to it: `Can("cut")`.
    Named(String, Box<Self>),
}

impl Node {
    /// Reads a file, and marks its words with the links that reading it as an entry brought up, which come in the same
    /// order. `None` for what is no RON.
    pub fn read(text: &str, links: &[Link]) -> Option<Self> {
        let mut r = Reader { text, at: 0 };
        let mut node = r.node()?;
        r.space();
        if r.at != text.len() {
            return None;
        }
        let mut links = links.iter().peekable();
        node.mark(&mut links);
        Some(node)
    }

    fn mark<'a>(&mut self, links: &mut std::iter::Peekable<impl Iterator<Item = &'a Link>>) {
        match self {
            Self::Word(_) => {}
            Self::Text(t, points) => {
                if let Some(l) = links.next_if(|l| l.word == *t) {
                    *points = Some(l.points);
                }
            }
            Self::List(all) | Self::Row(all) => all.iter_mut().for_each(|n| n.mark(links)),
            Self::Fields(all) => all.iter_mut().for_each(|(_, n)| n.mark(links)),
            Self::Pairs(all) => all.iter_mut().for_each(|(k, v)| {
                k.mark(links);
                v.mark(links);
            }),
            Self::Named(_, n) => n.mark(links),
        }
    }

    pub fn field(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Fields(all) => all.iter().find(|f| f.0 == name).map(|f| &f.1),
            _ => None,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(t, _) => Some(t),
            _ => None,
        }
    }

    /// Every text in it that points at something, with the names of the fields it lies in, outermost first.
    pub fn points<'a>(
        &'a self,
        path: &mut Vec<&'a str>,
        tell: &mut impl FnMut(&[&'a str], &'a str, Points),
    ) {
        match self {
            Self::Word(_) => {}
            Self::Text(t, p) => {
                if let Some(p) = p {
                    tell(path, t, *p);
                }
            }
            Self::List(all) | Self::Row(all) => all.iter().for_each(|n| n.points(path, tell)),
            Self::Fields(all) => {
                for (name, n) in all {
                    path.push(name);
                    n.points(path, tell);
                    path.pop();
                }
            }
            Self::Pairs(all) => {
                for (k, v) in all {
                    k.points(path, tell);
                    v.points(path, tell);
                }
            }
            Self::Named(_, n) => n.points(path, tell),
        }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn space(&mut self) {
        loop {
            let rest = self.rest();
            let blank = rest.len() - rest.trim_start().len();
            self.at += blank;
            let rest = self.rest();
            if rest.starts_with("//") {
                self.at += rest.find('\n').unwrap_or(rest.len());
            } else if rest.starts_with("/*") {
                self.at += rest.find("*/").map_or(rest.len(), |i| i + 2);
            } else if blank == 0 {
                return;
            }
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.space();
        let is = self.peek() == Some(c);
        if is {
            self.at += c.len_utf8();
        }
        is
    }

    fn word(&mut self) -> Option<String> {
        self.space();
        let rest = self.rest();
        let end = rest
            .find(|c: char| !(c.is_alphanumeric() || "_+-.#$".contains(c)))
            .unwrap_or(rest.len());
        let word = rest[..end].to_owned();
        self.at += end;
        (end > 0).then_some(word)
    }

    fn quoted(&mut self) -> Option<String> {
        self.at += 1;
        let mut out = String::new();
        loop {
            let c = self.peek()?;
            self.at += c.len_utf8();
            match c {
                '"' => return Some(out),
                '\\' => {
                    let c = self.peek()?;
                    self.at += c.len_utf8();
                    match c {
                        'n' => out.push('\n'),
                        't' => out.push('\t'),
                        // The end of a line and what the next begins with are not there.
                        '\n' => self.at += self.rest().len() - self.rest().trim_start().len(),
                        c => out.push(c),
                    }
                }
                c => out.push(c),
            }
        }
    }

    /// Whether a field begins here: a name and a colon.
    fn named(&mut self) -> Option<String> {
        let from = self.at;
        let name = self.word();
        if name.is_some() && self.eat(':') {
            return name;
        }
        self.at = from;
        None
    }

    fn all(&mut self, end: char) -> Option<Vec<Node>> {
        let mut out = Vec::new();
        while !self.eat(end) {
            out.push(self.node()?);
            if !self.eat(',') {
                return self.eat(end).then_some(out);
            }
        }
        Some(out)
    }

    fn round(&mut self) -> Option<Node> {
        let (mut fields, mut row) = (Vec::new(), Vec::new());
        while !self.eat(')') {
            match self.named() {
                Some(name) => fields.push((name, self.node()?)),
                None => row.push(self.node()?),
            }
            if !self.eat(',') {
                if !self.eat(')') {
                    return None;
                }
                break;
            }
        }
        Some(if fields.is_empty() {
            Node::Row(row)
        } else {
            Node::Fields(fields)
        })
    }

    fn node(&mut self) -> Option<Node> {
        self.space();
        match self.peek()? {
            '"' => Some(Node::Text(self.quoted()?, None)),
            '\'' => {
                let c = self.rest().chars().nth(1)?;
                self.at += 2 + c.len_utf8();
                Some(Node::Text(c.to_string(), None))
            }
            '[' => {
                self.at += 1;
                Some(Node::List(self.all(']')?))
            }
            '(' => {
                self.at += 1;
                self.round()
            }
            '{' => {
                self.at += 1;
                let mut out = Vec::new();
                while !self.eat('}') {
                    let k = self.node()?;
                    if !self.eat(':') {
                        return None;
                    }
                    out.push((k, self.node()?));
                    if !self.eat(',') {
                        return self.eat('}').then_some(Node::Pairs(out));
                    }
                }
                Some(Node::Pairs(out))
            }
            _ => {
                let word = self.word()?;
                if self.peek() == Some('(') {
                    self.at += 1;
                    let inner = match self.round()? {
                        Node::Row(mut one) if one.len() == 1 => one.remove(0),
                        n => n,
                    };
                    return Some(Node::Named(word, Box::new(inner)));
                }
                Some(Node::Word(word))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Content;

    #[test]
    fn every_file_can_be_read_as_a_tree_with_all_its_links() {
        let files = Content::worked(&Content::embedded_files()).ok().unwrap();
        let (_, links) = Content::traced(&files).ok().unwrap();
        for (path, text) in &files {
            let own: Vec<Link> = links.iter().filter(|l| l.file == *path).cloned().collect();
            let node = Node::read(text, &own).unwrap_or_else(|| panic!("{path} is not understood"));
            let mut met = 0;
            node.points(&mut Vec::new(), &mut |_, _, _| met += 1);
            assert_eq!(met, own.len(), "{path}: some links have no place in it");
        }
    }

    #[test]
    fn a_word_is_marked_with_what_the_program_took_it_for() {
        let files: Vec<_> = [
            ("ramps/sand.ron", "(steps: [0, 0x808080, 0xffffff], ink: 0)"),
            (
                "materials/sand.ron",
                "(name: \"Sand\", ramp: \"sand\", tags: [\"dry\"], ground: (layers: []), covers: 1) // the end",
            ),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .into();
        let (_, links) = Content::traced(&files).ok().unwrap();
        let node = Node::read(&files[1].1, &links).unwrap();
        let Some(Node::Text(_, points)) = node.field("ramp") else {
            panic!("{node:?}")
        };
        assert_eq!(*points, Some(Points::At("ramps")));
        assert_eq!(node.field("name").and_then(Node::text), Some("Sand"));
    }
}
