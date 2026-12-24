use std::borrow::Cow;
use std::cell::RefCell;
use std::fmt::Debug;
use std::num::{NonZeroU16, NonZeroU32};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use telar_wire_core::{
    MAX_DEPTH, Reader, Shaped, Wire, WireError, Writer, decode, encode, wire_enum, wire_struct,
};
use test_generated::{Just, Strategy, any, collection, law, prop_oneof};

use super::allocated_by;

#[derive(Clone, Debug)]
struct Scalars {
    flag: bool,
    byte: u8,
    short: u16,
    count: u32,
    wide: u64,
    signed: i32,
    size: usize,
    ratio: f32,
    precise: f64,
    letter: char,
    some_short: NonZeroU16,
    some_count: NonZeroU32,
}

wire_struct!(Scalars {
    flag,
    byte,
    short,
    count,
    wide,
    signed,
    size,
    ratio,
    precise,
    letter,
    some_short,
    some_count
});

#[derive(Clone, Debug)]
struct Texts {
    owned: String,
    boxed: Box<str>,
    shared: Arc<str>,
    borrowed: Cow<'static, str>,
    path: PathBuf,
}

wire_struct!(Texts {
    owned,
    boxed,
    shared,
    borrowed,
    path
});

#[derive(Clone, Debug)]
struct Containers {
    maybe: Option<Texts>,
    either: Result<(), String>,
    boxed: Box<u32>,
    shared: Arc<u64>,
    list: Vec<Option<bool>>,
    slice: Arc<[Scalars]>,
    array: [u16; 3],
    none: [u64; 0],
    pair: (u8, String),
    range: Range<usize>,
    lasting: Duration,
}

wire_struct!(Containers {
    maybe,
    either,
    boxed,
    shared,
    list,
    slice,
    array,
    none,
    pair,
    range,
    lasting
});

#[derive(Clone, Debug)]
enum Value {
    Nothing,
    Holding(Box<Value>),
    Listing { values: Vec<Value>, last: u8 },
    Scalars(Scalars),
    Texts(Texts),
    Containers(Containers),
}

const HOLDING: u8 = 1;

wire_enum!(Value {
    Nothing = 0,
    Holding(value: Self) = 1,
    Listing { values: Self, last } = 7,
    Scalars(scalars) = 3,
    Texts(texts) = 200,
    Containers(containers) = 5,
});

fn scalars() -> impl Strategy<Value = Scalars> {
    let whole = (
        any::<bool>(),
        any::<u8>(),
        any::<u16>(),
        any::<u32>(),
        any::<u64>(),
        any::<i32>(),
        any::<usize>(),
    );
    let rest = (
        any::<u32>().prop_map(f32::from_bits),
        any::<u64>().prop_map(f64::from_bits),
        any::<char>(),
        any::<NonZeroU16>(),
        any::<NonZeroU32>(),
    );
    (whole, rest).prop_map(
        |(
            (flag, byte, short, count, wide, signed, size),
            (ratio, precise, letter, some_short, some_count),
        )| Scalars {
            flag,
            byte,
            short,
            count,
            wide,
            signed,
            size,
            ratio,
            precise,
            letter,
            some_short,
            some_count,
        },
    )
}

fn texts() -> impl Strategy<Value = Texts> {
    let text = any::<String>;
    (text(), text(), text(), text(), paths()).prop_map(|(owned, boxed, shared, borrowed, path)| {
        Texts {
            owned,
            boxed: boxed.into(),
            shared: shared.into(),
            borrowed: Cow::Owned(borrowed),
            path,
        }
    })
}

#[cfg(unix)]
fn paths() -> impl Strategy<Value = PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    collection::vec(any::<u8>(), 0..12).prop_map(|bytes| std::ffi::OsString::from_vec(bytes).into())
}

#[cfg(not(unix))]
fn paths() -> impl Strategy<Value = PathBuf> {
    any::<String>().prop_map(PathBuf::from)
}

