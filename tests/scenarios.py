"""Test scores for the offline renderer. Times in ticks (960 per quarter note)."""
Q = 960
E, S, H, W = Q // 2, Q // 4, 2 * Q, 4 * Q


def bars(*sigs):
    out, t = [], 0
    for num, den in sigs:
        ln = num * 4 * Q // den
        out.append({"start": t, "len": ln, "num": num, "den": den})
        t += ln
    return out


def seq(start, items):
    """items: (pitch or list of pitches or None for rest, duration)"""
    notes, t = [], start
    for pitches, dur in items:
        if pitches is not None:
            for p in (pitches if isinstance(pitches, list) else [pitches]):
                notes.append({"s": t, "e": t + dur, "p": p})
        t += dur
    return notes


SCENARIOS = {}

# 1. single treble staff: beams, dotted values, accidentals, ties over the barline, rests
SCENARIOS["basics"] = {
    "title": "basics: beams, dots, accidentals, ties, rests (C major, 4/4)",
    "measures": bars((4, 4), (4, 4), (4, 4), (4, 4)),
    "staves": [{"name": "Flute", "key": 0, "notes": seq(0, [
        (67, E), (69, E), (71, S), (72, S), (74, E), ([72, 76], H + Q),
        (None, Q), (66, E), (66, E), (65, Q),
        (72, Q + E), (74, E), (76, S), (77, S), (79, S), (81, S), (None, Q),
        (84, E + S), (83, S), (None, E), (79, E), (77, H),
    ])}],
}

# 2. keys, clefs and a grand staff
SCENARIOS["clefs_keys"] = {
    "title": "clefs & keys: D major (treble, alto, bass), Eb major piano grand staff",
    "measures": bars((4, 4), (4, 4), (3, 4)),
    "staves": [
        {"name": "Violins", "key": 2, "notes": seq(0, [(74, Q), (73, Q), (71, Q), (69, Q), (78, H), (79, H), (81, Q + H)])},
        {"name": "Violas", "key": 2, "notes": seq(0, [(62, H), (61, H), (57, Q), (59, Q), (60, H), (62, Q + H)])},
        {"name": "Cellos", "key": 2, "notes": seq(0, [(38, W), (43, H), (45, H), (50, Q + H)])},
        {"name": "Piano", "key": -3, "notes": seq(0, [([63, 67, 70], Q), ([65, 68, 72], Q), ([67, 70, 75], H),
                                                     ([68, 72, 75], H), ([67, 70, 74, 75], H), ([63, 67, 70], Q + H)])
                                         + seq(0, [(39, H), (43, H), (44, H), (46, H), (39, Q + H)])},
    ],
}

# 3. meter changes, 6/8 and 3/4, chords with seconds and accidentals, ledger lines
SCENARIOS["meters_chords"] = {
    "title": "meters & chords: 4/4 -> 3/4 -> 6/8, seconds, chord accidentals, ledger lines",
    "measures": bars((4, 4), (3, 4), (6, 8), (6, 8)),
    "staves": [
        {"name": "Clarinet", "key": 0, "notes": seq(0, [
            ([60, 62, 64], Q), ([65, 67], Q), ([61, 66, 70], H),
            (84, E), (86, E), (88, Q), ([55, 57], Q),
            (64, E), (65, E), (67, E), (69, Q + E),
            (72, Q), (71, E), (69, E), (67, E), (65, E),
        ])},
        {"name": "Bassoon", "key": 0, "notes": seq(0, [
            (36, H), (31, H), (40, Q + Q + Q), (43, Q + E), (41, Q + E), (40, Q + E), (None, Q + E),
        ])},
    ],
}


def cc(*events):
    """events: (tick, value[, shape]) -> CC event list"""
    return [{"t": e[0], "v": e[1], "shape": e[2] if len(e) > 2 else 0} for e in events]


