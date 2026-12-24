//! What a MusicXML file is read with: an .mxl's archive (zip, its files stored or deflated) and the XML
//! itself, as a tree of its elements. Only what such files have: no namespaces, no document type of its own.

/// an element: its name, its attributes, the text right in it, its elements
#[derive(Clone, Debug, Default)]
pub struct Node { pub name: String, pub attrs: Vec<(String, String)>, pub text: String, pub kids: Vec<Node> }
impl Node {
    pub fn attr(&self, k: &str) -> Option<&str> { self.attrs.iter().find(|a| a.0 == k).map(|a| a.1.as_str()) }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> { self.kids.iter().filter(move |n| n.name == name) }
    /// the element down this path ("pitch/step"), the first at each step
    pub fn at(&self, path: &str) -> Option<&Node> { path.split('/').try_fold(self, |n, k| n.kids.iter().find(|c| c.name == k)) }
    /// its text, trimmed (none: no such element, or nothing in it)
    pub fn word(&self, path: &str) -> Option<&str> { self.at(path).map(|n| n.text.trim()).filter(|t| !t.is_empty()) }
    pub fn num(&self, path: &str) -> Option<f64> { self.word(path)?.parse().ok().filter(|v: &f64| v.is_finite()) }
    pub fn int(&self, path: &str) -> Option<i64> { self.num(path).map(|v| v.round() as i64) }
}

/// how deep elements go: more is no score
const DEEPEST: usize = 64;

fn entity(e: &str) -> Option<char> {
    Some(match e {
        "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" => '\'',
        _ => {
            let n = e.strip_prefix('#')?;
            char::from_u32(match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16).ok()?, None => n.parse().ok()? })?
        }
    })
}
fn unescape(s: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        match rest.find(';').and_then(|e| Some((entity(&rest[1..e])?, e))) {
            Some((c, e)) => { out.push(c); rest = &rest[e + 1..] }
            None => { out.push('&'); rest = &rest[1..] }
        }
    }
    out + rest
}
/// a file's bytes as text: UTF-8, or UTF-16 by its mark
fn decode(b: &[u8]) -> String {
    let wide = |f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| f([c[0], c[1]])).collect::<Vec<_>>());
    match b { [0xff, 0xfe, ..] => wide(u16::from_le_bytes), [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
              _ => String::from_utf8_lossy(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b)).into_owned() }
}

/// the document's element
pub fn parse(bytes: &[u8]) -> Result<Node, String> {
    let text = decode(bytes);
    let mut s = text.as_str();
    let mut open: Vec<Node> = vec![Node::default()];
    let cut = |s: &str, end: &str| s.find(end).map(|i| i + end.len()).ok_or("the file ends in the middle of something");
    while let Some(i) = s.find('<') {
        let top = open.last_mut().unwrap();
        top.text.push_str(&unescape(&s[..i]));
        s = &s[i..];
        if s.starts_with("<!--") { s = &s[cut(s, "-->")?..]; continue }
        if let Some(d) = s.strip_prefix("<![CDATA[") { let e = cut(d, "]]>")?; top.text.push_str(&d[..e - 3]); s = &d[e..]; continue }
        if s.starts_with("<?") { s = &s[cut(s, "?>")?..]; continue }
        if s.starts_with("<!") {
            // (a document type, what it declares itself skipped)
            let e = cut(s, ">")?;
            s = &s[if s[..e].contains('[') { let e = cut(s, "]")?; e + cut(&s[e..], ">")? } else { e }..];
            continue
        }
        if let Some(end) = s.strip_prefix("</") {
            let e = cut(end, ">")?;
            let done = open.pop().unwrap();
            if open.is_empty() || done.name != end[..e - 1].trim() { return Err(format!("</{}> closes nothing", end[..e - 1].trim())) }
            open.last_mut().unwrap().kids.push(done);
            s = &end[e..];
            continue
        }
        // an element's start: its name, its attributes
        let rest = &s[1..];
        let n = rest.find(|c: char| c.is_whitespace() || matches!(c, '/' | '>')).ok_or("the file ends in the middle of something")?;
        let mut node = Node { name: rest[..n].to_string(), ..Node::default() };
        let mut r = rest[n..].trim_start();
        let closed = loop {
            if let Some(x) = r.strip_prefix("/>") { r = x; break true }
            if let Some(x) = r.strip_prefix('>') { r = x; break false }
            let bad = || format!("<{}> isn't written right", rest[..n].chars().take(40).collect::<String>());
            let eq = r.find('=').ok_or_else(bad)?;
            let v = r[eq + 1..].trim_start();
            let q = v.chars().next().filter(|c| matches!(c, '"' | '\'')).ok_or_else(bad)?;
            let e = v[1..].find(q).ok_or_else(bad)?;
            node.attrs.push((r[..eq].trim().to_string(), unescape(&v[1..1 + e])));
            r = v[e + 2..].trim_start();
        };
        s = r;
        if closed { open.last_mut().unwrap().kids.push(node) } else {
            if open.len() > DEEPEST { return Err("its elements go too deep".into()) }
            open.push(node)
        }
    }
    if open.len() != 1 { return Err(format!("<{}> isn't closed", open.last().unwrap().name)) }
    open.pop().unwrap().kids.into_iter().next().ok_or_else(|| "nothing in it".into())
}

