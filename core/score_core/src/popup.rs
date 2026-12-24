//! A popup menu as REAPER's gfx.showmenu takes it, read into a tree, for a native menu that answers
//! as gfx.showmenu does (the score view's ScoreView_ShowMenu, HOSTS.md phase 5 step 1).
//!
//! The text: items separated by `|`. An empty item is a separator. An item's leading characters
//! say more: `#` grayed, `!` checked, `<` the last item of the submenu it's in. An item starting
//! with `>` opens a submenu (the rest is its label), and the items after it go in that submenu up to
//! and including one with `<`. A tab in a label puts the text after it on the right (a shortcut).
//! The items are numbered from 1 in the order they come, counting only the ones that can be picked:
//! separators and submenu headers have no number. gfx.showmenu answers an item's number, 0 for none.
//! (As the test mock's MOCK.menu_index reads it: a `<` outside any submenu does nothing, and a `>`
//! counts only as the first character.)

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// a choice: its label (with its tab and shortcut, if any), its number (from 1)
    Item { label: String, number: u32, grayed: bool, checked: bool },
    Separator,
    Submenu { label: String, entries: Vec<Entry> },
}

/// The menu `text` as its entries, numbered as gfx.showmenu numbers them.
pub fn parse(text: &str) -> Vec<Entry> {
    let mut fields: Vec<&str> = text.split('|').collect();
    if fields.last() == Some(&"") {
        fields.pop();                             // ("a|b|": no separator after b; "" no menu)
    }
    // the menus being filled: the top one, then each submenu opened and not closed yet
    let mut stack: Vec<(String, Vec<Entry>)> = vec![(String::new(), Vec::new())];
    let mut number = 0;
    for field in fields {
        if field.is_empty() {
            stack.last_mut().unwrap().1.push(Entry::Separator);
        } else if let Some(label) = field.strip_prefix('>') {
            stack.push((label.to_string(), Vec::new()));
        } else {
            let flags = field.len() - field.trim_start_matches(['#', '!', '<']).len();
            let (f, label) = field.split_at(flags);
            number += 1;
            stack.last_mut().unwrap().1.push(Entry::Item {
                label: label.to_string(),
                number,
                grayed: f.contains('#'),
                checked: f.contains('!'),
            });
            if f.contains('<') && stack.len() > 1 {
                close(&mut stack);
            }
        }
    }
    while stack.len() > 1 {
        close(&mut stack);                        // (a submenu never closed: its items still count)
    }
    stack.pop().unwrap().1
}

fn close(stack: &mut Vec<(String, Vec<Entry>)>) {
    let (label, entries) = stack.pop().unwrap();
    stack.last_mut().unwrap().1.push(Entry::Submenu { label, entries });
}