fn containers() -> impl Strategy<Value = Containers> {
    let held = (
        prop_oneof![Just(None), texts().prop_map(Some)],
        any::<Result<(), String>>(),
        any::<u32>(),
        any::<u64>(),
        collection::vec(any::<Option<bool>>(), 0..200),
        collection::vec(scalars(), 0..4),
    );
    let plain = (
        any::<[u16; 3]>(),
        any::<(u8, String)>(),
        any::<Range<usize>>(),
        (any::<u64>(), 0..1_000_000_000u32),
    );
    (held, plain).prop_map(
        |((maybe, either, boxed, shared, list, slice), (array, pair, range, (secs, nanos)))| {
            Containers {
                maybe,
                either,
                boxed: Box::new(boxed),
                shared: Arc::new(shared),
                list,
                slice: slice.into(),
                array,
                none: [],
                pair,
                range,
                lasting: Duration::new(secs, nanos),
            }
        },
    )
}

fn values() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Nothing),
        scalars().prop_map(Value::Scalars),
        texts().prop_map(Value::Texts),
        containers().prop_map(Value::Containers),
    ];
    leaf.prop_recursive(4, 16, 4, |inner| {
        prop_oneof![
            inner
                .clone()
                .prop_map(|held| Value::Holding(Box::new(held))),
            (collection::vec(inner, 0..4), any::<u8>())
                .prop_map(|(values, last)| Value::Listing { values, last }),
        ]
    })
}

fn reads_back<T: Wire + Debug>(value: &T, cut: usize) {
    let spelled = encode(value);
    let read = decode::<T>(&spelled).expect("a value reads back");
    assert_eq!(format!("{read:?}"), format!("{value:?}"));
    // What `Debug` does not show, as which NaN one is, the bytes do.
    assert_eq!(encode(&read), spelled);

    let cut = cut % spelled.len();
    let short = decode::<T>(&spelled[..cut]).map(|read| format!("{read:?}"));
    assert_eq!(short, Err(WireError::Truncated), "cut at {cut}");

    let long = [&*spelled, &[0]].concat();
    let long = decode::<T>(&long).map(|read| format!("{read:?}"));
    assert_eq!(long, Err(WireError::Trailing(1)));
}

#[derive(Clone, Debug)]
enum Damage {
    Set(usize, u8),
    Cut {
        at: usize,
        bytes: usize,
    },
    Repeat {
        at: usize,
        bytes: usize,
        times: usize,
    },
}

