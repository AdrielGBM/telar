use std::time::Duration;

use super::samples::{Conversation, Said, Sample, Suggestion};
use super::script::{Beat, Ending, Script};

const DRIFT_THOUGHT: &str = "يُقرَّب العرض مع كل حركة، ثم تبدأ الحركة التالية من العرض المقرَّب. بعد أربعين حركة يبلغ الفرق عدة بكسلات. يجب أن يُحسب الحجم من نقطة بداية السحب.";

const DRIFT: &str =
    "ينزاح الإطار لأن كل خطوة من السحب تبدأ من الحجم الذي **قرَّبته** الخطوة السابقة، فيتراكم الفرق.

احسب الحجم من الحجم الذي بدأ به السحب، وقرِّب ما يُرسم فقط:

```rust
fn resize(frame: &mut Frame, drag: &Drag) {
    frame.size = drag.start_size + drag.offset;
}

fn drawn(frame: &Frame) -> Size {
    frame.size.round()
}
```

وهكذا يصفه دليل المحرر [المقابض](https://guide.atlas.example/handles).";

const SHORT_DRIFT: &str = "احتفظ بالقيمة `drag.start_size` وأضف إليها الإزاحة كاملة مع كل حركة، ثم قرِّب مرة واحدة عند رسم الإطار.";

const SHORTCUTS: &str = "هذه أول ما يحتاج إليه المبتدئ:

| الإجراء | المفاتيح |
| --- | --- |
| تجميع | `Ctrl` `G` |
| تكرار | `Ctrl` `D` |
| إخفاء اللوحات | `Ctrl` `\\` |

والبقية في لوحة الاختصارات [المرجع](https://guide.atlas.example/shortcuts).";

const CHECKLIST: &str = "قبل نشر المكتبة:

1. تأكد من أن لكل لون اسمًا.
2. احذف المكوِّنات التي لا يستخدمها أي ملف.
3. اكتب ما تغيَّر، سطرًا لكل تغيير.

أستطيع كتابة مسودة الثالث من السجل إن أردت.";

const NAMES: &str = "سمِّها بحسب **وظيفتها** لا بحسب شكلها:

- `surface`, `surface_raised`
- `ink`, `ink_muted`
- `danger`, `success`

الاسم `gray_200` لن يبقى صحيحًا يوم تضيف المظهر الداكن [تسمية الألوان](https://colors.example/names).";

const TESTS: &str =
    "اختبر ما يراه الشخص: اسحب المقبض مسافة معلومة وتحقق من الحجم الذي تعرضه اللوحة.";

const EXPORT: &str =
    "صدِّر بضعف الحجم ودع الصفحة تصغِّره. يبقى كل ملف أقل من 200 كيلوبايت، وتظهر الحواف حادة.";

const fn whole(beats: &'static [Beat]) -> Script {
    Script {
        beats,
        ending: Ending::Whole,
    }
}

const OTHERS: &[Script] = &[
    whole(&[
        Beat::Wait(Duration::from_millis(600)),
        Beat::Think("المعلومات قليلة، والأنفع أن أسأل عما يحسم الأمر."),
        Beat::Write("يمكنني النظر في ذلك. أخبرني في أي ملف يحدث، أو أرفقه هنا، وسأبدأ منه."),
    ]),
    whole(&[
        Beat::Wait(Duration::from_millis(600)),
        Beat::Write("أرفق الملف الذي يحدث فيه وسأبدأ منه."),
    ]),
];

pub static SAMPLE: Sample = Sample {
    conversations: &[
        Conversation {
            title: "إطارات تنزاح",
            earlier: &[
                Said {
                    words: "ماذا أسمي الألوان في المكتبة؟",
                    answer: whole(&[Beat::Write(NAMES)]),
                },
                Said {
                    words: "والصور المصدَّرة تبدو غير حادة. لماذا؟",
                    answer: whole(&[Beat::Write(EXPORT)]),
                },
            ],
            turns: &[
                Said {
                    words: "تنزاح الإطارات بضعة بكسلات وأنا أغيِّر حجمها. أين أبحث؟",
                    answer: whole(&[
                        Beat::Wait(Duration::from_secs(2)),
                        Beat::Think(DRIFT_THOUGHT),
                        Beat::Write(DRIFT),
                    ]),
                },
                Said {
                    words: "كيف أمنع عودة ذلك؟",
                    answer: whole(&[Beat::Write(TESTS)]),
                },
            ],
        },
        Conversation {
            title: "اختصارات للمبتدئين",
            earlier: &[],
            turns: &[Said {
                words: "ما الاختصارات التي يتعلمها المبتدئ؟",
                answer: whole(&[Beat::Write(SHORTCUTS)]),
            }],
        },
        Conversation {
            title: "نشر المكتبة",
            earlier: &[],
            turns: &[Said {
                words: "ماذا أراجع قبل نشر المكتبة؟",
                answer: whole(&[Beat::Write(CHECKLIST)]),
            }],
        },
    ],
    suggestions: &[
        Suggestion {
            label: "اعرف سبب انزياح الإطارات",
            words: "لماذا تنزاح الإطارات وأنا أغيِّر حجمها؟",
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
            label: "راجع قبل النشر",
            words: "ماذا أراجع قبل نشر المكتبة؟",
            answers: &[whole(&[
                Beat::Wait(Duration::from_millis(800)),
                Beat::Write("قبل نشر المكتبة:\n\n1. تأكد من أن لكل لون اسمًا.\n"),
                Beat::Lose(Duration::from_secs(3)),
                Beat::Write(
                    "2. احذف المكوِّنات التي لا يستخدمها أي ملف.\n3. اكتب ما تغيَّر، سطرًا لكل تغيير.\n",
                ),
            ])],
        },
        Suggestion {
            label: "لخِّص التعليقات",
            words: "لخِّص التعليقات على الملصق.",
            answers: &[
                Script {
                    beats: &[
                        Beat::Wait(Duration::from_millis(800)),
                        Beat::Write("هناك أحد عشر تعليقًا، ومعظمها يطلب الأمرين نفسيهما. الأول هو"),
                    ],
                    ending: Ending::Failed("النموذج مشغول. حاول بعد قليل."),
                },
                whole(&[
                    Beat::Wait(Duration::from_millis(800)),
                    Beat::Write(
                        "هناك أحد عشر تعليقًا، ومعظمها يطلب الأمرين نفسيهما: تاريخ أكبر، ومساحة أوسع حول الشعار.",
                    ),
                ]),
            ],
        },
    ],
    others: OTHERS,
};