// ---- the archive ----

/// the most an archive's file may be unpacked to
const MOST: usize = 256 << 20;

/// DEFLATE's data unpacked (RFC 1951)
fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    struct Bits<'a> { data: &'a [u8], at: usize, bit: u32 }
    impl Bits<'_> {
        fn one(&mut self) -> Option<u32> {
            let b = (*self.data.get(self.at)? as u32 >> self.bit) & 1;
            self.bit += 1;
            if self.bit == 8 { self.bit = 0; self.at += 1 }
            Some(b)
        }
        fn take(&mut self, n: u32) -> Option<u32> { let mut v = 0; for i in 0..n { v |= self.one()? << i } Some(v) }
    }
    /// a Huffman code: how many codes of each length, their symbols in order
    struct Code { count: [u16; 16], symbols: Vec<u16> }
    fn code(lengths: &[u8]) -> Code {
        let mut count = [0; 16];
        for &l in lengths { count[l as usize] += 1 }
        count[0] = 0;
        let mut symbols: Vec<u16> = (0..lengths.len() as u16).filter(|&s| lengths[s as usize] > 0).collect();
        symbols.sort_by_key(|&s| lengths[s as usize]);
        Code { count, symbols }
    }
    fn symbol(b: &mut Bits, c: &Code) -> Option<u16> {
        let (mut v, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            v |= b.one()? as i32;
            let n = c.count[len] as i32;
            if v - n < first { return c.symbols.get((index + v - first) as usize).copied() }
            index += n;
            first = (first + n) << 1;
            v <<= 1;
        }
        None
    }
    const LENGTH: [(u16, u32); 29] = [(3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2),
        (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0)];
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let mut b = Bits { data, at: 0, bit: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let last = b.one()? == 1;
        let (lit, dist) = match b.take(2)? {
            0 => {
                if b.bit > 0 { b.bit = 0; b.at += 1 }
                let n = u16::from_le_bytes([*data.get(b.at)?, *data.get(b.at + 1)?]) as usize;
                out.extend_from_slice(data.get(b.at + 4..b.at + 4 + n)?);
                b.at += 4 + n;
                if last { return Some(out) }
                continue
            }
            1 => {
                let l: Vec<u8> = (0..288).map(|i| match i { 0..=143 => 8, 144..=255 => 9, 256..=279 => 7, _ => 8 }).collect();
                (code(&l), code(&[5; 30]))
            }
            2 => {
                let (nl, nd, nc) = (b.take(5)? as usize + 257, b.take(5)? as usize + 1, b.take(4)? as usize + 4);
                let mut l = [0u8; 19];
                for &k in &ORDER[..nc] { l[k] = b.take(3)? as u8 }
                let lengths = code(&l);
                let mut l: Vec<u8> = Vec::new();
                while l.len() < nl + nd {
                    match symbol(&mut b, &lengths)? {
                        s @ 0..=15 => l.push(s as u8),
                        16 => { let v = *l.last()?; for _ in 0..b.take(2)? + 3 { l.push(v) } }
                        17 => for _ in 0..b.take(3)? + 3 { l.push(0) },
                        _ => for _ in 0..b.take(7)? + 11 { l.push(0) },
                    }
                }
                if l.len() != nl + nd { return None }
                (code(&l[..nl]), code(&l[nl..]))
            }
            _ => return None,
        };
        loop {
            match symbol(&mut b, &lit)? {
                s @ 0..=255 => out.push(s as u8),
                256 => break,
                s => {
                    let (base, extra) = *LENGTH.get(s as usize - 257)?;
                    let n = base as usize + b.take(extra)? as usize;
                    let d = symbol(&mut b, &dist)? as u32;
                    if d > 29 { return None }
                    let extra = if d < 4 { 0 } else { d / 2 - 1 };
                    let far = if d < 4 { d + 1 } else { ((2 + d % 2) << extra) + 1 } as usize + b.take(extra)? as usize;
                    let from = out.len().checked_sub(far)?;
                    for i in 0..n { out.push(out[from + i]) }
                }
            }
            if out.len() > MOST { return None }
        }
        if last { return Some(out) }
    }
}