# 4. notation from Sample CCs: slurs (CC19), dynamics + hairpins (CC11), articulations
#    (CC15/24/25), technique text (CC18/16/20)
SCENARIOS["np_ccs"] = {
    "title": "Sample CCs: CC19 slurs, CC11 dynamics/hairpins, CC15/24/25 articulations, CC18/16/20 text",
    "measures": bars((4, 4), (4, 4), (4, 4), (4, 4)),
    "staves": [
        {"name": "Violins I", "key": 0, "dyn_cc": 11, "notes": seq(0, [
            (67, E), (69, E), (71, E), (72, E), (74, Q), (72, Q),
            (71, Q), (69, Q), (67, Q), (None, Q),
            (72, Q), (72, Q), (74, Q), (76, Q),
            (77, H), (76, H)]),
         "cc": {
             19: cc((0, 1), (2 * Q - 1, 0), (8 * Q, 1), (10 * Q - 1, 0)),
             11: cc((0, 49), (4 * Q, 49, 1), (7 * Q, 96), (8 * Q, 96), (12 * Q, 112), (12 * Q + 1, 112, 1), (16 * Q - 1, 33)),
             15: cc((8 * Q, 3), (10 * Q - 1, 0)),
             25: cc((10 * Q, 8), (11 * Q - 1, 0)),
             24: cc((11 * Q, 1), (12 * Q - 1, 0)),
             18: cc((4 * Q, 12), (8 * Q, 0)),
             20: cc((12 * Q, 6)),
         }},
        {"name": "Cellos", "key": 0, "dyn_cc": 11, "notes": seq(0, [
            (48, Q), (50, Q), (52, Q), (53, Q), (55, W), (48, E), (50, E), (52, E), (53, E), (55, H), (43, W)]),
         "cc": {
             19: cc((0, 127), (4 * Q - 1, 0)),
             11: cc((0, 64), (4 * Q, 80)),
             25: cc((12 * Q, 9)),
         }},
    ],
}

# 5. tempo marks (above the top staff and its measure numbers) and a meter change
SCENARIOS["tempo"] = {
    "title": "tempo marks: q = 96 at the start, q = 132 at bar 3, q = 72.5 at bar 4 beat 3; 3/4 at bar 4",
    "measures": bars((4, 4), (4, 4), (4, 4), (3, 4)),
    "layout_opts": {"tempos": [{"tick": 0, "qpm": 96}, {"tick": 8 * Q, "qpm": 132}, {"tick": 12 * Q + 2 * Q, "qpm": 72.5}]},
    "staves": [
        {"name": "Violins I", "key": 0, "notes": seq(0, [(76, Q), (77, Q), (79, H), (81, E), (79, E), (77, E), (76, E), (74, H),
                                                          (72, W), (74, Q), (76, Q), (77, Q)])},
        {"name": "Cellos", "key": 0, "notes": seq(0, [(48, W), (43, W), (48, W), (41, H + Q)])},
    ],
}

# 6. every note value: flags up and down, rests, dotted values, 32nd and 64th beams
T32, T64 = Q // 8, Q // 16
SCENARIOS["values"] = {
    "title": "values: whole .. 64th (flags up/down), rests, dots, 32nd/64th beams",
    "measures": bars((4, 4), (4, 4), (4, 4), (4, 4)),
    "staves": [{"name": "Flute", "key": 0, "notes": seq(0, [
        (72, W),
        (72, H), (72, Q), (72, E), (72, S),  (72, T32), (72, T64), (72, T64),
        (72, T32), (None, T32), (None, S), (None, E), (67, T64), (None, T64), (None, T32), (None, S), (None, E),
        (84, T32), (None, T32), (None, S), (None, E), (86, T64), (None, T64), (None, T32), (None, S), (None, E),
        (79, Q), (79, T32), (81, T32), (83, T32), (84, T32), (86, T64), (84, T64), (83, T64), (81, T64), (79, T64), (77, T64), (76, T64), (74, T64),
        (84, E + S), (83, T32), (81, T32), (65, H),
    ])}],
}

# 7. courtesy accidentals: after an accidental in the previous bar, and after an altered note tied into the bar
SCENARIOS["courtesy"] = {
    "title": "courtesy accidentals: F#|(n)F, Bb|(n)B, F# tied over the barline then (n)F (C major); G major Fn|(#)F",
    "measures": bars((4, 4), (4, 4), (4, 4), (4, 4)),
    "staves": [
        {"name": "Flute", "key": 0, "notes": seq(0, [
            (66, Q), (67, Q), (70, Q), (72, Q),          # bar 1: F#, G, Bb, C
            (65, Q), (71, Q), (65, Q), (None, Q),        # bar 2: F (courtesy natural), B (courtesy natural), F (none)
            (69, H), (66, H + Q),                        # bar 3: A, F# tied into bar 4
            (65, Q), (None, H),                          # bar 4: F (courtesy natural after the tie)
        ])},
        {"name": "Violin", "key": 1, "notes": seq(0, [
            (65, W), (66, Q), (67, Q), (69, H), (66, W), (66, W),     # G major: F natural, then F# (courtesy sharp)
        ])},
    ],
}