/// How many items can be picked (the highest number).
pub fn count(entries: &[Entry]) -> u32 {
    entries
        .iter()
        .map(|e| match e {
            Entry::Item { .. } => 1,
            Entry::Separator => 0,
            Entry::Submenu { entries, .. } => count(entries),
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(label: &str, number: u32) -> Entry {
        Entry::Item { label: label.into(), number, grayed: false, checked: false }
    }

    #[test]
    fn the_slur_menu() {
        // (Score Editor.lua's slur_menu: a slur at its own shape, so its reset grayed)
        let m = parse("#Reset shape|Delete slur||Hide\tCtrl+Shift+H");
        assert_eq!(m, vec![
            Entry::Item { label: "Reset shape".into(), number: 1, grayed: true, checked: false },
            item("Delete slur", 2),
            Entry::Separator,
            item("Hide\tCtrl+Shift+H", 3),
        ]);
    }

    #[test]
    fn submenus_and_their_numbers() {
        // REAPER's own example from gfx.showmenu's help, numbered as it answers
        let m = parse("first item, followed by separator||!second item, checked|>third item which spawns a submenu|#first item in submenu, grayed out|<second and last item in submenu|fourth item in top menu");
        assert_eq!(m, vec![
            item("first item, followed by separator", 1),
            Entry::Separator,
            Entry::Item { label: "second item, checked".into(), number: 2, grayed: false, checked: true },
            Entry::Submenu { label: "third item which spawns a submenu".into(), entries: vec![
                Entry::Item { label: "first item in submenu, grayed out".into(), number: 3, grayed: true, checked: false },
                item("second and last item in submenu", 4),
            ]},
            item("fourth item in top menu", 5),
        ]);
        assert_eq!(count(&m), 5);
    }

    #[test]
    fn nested_submenus_close_one_at_a_time() {
        // (the editor's popup(): a submenu's last item gets the `<`, a header none)
        let m = parse(">A|a1|>B|<b1|<a2|top");
        assert_eq!(m, vec![
            Entry::Submenu { label: "A".into(), entries: vec![
                item("a1", 1),
                Entry::Submenu { label: "B".into(), entries: vec![item("b1", 2)] },
                item("a2", 3),
            ]},
            item("top", 4),
        ]);
    }

    #[test]
    fn flags_together_and_odd_ends() {
        let m = parse("#!<x|!#y");
        assert_eq!(m, vec![
            Entry::Item { label: "x".into(), number: 1, grayed: true, checked: true },   // (`<` at the top: nothing)
            Entry::Item { label: "y".into(), number: 2, grayed: true, checked: true },
        ]);
        assert_eq!(parse(""), vec![]);
        assert_eq!(parse("a|"), vec![item("a", 1)]);
        assert_eq!(parse("a||"), vec![item("a", 1), Entry::Separator]);
        assert_eq!(parse("|a"), vec![Entry::Separator, item("a", 1)]);
        // a submenu never closed holds the rest
        assert_eq!(parse(">S|a|b"), vec![Entry::Submenu { label: "S".into(), entries: vec![item("a", 1), item("b", 2)] }]);
        // a label that is only flags: an item with no text
        assert_eq!(parse("#"), vec![Entry::Item { label: "".into(), number: 1, grayed: true, checked: false }]);
    }

    /// the number of the item at `path` (submenus' labels, then the item's, its shortcut left out)
    fn number_at(entries: &[Entry], path: &[&str]) -> Option<u32> {
        for e in entries {
            match e {
                Entry::Item { label, number, .. } if path.len() == 1 && label.split('\t').next() == Some(path[0]) => {
                    return Some(*number)
                }
                Entry::Submenu { label, entries } if path.len() > 1 && label == path[0] => return number_at(entries, &path[1..]),
                _ => {}
            }
        }
        None
    }

    #[test]
    fn the_note_menu_numbered_as_the_editor_counts_it() {
        // (the editor's note menu, from a test session; the numbers MOCK.menu_index gives, which the
        // Lua acts on: tests/test_native_menus.py picks Articulation > Staccato from it)
        let m = parse(">Alterations|Sharp|Flat|Double sharp|Double flat|<Natural|>Note value|Whole|Half|Quarter|\
                       Eighth|Sixteenth|Thirty-second|Sixty-fourth|Dotted|<Double dotted|>Articulation|Staccato|\
                       Staccatissimo|Tenuto|Accent|Marcato|Clear articulations|<Flip to the other side\tX on one|\
                       >Technique|pizz.|arco / ord.|col legno|harmonics|sul tasto|sul ponticello|snap pizz.|\
                       flutter-tongue|let ring|<let ring off (ord.)|>Custom marking|<Add custom marking...|\
                       >Written marking|Fingering...|Chord symbol...|Rehearsal mark...|Breath mark|<Caesura|>Mute|\
                       con sord. / stopped|straight mute|cup mute|bucket mute|harmon mute|plunger|\
                       <open / senza sord.|>Vibrato|vib.|senza vib.|molto vib.|<ord.|>Dynamic|ppp|pp|p|mp|mf|f|ff|\
                       fff|fp|<sfz|Slur / remove slur\tS|Pedal / remove pedal\tP|Crescendo\tH|Diminuendo\tShift+H|\
                       cresc. (text)|decresc. (text)|Tie to the next note\tEnter|Respell (enharmonic)|Delete\tDel|\
                       >Clef from here|Treble|Bass|Alto|<Tenor|>8va / 8vb|8va (written an octave lower)|\
                       8vb (written an octave higher)|<None (remove the line)|>Lyrics|Type lyrics from here\tCtrl+L|\
                       <Remove the selected notes' lyrics|>Tremolo|1 stroke (8ths)|2 strokes (16ths)|\
                       3 strokes (unmeasured)|<None|>Tempo|rit. (gradually slower)...|accel. (gradually faster)...|\
                       a tempo|Fermata (held 1.5 times as long)|Fermata (held twice as long)|\
                       Fermata (held 3 times as long)|rubato (text)|\
                       Record rubato (play these bars on your keyboard)|\
                       <Rubato from a recorded take (its item selected in REAPER)|>Playback|\
                       Pull from MIDI (the selected notes as they play)|\
                       <Push to MIDI (the selected notes as written)|>Ornament|Trill|\
                       Trill with a line (over the selected notes)|Mordent (upper)|Mordent (lower)|Turn|Arpeggio|\
                       Glissando to the next note|<None|>Voice|Voice 1\tCtrl+Alt+1|<Voice 2\tCtrl+Alt+2|>Stem|Up|\
                       Down|Flip\tX|<Automatic|>Beam|Break the beam before this note|\
                       Join the beam to the note before|The selected notes under one beam|\
                       Over the rests among the selected notes|No beam (flags)|<Automatic");
        assert_eq!(number_at(&m, &["Articulation", "Staccato"]), Some(15));
        assert_eq!(number_at(&m, &["Custom marking", "Add custom marking..."]), Some(32));
        assert_eq!(number_at(&m, &["Slur / remove slur"]), Some(59));         // (the top-level items: 59 to 67)
        assert_eq!(number_at(&m, &["Delete"]), Some(67));
        assert_eq!(number_at(&m, &["Voice", "Voice 2"]), Some(101));
        assert_eq!(number_at(&m, &["Beam", "Automatic"]), Some(111));
        assert_eq!(count(&m), 111);
        // every submenu one level down, closed where its `<` is: the items after it at the top
        assert!(m.iter().all(|e| match e {
            Entry::Submenu { entries, .. } => entries.iter().all(|c| !matches!(c, Entry::Submenu { .. })),
            _ => true,
        }));
    }
}