/// an archive's file by name, from its directory
fn files(zip: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let n2 = |i: usize| Some(u16::from_le_bytes(zip.get(i..i + 2)?.try_into().ok()?) as usize);
    let n4 = |i: usize| Some(u32::from_le_bytes(zip.get(i..i + 4)?.try_into().ok()?) as usize);
    let end = zip.len().checked_sub(22).and_then(|top| (top.saturating_sub(65535)..=top).rev().find(|&i| zip[i..].starts_with(b"PK\x05\x06")))?;
    let (count, mut at) = (n2(end + 10)?, n4(end + 16)?);
    let mut out = Vec::new();
    for _ in 0..count {
        if !zip.get(at..)?.starts_with(b"PK\x01\x02") { return None }
        let (how, size, name, local) = (n2(at + 10)?, n4(at + 20)?, n2(at + 28)?, n4(at + 42)?);
        let file = String::from_utf8_lossy(zip.get(at + 46..at + 46 + name)?).into_owned();
        at += 46 + name + n2(at + 30)? + n2(at + 32)?;
        // (only what may be the score or say where it is)
        if !(file.ends_with(".xml") || file.ends_with(".musicxml")) { continue }
        let from = local + 30 + n2(local + 26)? + n2(local + 28)?;
        let data = zip.get(from..from + size)?;
        out.push((file, match how { 0 => data.to_vec(), 8 => inflate(data)?, _ => return None }));
    }
    Some(out)
}

/// a MusicXML file's document, taken out of its archive if it's in one (.mxl: its container says which it is)
pub fn document(bytes: &[u8]) -> Result<Node, String> {
    if !bytes.starts_with(b"PK") { return parse(bytes) }
    let all = files(bytes).ok_or("its archive can't be unpacked")?;
    let root = all.iter().find(|f| f.0 == "META-INF/container.xml").and_then(|f| parse(&f.1).ok())
        .and_then(|c| c.at("rootfiles/rootfile")?.attr("full-path").map(String::from));
    let score = root.and_then(|r| all.iter().find(|f| f.0 == r)).or_else(|| all.iter().find(|f| !f.0.starts_with("META-INF/"))).ok_or("no score in its archive")?;
    parse(&score.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_read() {
        let doc = "\u{feff}<?xml version='1.0'?><!DOCTYPE a [<!ENTITY x 'y'>]><!-- <b> --><a k='1 &amp; 2' z = \"&#233;\"><b/> hi &lt;<c><![CDATA[<d>]]></c> &nope;</a>";
        let n = parse(doc.as_bytes()).unwrap();
        assert_eq!((n.name.as_str(), n.attr("k"), n.attr("z"), n.word("c")), ("a", Some("1 & 2"), Some("é"), Some("<d>")));
        assert_eq!(n.text, " hi < &nope;");
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("<a>é</a>".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(parse(&wide).unwrap().text, "é");
        for bad in ["", "<a>", "<a></b>", "<a b></a>", "<a b='></a>", "<!--", "</a>"] { assert!(parse(bad.as_bytes()).is_err(), "{bad}") }
        assert!(parse("<a>".repeat(1000).as_bytes()).is_err());
    }
    #[test]
    fn deflated_data_unpacked() {
        // (zlib's own, raw: fixed codes; one stored block)
        assert_eq!(inflate(&[0x4b, 0x4c, 0x84, 0x01, 0x00]).unwrap(), b"aaaaaaaaaa");
        assert_eq!(inflate(&[0x4b, 0x4c, 0x4a, 0x4e, 0x84, 0x21, 0x00]).unwrap(), b"abcabcabcabc");
        assert_eq!(inflate(&[1, 2, 0, 0xfd, 0xff, b'h', b'i']).unwrap(), b"hi");
        assert_eq!(inflate(&[7]), None);
    }
}
