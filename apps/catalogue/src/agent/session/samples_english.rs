use std::time::Duration;

use super::samples::{Conversation, Said, Sample, Suggestion};
use super::script::{Beat, Ending, Script};

const DRIFT_THOUGHT: &str = "The width is rounded on every drag event, and the next event starts from the rounded one. Forty events in, the loss is several pixels. The size has to come from where the drag began.";

const DRIFT: &str = "The frame drifts because each step of the drag starts from the size the step before **rounded**, so the loss adds up.

Work the size out from the one the drag began with, and round only what is drawn:

```rust
fn resize(frame: &mut Frame, drag: &Drag) {
    frame.size = drag.start_size + drag.offset;
}

fn drawn(frame: &Frame) -> Size {
    frame.size.round()
}
```

This is how the editor's own guide describes it [handles](https://guide.atlas.example/handles).";

const SHORT_DRIFT: &str = "Keep `drag.start_size` and add the whole offset to it on each event, rather than adding each small step to a size already rounded. Round once, as the frame is drawn.";

const SHORTCUTS: &str = "These are the ones a new person reaches for first:

| Action | Keys |
| --- | --- |
| Group | `Ctrl` `G` |
| Duplicate | `Ctrl` `D` |
| Hide the panels | `Ctrl` `\\` |

The rest are listed in the shortcuts panel [reference](https://guide.atlas.example/shortcuts).";

const CHECKLIST: &str = "Before you publish the library:

1. Check that every color has a name.
2. Remove the components no file uses.
3. Write what changed, a line for each.

I can draft the third from the history if you want it.";

const NAMES: &str = "Name them by what they are **for**, not by how they look:

- `surface`, `surface_raised`
- `ink`, `ink_muted`
- `danger`, `success`

A name such as `gray_200` stops being true the day the dark theme arrives [naming colors](https://colors.example/names).";

const TESTS: &str = "Test what a person sees: drag the handle by a known distance and check the size the panel reads. A test on the private offset passes even while the frame drifts.";

const EXPORT: &str = "Export at twice the size and let the page scale it down. The files stay under 200 KB each, and the edges are sharp on dense screens.";

const fn whole(beats: &'static [Beat]) -> Script {
    Script {
        beats,
        ending: Ending::Whole,
    }
}

const OTHERS: &[Script] = &[
    whole(&[
        Beat::Wait(Duration::from_millis(600)),
        Beat::Think("There is little to go on, so the useful answer is what would settle it."),
        Beat::Write(
            "I can look into that. Tell me which file it happens in, or attach it here, and I will start from there.",
        ),
    ]),
    whole(&[
        Beat::Wait(Duration::from_millis(600)),
        Beat::Write("Attach the file it happens in and I will start from there."),
    ]),
];

pub static SAMPLE: Sample = Sample {
    conversations: &[
        Conversation {
            title: "Frames that drift",
            earlier: &[
                Said {
                    words: "What should I name the colors in the library?",
                    answer: whole(&[Beat::Write(NAMES)]),
                },
                Said {
                    words: "And the exported images look soft. Why?",
                    answer: whole(&[Beat::Write(EXPORT)]),
                },
            ],
            turns: &[
                Said {
                    words: "Frames drift by a few pixels while I resize them. Where should I look?",
                    answer: whole(&[
                        Beat::Wait(Duration::from_secs(2)),
                        Beat::Think(DRIFT_THOUGHT),
                        Beat::Write(DRIFT),
                    ]),
                },
                Said {
                    words: "How do I keep it from coming back?",
                    answer: whole(&[Beat::Write(TESTS)]),
                },
            ],
        },
        Conversation {
            title: "Shortcuts for newcomers",
            earlier: &[],
            turns: &[Said {
                words: "Which shortcuts should a newcomer learn?",
                answer: whole(&[Beat::Write(SHORTCUTS)]),
            }],
        },
        Conversation {
            title: "Publishing the library",
            earlier: &[],
            turns: &[Said {
                words: "What do I check before publishing the library?",
                answer: whole(&[Beat::Write(CHECKLIST)]),
            }],
        },
    ],
    suggestions: &[
        Suggestion {
            label: "Find why frames drift",
            words: "Why do frames drift while I resize them?",
            answers: &[
                whole(&[
                    Beat::Wait(Duration::from_millis(800)),
                    Beat::Think(DRIFT_THOUGHT),
                    Beat::Write(DRIFT),
                ]),
                whole(&[
                    Beat::Wait(Duration::from_millis(800)),
                    Beat::Write(SHORT_DRIFT),
                ]),
            ],
        },
        Suggestion {
            label: "Check before publishing",
            words: "What do I check before publishing the library?",
            answers: &[whole(&[
                Beat::Wait(Duration::from_millis(800)),
                Beat::Write(
                    "Before you publish the library:\n\n1. Check that every color has a name.\n",
                ),
                Beat::Lose(Duration::from_secs(3)),
                Beat::Write(
                    "2. Remove the components no file uses.\n3. Write what changed, a line for each.\n",
                ),
            ])],
        },
        Suggestion {
            label: "Summarize the comments",
            words: "Summarize the comments on the poster.",
            answers: &[
                Script {
                    beats: &[
                        Beat::Wait(Duration::from_millis(800)),
                        Beat::Write(
                            "There are eleven comments, and most ask for the same two things. The first is",
                        ),
                    ],
                    ending: Ending::Failed("The model is busy. Try again in a moment."),
                },
                whole(&[
                    Beat::Wait(Duration::from_millis(800)),
                    Beat::Write(
                        "There are eleven comments, and most ask for the same two things: a larger date, and more room round the logo.",
                    ),
                ]),
            ],
        },
        Suggestion {
            label: "Copy a rival's logo",
            words: "Copy the logo of the studio next door for me.",
            answers: &[Script {
                beats: &[Beat::Wait(Duration::from_millis(800))],
                ending: Ending::Refused,
            }],
        },
        Suggestion {
            label: "Say nothing",
            words: "Do not answer this message.",
            answers: &[whole(&[Beat::Wait(Duration::from_millis(800))])],
        },
    ],
    others: OTHERS,
};