# 8. key changes: D major -> Bb major at bar 3 (naturals cancel F# C#), -> C major at bar 4
SCENARIOS["keys"] = {
    "title": "key changes: D major, Bb major from bar 3, C major from bar 4 (double barlines, cancelling naturals)",
    "measures": bars((4, 4), (4, 4), (4, 4), (4, 4)),
    "opts": {"keys": [{"bar": 0, "fifths": 2}, {"bar": 2, "fifths": -2}, {"bar": 3, "fifths": 0}]},
    "staves": [
        {"name": "Violin", "notes": seq(0, [(74, Q), (66, Q), (73, Q), (74, Q), (76, H), (78, H),
                                             (70, Q), (74, Q), (75, Q), (77, Q), (72, H), (71, H)])},
        {"name": "Cello", "notes": seq(0, [(50, W), (45, W), (46, W), (48, W)])},
    ],
}

# 9. tuplets: triplet 8ths (beamed), a triplet with a rest (bracket), quarter-note triplets, sextuplet 16ths
T3, Q3 = Q // 3, 2 * Q // 3
SCENARIOS["tuplets"] = {
    "title": "tuplets: triplet 8ths, a triplet with a rest (bracket), quarter-note triplets, a sextuplet",
    "measures": bars((4, 4), (4, 4)),
    "staves": [{"name": "Flute", "key": 0, "notes": seq(0, [
        (72, T3), (74, T3), (76, T3), (77, T3), (None, T3), (79, T3), (81, Q3), (79, Q3), (77, Q3),
        (76, Q // 6), (77, Q // 6), (79, Q // 6), (81, Q // 6), (83, Q // 6), (84, Q // 6), (72, Q), (67, H),
    ])}],
}

# 10. compound meters: 3/8, 6/8, 9/8, 12/8 (beats of a dotted quarter), with rests and ties
SCENARIOS["compound"] = {
    "title": "compound meters: 3/8, 6/8, 9/8, 12/8",
    "measures": bars((3, 8), (3, 8), (6, 8), (6, 8), (9, 8), (12, 8)),
    "layout_opts": {"tempos": [{"tick": 0, "qpm": 120}]},
    "staves": [{"name": "Flute", "key": 0, "notes": seq(0, [
        (72, E), (74, E), (76, E),                       # 3/8: three 8ths
        (77, Q), (79, E),                                # 3/8: q e
        (81, E), (79, E), (77, E), (76, Q + E),          # 6/8: e e e | q.
        (74, Q), (None, E), (72, E), (74, E), (76, E),   # 6/8: q, rest, e e e
        (77, Q + E), (79, S), (81, S), (83, S), (84, S), (None, E), (72, Q + E),   # 9/8
        (84, Q + E), (83, E), (81, E), (79, E), (77, H + Q),                       # 12/8
    ])}],
}

# 11. double sharps / flats: G# minor (F## leading note) and notes respelled by the user
def spelled(start, items):
    out = seq(start, [(p, d) for p, d, _ in items])
    for n, (_, _, st) in zip(out, items):
        if st is not None:
            n["spell"] = st
    return out
SCENARIOS["doubles"] = {
    "title": "double sharps / flats: G# minor scale (F## leading note); D respelled as C## and Ebb, Bbb, Gx",
    "measures": bars((4, 4), (4, 4), (4, 4)),
    "staves": [
        {"name": "Violin", "key": 5, "minor": True, "notes": seq(0, [
            (68, E), (70, E), (71, E), (73, E), (75, E), (76, E), (79, E), (80, E), (79, Q), (80, Q), (75, H)])},
        {"name": "Flute", "key": 0, "notes": spelled(2 * W, [(74, Q, 0), (74, Q, 2), (69, Q, 6), (69, Q, 4)])},
    ],
}
