//! General MIDI's instrument for a track, by its name: what the app's own sounds play it with when its MIDI
//! file doesn't say (a program change).

/// the drums, in place of a program
pub const DRUMS: i32 = 128;

/// how a word of the name starts (lower case), and the program (from 0): the first found is taken, so the longer names first
const NAMES: [(&str, i32); 91] = [
    ("drum", DRUMS), ("percussion", DRUMS), ("snare", DRUMS), ("cymbal", DRUMS), ("tambourine", DRUMS), ("triangle", DRUMS), ("cowbell", DRUMS),
    ("bass clarinet", 71), ("bass flute", 73), ("bass trombone", 57), ("bass trumpet", 56), ("bass guitar", 33), ("electric bass", 33), ("e-bass", 33),
    ("fretless", 35), ("synth bass", 38), ("english horn", 69), ("cor anglais", 69), ("french horn", 60), ("basset horn", 71), ("flugelhorn", 56),
    ("electric piano", 4), ("rhodes", 4), ("harpsichord", 6), ("cembalo", 6), ("clavinet", 7), ("celesta", 8), ("celeste", 8), ("glockenspiel", 9),
    ("music box", 10), ("vibraphone", 11), ("marimba", 12), ("xylophone", 13), ("tubular", 14), ("chimes", 14), ("dulcimer", 15), ("harmonium", 20),
    ("organ", 19), ("accordion", 21), ("harmonica", 22), ("electric guitar", 27), ("guitar", 24), ("banjo", 105), ("sitar", 104), ("mandolin", 25),
    ("lute", 24), ("ukulele", 24), ("harp", 46), ("timpani", 47), ("viola da gamba", 42), ("violin", 40), ("viola", 41), ("violoncello", 42), ("cello", 42),
    ("contrabassoon", 70), ("bassoon", 70), ("fagott", 70), ("double bass", 43), ("contrabass", 43), ("pizz", 45), ("tremolo str", 44), ("strings", 48),
    ("string", 48), ("choir", 52), ("chorus", 52), ("soprano sax", 64), ("tenor sax", 66), ("baritone sax", 67), ("bari sax", 67), ("sax", 65),
    ("soprano", 52), ("mezzo", 52), ("tenor", 52), ("baritone", 52), ("voice", 53), ("vocal", 53), ("trumpet", 56), ("cornet", 56), ("trombone", 57),
    ("euphonium", 58), ("tuba", 58), ("brass", 61), ("horn", 60), ("oboe", 68), ("clarinet", 71), ("piccolo", 72), ("recorder", 74), ("pan flute", 75),
    ("flute", 73), ("synth", 81), ("pad", 88),
];
/// ...and those that only count as the whole name, or as its first word
const ALONE: [(&str, i32); 3] = [("bass", 43), ("alto", 52), ("kit", DRUMS)];

pub fn program(name: &str) -> i32 {
    let name = name.to_lowercase();
    let has = |word: &str| name.match_indices(word).any(|(i, _)| !name[..i].ends_with(char::is_alphabetic));
    if let Some(p) = NAMES.iter().find(|n| has(n.0)) { return p.1 }
    let first = name.split(|c: char| !c.is_alphabetic()).find(|w| !w.is_empty()).unwrap_or("");
    ALONE.iter().find(|n| n.0 == first).map_or(0, |n| n.1)       // (a piano)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_its_name() {
        for (name, p) in [("Flute 2", 73), ("Violins I", 40), ("Violas", 41), ("Violoncello", 42), ("Bass Clarinet in Bb", 71), ("Contrabass", 43), ("Bass", 43),
                          ("Horn in F", 60), ("Alto Sax", 65), ("Alto", 52), ("Drum set", DRUMS), ("Piano", 0), ("Channel 1", 0), ("", 0), ("Alto Flute", 73),
                          ("Contrabassoon", 70), ("Harpsichord", 6), ("Harp", 46), ("Lute", 24), ("Baritone Sax", 67)] {
            assert_eq!(program(name), p, "{name}");
        }
    }
}