fn damaged() -> impl Strategy<Value = Vec<u8>> {
    let damage = prop_oneof![
        3 => (any::<usize>(), prop_oneof![any::<u8>(), Just(0xff), 0..8u8])
            .prop_map(|(at, byte)| Damage::Set(at, byte)),
        1 => (any::<usize>(), 1..16usize).prop_map(|(at, bytes)| Damage::Cut { at, bytes }),
        1 => (any::<usize>(), 1..16usize, 1..80usize)
            .prop_map(|(at, bytes, times)| Damage::Repeat { at, bytes, times }),
    ];
    let edited = (values(), collection::vec(damage, 1..4)).prop_map(|(value, damages)| {
        let mut bytes = encode(&value);
        for damage in damages {
            if bytes.is_empty() {
                break;
            }
            let len = bytes.len();
            match damage {
                Damage::Set(at, byte) => bytes[at % len] = byte,
                Damage::Cut { at, bytes: cut } => {
                    let at = at % len;
                    bytes.drain(at..len.min(at + cut));
                }
                Damage::Repeat {
                    at,
                    bytes: run,
                    times,
                } => {
                    let at = at % len;
                    let run = bytes[at..len.min(at + run)].repeat(times);
                    bytes.splice(at..at, run);
                }
            }
        }
        bytes
    });
    prop_oneof![
        6 => edited,
        2 => collection::vec(any::<u8>(), 0..120),
        1 => (0..2 * MAX_DEPTH).prop_map(|levels| {
            let mut bytes = vec![HOLDING; levels];
            bytes.push(0);
            bytes
        }),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Reached {
    AValueReadFromDamagedBytes,
    BytesThatEndEarly,
    BytesLeftOver,
    ATagThatNamesNothing,
    ASpellingNothingWrites,
    AValueTooDeep,
}

const EVERY_STATE: [Reached; 6] = [
    Reached::AValueReadFromDamagedBytes,
    Reached::BytesThatEndEarly,
    Reached::BytesLeftOver,
    Reached::ATagThatNamesNothing,
    Reached::ASpellingNothingWrites,
    Reached::AValueTooDeep,
];

type Reaches = Rc<RefCell<Vec<Reached>>>;

/// The most a reader may allocate for each byte it is given: a list's largest element for a byte each, and the smaller lists it grew out of.
const ALLOCATED_A_BYTE: usize = 5 * size_of::<Value>();

fn answers_for<T: Wire>(bytes: &[u8]) -> Reached {
    let (read, allocated) = allocated_by(|| decode::<T>(bytes));
    let most = (bytes.len() + 1) * ALLOCATED_A_BYTE;
    assert!(
        allocated <= most,
        "{allocated} bytes allocated, over {most}"
    );
    match read {
        Ok(value) => {
            assert_eq!(encode(&value), bytes, "a value is spelled in one way only");
            Reached::AValueReadFromDamagedBytes
        }
        Err(WireError::Truncated) => Reached::BytesThatEndEarly,
        Err(WireError::Trailing(_)) => Reached::BytesLeftOver,
        Err(WireError::Tag { .. }) => Reached::ATagThatNamesNothing,
        Err(WireError::Invalid(_)) => Reached::ASpellingNothingWrites,
        Err(WireError::TooDeep) => Reached::AValueTooDeep,
    }
}

#[test]
fn every_value_reads_back_equal_and_cut_anywhere_is_refused() {
    law(512, (values(), any::<usize>()), |(value, cut)| {
        reads_back(&value, cut)
    });
}

#[test]
fn whatever_the_bytes_reading_them_answers_without_a_panic_and_allocates_no_more_than_they_justify()
{
    let reached = Reaches::default();
    law(2048, damaged(), |bytes| {
        reached.borrow_mut().push(answers_for::<Value>(&bytes));
    });
    let reached = reached.borrow();
    let missed: Vec<Reached> = EVERY_STATE
        .into_iter()
        .filter(|state| !reached.contains(state))
        .collect();
    assert_eq!(missed, [], "the inputs never got there");
}

#[derive(Debug)]
struct Forgetful(u16);

impl Shaped for Forgetful {
    const SHAPE: u64 = 0;
}

impl Wire for Forgetful {
    fn put(&self, w: &mut Writer) {
        w.u8(self.0 as u8);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        r.u8().map(|low| Forgetful(low.into()))
    }
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_spelling_that_loses_half_a_number_is_refuted() {
    law(256, any::<u16>(), |value| reads_back(&Forgetful(value), 0));
}

struct Trusting;

impl Shaped for Trusting {
    const SHAPE: u64 = 0;
}

impl Wire for Trusting {
    fn put(&self, w: &mut Writer) {
        w.len(0);
    }
    fn take(r: &mut Reader<'_>) -> Result<Self, WireError> {
        let announced = r.varint()?;
        let room = Vec::<u8>::with_capacity(announced.min(1 << 24) as usize);
        drop(room);
        Err(WireError::Truncated)
    }
}

#[test]
#[should_panic(expected = "does not hold for this input")]
fn a_reader_that_makes_room_for_whatever_is_announced_is_refuted() {
    law(256, damaged(), |bytes| {
        answers_for::<Trusting>(&bytes);
    });
}
