mod case_folding;

use std::{error, fmt};

use case_folding::CaseFoldingAC;
use daachorse::MatchKind as RawMatchKind;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
  BuildAutomaton(String),
  BuildOverlappingAutomaton(String),
  InvalidPreparedAutomaton(String),
  InvalidUtf8Span,
  PatternIndexDoesNotFit,
  PatternCountDoesNotFit,
  MissingReplacement { pattern: u32 },
  ReplacementCountMismatch { expected: u32, actual: usize },
}

const EMPTY_PATTERN_PREFIX: &str = "ERR_EMPTY_PATTERN: pattern at index ";
const EMPTY_PATTERN_SUFFIX: &str = " must not be empty";

impl Error {
  /// Reject an empty pattern without adding a public enum variant.
  #[must_use]
  pub fn empty_pattern(index: u32) -> Self {
    Self::BuildAutomaton(format!(
      "{EMPTY_PATTERN_PREFIX}{index}{EMPTY_PATTERN_SUFFIX}"
    ))
  }

  /// Return the original input index for a canonical empty-pattern rejection.
  #[must_use]
  pub fn empty_pattern_index(&self) -> Option<u32> {
    let Self::BuildAutomaton(reason) = self else {
      return None;
    };
    let digits = reason
      .strip_prefix(EMPTY_PATTERN_PREFIX)?
      .strip_suffix(EMPTY_PATTERN_SUFFIX)?;
    if !digits.bytes().all(|byte| byte.is_ascii_digit())
      || (digits.len() > 1 && digits.starts_with('0'))
    {
      return None;
    }
    digits.parse().ok()
  }
}

impl fmt::Display for Error {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::BuildAutomaton(reason) => {
        if self.empty_pattern_index().is_some() {
          return f.write_str(reason);
        }
        write!(f, "Failed to build automaton: {reason}")
      }
      Self::BuildOverlappingAutomaton(reason) => {
        write!(f, "Failed to build overlapping automaton: {reason}")
      }
      Self::InvalidPreparedAutomaton(reason) => {
        write!(f, "Invalid prepared automaton: {reason}")
      }
      Self::InvalidUtf8Span => {
        f.write_str("Search produced an invalid UTF-8 span")
      }
      Self::PatternIndexDoesNotFit => {
        f.write_str("Pattern index does not fit usize")
      }
      Self::PatternCountDoesNotFit => {
        f.write_str("Pattern count does not fit this platform")
      }
      Self::MissingReplacement { pattern } => {
        write!(f, "Missing replacement for pattern {pattern}")
      }
      Self::ReplacementCountMismatch { expected, actual } => {
        write!(f, "Expected {expected} replacements, got {actual}")
      }
    }
  }
}

impl error::Error for Error {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchKind {
  LeftmostFirst,
  LeftmostLongest,
}

#[expect(
  clippy::struct_excessive_bools,
  reason = "each public option is an independent switch"
)]
#[derive(bon::Builder, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
  #[builder(default = MatchKind::LeftmostFirst)]
  pub match_kind: MatchKind,
  #[builder(default)]
  pub case_insensitive: bool,
  #[builder(default)]
  pub dfa: bool,
  #[builder(default)]
  pub whole_words: bool,
  #[builder(default = true)]
  pub unicode_boundaries: bool,
}

impl Default for Options {
  fn default() -> Self {
    Self::builder().build()
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
  pub pattern: u32,
  pub start: u32,
  pub end: u32,
}

#[derive(Clone, Copy)]
struct ByteMatchCandidate {
  pattern: u32,
  start: usize,
  end: usize,
}

#[derive(Clone, Copy)]
enum BoundaryMode {
  Unicode,
  Ascii,
}

const MATCH_FIELDS: usize = 3;
const PREPARED_MAGIC: &[u8; 8] = b"STLAHO\0\0";
/// Version 2 appends the repeated-pattern table after the automata.
const PREPARED_VERSION: u32 = 2;
const PREPARED_HEADER_LEN: usize = 28;
const PREPARED_FLAG_CASE_INSENSITIVE: u8 = 1;
const PREPARED_FLAG_WHOLE_WORDS: u8 = 2;
const PREPARED_FLAG_ASCII_BOUNDARIES: u8 = 4;
const PREPARED_KNOWN_FLAGS: u8 = PREPARED_FLAG_CASE_INSENSITIVE
  | PREPARED_FLAG_WHOLE_WORDS
  | PREPARED_FLAG_ASCII_BOUNDARIES;
const RAW_MATCH_STANDARD: u8 = 0;
const RAW_MATCH_LEFTMOST_LONGEST: u8 = 1;
const RAW_MATCH_LEFTMOST_FIRST: u8 = 2;

fn u32_from_usize(value: usize) -> u32 {
  u32::try_from(value).unwrap_or(u32::MAX)
}

fn usize_from_u32(value: u32) -> Option<usize> {
  usize::try_from(value).ok()
}

const fn packed_capacity(match_count: usize) -> usize {
  match_count.saturating_mul(MATCH_FIELDS)
}

const fn double_capacity(item_count: usize) -> usize {
  item_count.saturating_mul(2)
}

fn str_span(text: &str, start: usize, end: usize) -> Result<&str> {
  text.get(start..end).ok_or(Error::InvalidUtf8Span)
}

fn invalid_prepared(reason: &str) -> Error {
  Error::InvalidPreparedAutomaton(reason.to_owned())
}

fn read_u32_le(bytes: &[u8], cursor: &mut usize, field: &str) -> Result<u32> {
  let end = cursor
    .checked_add(4)
    .ok_or_else(|| invalid_prepared("offset overflow"))?;
  let Some(value) = bytes.get(*cursor..end) else {
    return Err(invalid_prepared(field));
  };
  let array: [u8; 4] = value.try_into().map_err(|_| invalid_prepared(field))?;
  *cursor = end;
  Ok(u32::from_le_bytes(array))
}

fn read_u8(bytes: &[u8], cursor: &mut usize, field: &str) -> Result<u8> {
  let Some(value) = bytes.get(*cursor).copied() else {
    return Err(invalid_prepared(field));
  };
  *cursor = cursor.saturating_add(1);
  Ok(value)
}

/// Reads the repeated-pattern table: a count, then `(first, repeat)` index
/// pairs, each below the prepared pattern count.
fn read_duplicates(
  bytes: &[u8],
  cursor: &mut usize,
  pattern_count: u32,
) -> Result<case_folding::PatternDuplicates> {
  let count = read_u32_le(bytes, cursor, "missing duplicate count")?;
  if count >= pattern_count.max(1) {
    return Err(invalid_prepared("duplicate count exceeds pattern count"));
  }
  // The pattern count is read from the same untrusted bytes: bound the
  // reservation by the pairs actually present.
  let remaining = bytes.len().saturating_sub(*cursor);
  let Some(count_len) = usize_from_u32(count) else {
    return Err(invalid_prepared("duplicate count does not fit"));
  };
  if count_len
    .checked_mul(8)
    .is_none_or(|needed| needed > remaining)
  {
    return Err(invalid_prepared("missing duplicate pairs"));
  }
  let mut pairs = Vec::with_capacity(count_len);
  for _ in 0..count {
    let first = read_u32_le(bytes, cursor, "missing duplicate first index")?;
    let repeat = read_u32_le(bytes, cursor, "missing duplicate index")?;
    if repeat >= pattern_count {
      return Err(invalid_prepared("duplicate index exceeds pattern count"));
    }
    pairs.push((first, repeat));
  }
  case_folding::PatternDuplicates::from_pairs(pairs)
}

fn skip_reserved(bytes: &[u8], cursor: &mut usize) -> Result<()> {
  let end = cursor
    .checked_add(2)
    .ok_or_else(|| invalid_prepared("offset overflow"))?;
  let Some(reserved) = bytes.get(*cursor..end) else {
    return Err(invalid_prepared("missing reserved bytes"));
  };
  if reserved.iter().any(|byte| *byte != 0) {
    return Err(invalid_prepared("reserved bytes must be zero"));
  }
  *cursor = end;
  Ok(())
}

fn read_bytes<'a>(
  bytes: &'a [u8],
  cursor: &mut usize,
  len: usize,
  field: &str,
) -> Result<&'a [u8]> {
  let end = cursor
    .checked_add(len)
    .ok_or_else(|| invalid_prepared("offset overflow"))?;
  let Some(value) = bytes.get(*cursor..end) else {
    return Err(invalid_prepared(field));
  };
  *cursor = end;
  Ok(value)
}

fn write_u32_le(bytes: &mut Vec<u8>, value: u32) {
  bytes.extend_from_slice(&value.to_le_bytes());
}

const fn raw_match_kind_byte(match_kind: RawMatchKind) -> u8 {
  match match_kind {
    RawMatchKind::Standard => RAW_MATCH_STANDARD,
    RawMatchKind::LeftmostLongest => RAW_MATCH_LEFTMOST_LONGEST,
    RawMatchKind::LeftmostFirst => RAW_MATCH_LEFTMOST_FIRST,
  }
}

fn raw_match_kind_from_byte(value: u8) -> Result<RawMatchKind> {
  match value {
    RAW_MATCH_STANDARD => Ok(RawMatchKind::Standard),
    RAW_MATCH_LEFTMOST_LONGEST => Ok(RawMatchKind::LeftmostLongest),
    RAW_MATCH_LEFTMOST_FIRST => Ok(RawMatchKind::LeftmostFirst),
    _ => Err(invalid_prepared("unknown match kind")),
  }
}

const fn prepared_flags(
  case_insensitive: bool,
  whole_words: bool,
  boundary_mode: BoundaryMode,
) -> u8 {
  let mut flags = 0u8;
  if case_insensitive {
    flags |= PREPARED_FLAG_CASE_INSENSITIVE;
  }
  if whole_words {
    flags |= PREPARED_FLAG_WHOLE_WORDS;
  }
  if matches!(boundary_mode, BoundaryMode::Ascii) {
    flags |= PREPARED_FLAG_ASCII_BOUNDARIES;
  }
  flags
}

fn replacement_for(replacements: &[String], pattern: u32) -> Result<&str> {
  let Some(index) = usize_from_u32(pattern) else {
    return Err(Error::PatternIndexDoesNotFit);
  };

  replacements
    .get(index)
    .map(String::as_str)
    .ok_or(Error::MissingReplacement { pattern })
}

const fn char_utf16_len(ch: char) -> u32 {
  if ch.len_utf16() == 1 { 1 } else { 2 }
}

fn is_cjk(ch: char) -> bool {
  matches!(u32::from(ch),
    0x3040..=0x309F
    | 0x30A0..=0x30FF
    | 0x3400..=0x4DBF
    | 0x4E00..=0x9FFF
    | 0xAC00..=0xD7AF
    | 0xF900..=0xFAFF
    | 0x20000..=0x2FA1F
    | 0x30000..=0x323AF
  )
}

const fn is_ascii_word_byte(byte: u8) -> bool {
  matches!(byte, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_')
}

fn is_word_char_at(
  haystack: &str,
  byte_pos: usize,
  boundary_mode: BoundaryMode,
) -> bool {
  match boundary_mode {
    BoundaryMode::Ascii => haystack
      .as_bytes()
      .get(byte_pos)
      .is_some_and(|byte| is_ascii_word_byte(*byte)),
    BoundaryMode::Unicode => haystack
      .get(byte_pos..)
      .and_then(|tail| tail.chars().next())
      .is_some_and(|ch| ch.is_alphanumeric() && !is_cjk(ch)),
  }
}

fn is_word_char_before(
  haystack: &str,
  byte_pos: usize,
  boundary_mode: BoundaryMode,
) -> bool {
  match boundary_mode {
    BoundaryMode::Ascii => byte_pos
      .checked_sub(1)
      .and_then(|index| haystack.as_bytes().get(index))
      .is_some_and(|byte| is_ascii_word_byte(*byte)),
    BoundaryMode::Unicode => haystack
      .get(..byte_pos)
      .and_then(|head| head.chars().next_back())
      .is_some_and(|ch| ch.is_alphanumeric() && !is_cjk(ch)),
  }
}

fn match_starts_with_cjk(haystack: &str, start: usize) -> bool {
  haystack
    .get(start..)
    .and_then(|tail| tail.chars().next())
    .is_some_and(is_cjk)
}

fn match_ends_with_cjk(haystack: &str, end: usize) -> bool {
  haystack
    .get(..end)
    .and_then(|head| head.chars().next_back())
    .is_some_and(is_cjk)
}

fn is_whole_word(
  haystack: &str,
  start: usize,
  end: usize,
  boundary_mode: BoundaryMode,
) -> bool {
  let cjk_start = matches!(boundary_mode, BoundaryMode::Unicode)
    && match_starts_with_cjk(haystack, start);
  let cjk_end = matches!(boundary_mode, BoundaryMode::Unicode)
    && match_ends_with_cjk(haystack, end);
  let start_ok =
    !is_word_char_before(haystack, start, boundary_mode) || cjk_start;
  let end_ok = !is_word_char_at(haystack, end, boundary_mode) || cjk_end;
  start_ok && end_ok
}

/// Converts ascending UTF-8 byte offsets of one text to UTF-16 offsets.
struct Utf16Cursor<'a> {
  text: &'a str,
  byte: usize,
  utf16: u32,
}

impl<'a> Utf16Cursor<'a> {
  const fn new(text: &'a str) -> Self {
    Self {
      text,
      byte: 0,
      utf16: 0,
    }
  }

  /// Fails when the offset precedes the previous one or is not a character
  /// boundary of the text, which only an altered prepared automaton reports.
  fn advance_to(&mut self, byte: usize) -> Result<u32> {
    for ch in str_span(self.text, self.byte, byte)?.chars() {
      self.utf16 = self.utf16.saturating_add(char_utf16_len(ch));
    }
    self.byte = byte;
    Ok(self.utf16)
  }
}

fn pack_leftmost_longest_whole_word_matches(
  haystack: &str,
  candidates: Vec<ByteMatchCandidate>,
) -> Result<Vec<u32>> {
  let selected = select_leftmost_longest_whole_word_matches(candidates);
  if selected.is_empty() {
    return Ok(Vec::new());
  }

  let mut packed = Vec::with_capacity(packed_capacity(selected.len()));
  if haystack.is_ascii() {
    for m in selected {
      packed.push(m.pattern);
      packed.push(u32_from_usize(m.start));
      packed.push(u32_from_usize(m.end));
    }
    return Ok(packed);
  }

  let mut cursor = Utf16Cursor::new(haystack);
  for m in selected {
    packed.push(m.pattern);
    packed.push(cursor.advance_to(m.start)?);
    packed.push(cursor.advance_to(m.end)?);
  }
  Ok(packed)
}

fn select_leftmost_longest_whole_word_matches(
  mut candidates: Vec<ByteMatchCandidate>,
) -> Vec<ByteMatchCandidate> {
  if candidates.is_empty() {
    return Vec::new();
  }

  candidates.sort_unstable_by(|a, b| {
    a.start
      .cmp(&b.start)
      .then_with(|| b.end.cmp(&a.end))
      .then_with(|| a.pattern.cmp(&b.pattern))
  });

  let mut selected = Vec::new();
  let mut cursor = 0usize;
  let mut candidates = candidates.into_iter().peekable();

  while let Some(first) = candidates.next() {
    let start = first.start;
    if start < cursor {
      continue;
    }

    let mut best = first;
    while candidates
      .peek()
      .is_some_and(|candidate| candidate.start == start)
    {
      let Some(candidate) = candidates.next() else {
        break;
      };
      if candidate.end > best.end
        || (candidate.end == best.end && candidate.pattern < best.pattern)
      {
        best = candidate;
      }
    }

    selected.push(best);
    cursor = best.end;
  }

  selected
}

const fn resolve_match_kind(match_kind: MatchKind) -> RawMatchKind {
  match match_kind {
    MatchKind::LeftmostFirst => RawMatchKind::LeftmostFirst,
    MatchKind::LeftmostLongest => RawMatchKind::LeftmostLongest,
  }
}

pub struct AhoCorasick {
  search: CaseFoldingAC,
  whole_words: bool,
  boundary_mode: BoundaryMode,
  pattern_count: u32,
}

impl AhoCorasick {
  pub fn new(patterns: Vec<String>, options: Options) -> Result<Self> {
    let pattern_count = u32_from_usize(patterns.len());

    let effective_kind = if options.whole_words {
      RawMatchKind::Standard
    } else {
      resolve_match_kind(options.match_kind)
    };

    let search = CaseFoldingAC::build(
      patterns,
      effective_kind,
      options.case_insensitive,
      options.dfa,
    )?;

    Ok(Self {
      search,
      whole_words: options.whole_words,
      boundary_mode: if options.unicode_boundaries {
        BoundaryMode::Unicode
      } else {
        BoundaryMode::Ascii
      },
      pattern_count,
    })
  }

  pub fn prepare(patterns: Vec<String>, options: Options) -> Result<Vec<u8>> {
    Self::new(patterns, options)?.to_prepared()
  }

  pub fn from_prepared(bytes: &[u8]) -> Result<Self> {
    let Some(magic) = bytes.get(..PREPARED_MAGIC.len()) else {
      return Err(invalid_prepared("missing magic"));
    };
    if magic != PREPARED_MAGIC {
      return Err(invalid_prepared("magic mismatch"));
    }

    let mut cursor = PREPARED_MAGIC.len();
    let version = read_u32_le(bytes, &mut cursor, "missing version")?;
    if version != PREPARED_VERSION {
      return Err(invalid_prepared("unsupported version"));
    }

    let pattern_count =
      read_u32_le(bytes, &mut cursor, "missing pattern count")?;
    let match_kind = raw_match_kind_from_byte(read_u8(
      bytes,
      &mut cursor,
      "missing match kind",
    )?)?;
    let flags = read_u8(bytes, &mut cursor, "missing flags")?;
    if flags & !PREPARED_KNOWN_FLAGS != 0 {
      return Err(invalid_prepared("unknown flags"));
    }
    skip_reserved(bytes, &mut cursor)?;

    let main_len = read_u32_le(bytes, &mut cursor, "missing main length")?;
    let overlap_len =
      read_u32_le(bytes, &mut cursor, "missing overlap length")?;
    debug_assert_eq!(
      cursor, PREPARED_HEADER_LEN,
      "prepared header cursor must match header length"
    );

    let Some(main_len) = usize_from_u32(main_len) else {
      return Err(invalid_prepared("main length does not fit"));
    };
    let Some(overlap_len) = usize_from_u32(overlap_len) else {
      return Err(invalid_prepared("overlap length does not fit"));
    };

    let main = read_bytes(bytes, &mut cursor, main_len, "missing main bytes")?;
    let overlap =
      read_bytes(bytes, &mut cursor, overlap_len, "missing overlap bytes")?;
    let duplicates = read_duplicates(bytes, &mut cursor, pattern_count)?;
    if cursor != bytes.len() {
      return Err(invalid_prepared("trailing bytes"));
    }

    let case_insensitive = flags & PREPARED_FLAG_CASE_INSENSITIVE != 0;
    let whole_words = flags & PREPARED_FLAG_WHOLE_WORDS != 0;
    let boundary_mode = if flags & PREPARED_FLAG_ASCII_BOUNDARIES == 0 {
      BoundaryMode::Unicode
    } else {
      BoundaryMode::Ascii
    };
    let overlap = if matches!(match_kind, RawMatchKind::Standard) {
      if !overlap.is_empty() {
        return Err(invalid_prepared(
          "standard automaton includes overlap bytes",
        ));
      }
      None
    } else {
      if pattern_count > 0 && overlap.is_empty() {
        return Err(invalid_prepared(
          "non-standard automaton is missing overlap bytes",
        ));
      }
      Some(overlap)
    };
    let search = CaseFoldingAC::from_prepared(
      match_kind,
      case_insensitive,
      main,
      overlap,
      duplicates,
    )?;

    Ok(Self {
      search,
      whole_words,
      boundary_mode,
      pattern_count,
    })
  }

  pub fn to_prepared(&self) -> Result<Vec<u8>> {
    let prepared = self.search.prepared_automata()?;
    let main_len = u32::try_from(prepared.main.len())
      .map_err(|_| invalid_prepared("main automaton too large"))?;
    let overlap_len =
      u32::try_from(prepared.overlap.as_ref().map_or(0usize, Vec::len))
        .map_err(|_| invalid_prepared("overlap automaton too large"))?;

    let mut bytes = Vec::with_capacity(
      PREPARED_HEADER_LEN
        .saturating_add(prepared.main.len())
        .saturating_add(prepared.overlap.as_ref().map_or(0usize, Vec::len)),
    );
    bytes.extend_from_slice(PREPARED_MAGIC);
    write_u32_le(&mut bytes, PREPARED_VERSION);
    write_u32_le(&mut bytes, self.pattern_count);
    bytes.push(raw_match_kind_byte(self.search.match_kind()));
    bytes.push(prepared_flags(
      self.search.case_insensitive(),
      self.whole_words,
      self.boundary_mode,
    ));
    bytes.extend_from_slice(&[0, 0]);
    write_u32_le(&mut bytes, main_len);
    write_u32_le(&mut bytes, overlap_len);
    bytes.extend_from_slice(&prepared.main);
    if let Some(overlap) = prepared.overlap {
      bytes.extend_from_slice(&overlap);
    }
    let duplicate_count = u32::try_from(prepared.duplicates.len())
      .map_err(|_| invalid_prepared("too many repeated patterns"))?;
    write_u32_le(&mut bytes, duplicate_count);
    for (first, repeat) in prepared.duplicates {
      write_u32_le(&mut bytes, *first);
      write_u32_le(&mut bytes, *repeat);
    }
    Ok(bytes)
  }

  #[must_use]
  pub const fn pattern_count(&self) -> u32 {
    self.pattern_count
  }

  pub fn is_match(&self, haystack: &str) -> Result<bool> {
    let prep = self.search.prepare(haystack);
    if !self.whole_words {
      return Ok(self.search.is_match_str(&prep));
    }
    self.search.any_overlapping_span(&prep, |_, start, end| {
      is_whole_word(haystack, start, end, self.boundary_mode)
    })
  }

  /// Unique pattern indices in first overlapping occurrence order.
  pub fn which_match(&self, haystack: &str) -> Result<Vec<u32>> {
    let prep = self.search.prepare(haystack);
    self.search.matching_indices(&prep, |start, end| {
      !self.whole_words
        || is_whole_word(haystack, start, end, self.boundary_mode)
    })
  }

  pub fn find_iter_packed(&self, haystack: &str) -> Result<Vec<u32>> {
    if !self.whole_words {
      return self.find_iter_simple(haystack);
    }

    let prep = self.search.prepare(haystack);
    let mut candidates = Vec::new();
    for m in self.search.overlapping_find_iter(&prep)? {
      let os = prep.orig_pos(m.start());
      let oe = prep.orig_pos(m.end());
      if is_whole_word(haystack, os, oe, self.boundary_mode) {
        candidates.push(ByteMatchCandidate {
          pattern: m.pattern().as_u32(),
          start: os,
          end: oe,
        });
      }
    }

    pack_leftmost_longest_whole_word_matches(haystack, candidates)
  }

  /// Like [`find_iter_packed`](Self::find_iter_packed) but emits UTF-8 byte
  /// offsets instead of UTF-16 code-unit offsets.
  ///
  /// The engine produces byte offsets internally, so this skips the UTF-16
  /// conversion `find_iter_packed` performs. It is the native unit for Rust
  /// consumers that slice `&str` directly; UTF-16 consumers (e.g. JavaScript)
  /// keep using [`find_iter_packed`](Self::find_iter_packed).
  pub fn find_iter_packed_bytes(&self, haystack: &str) -> Result<Vec<u32>> {
    let prep = self.search.prepare(haystack);

    if !self.whole_words {
      let mut packed = Vec::new();
      for m in self.search.find_iter(&prep) {
        packed.push(m.pattern().as_u32());
        packed.push(u32_from_usize(prep.orig_pos(m.start())));
        packed.push(u32_from_usize(prep.orig_pos(m.end())));
      }
      return Ok(packed);
    }

    let mut candidates = Vec::new();
    for m in self.search.overlapping_find_iter(&prep)? {
      let os = prep.orig_pos(m.start());
      let oe = prep.orig_pos(m.end());
      if is_whole_word(haystack, os, oe, self.boundary_mode) {
        candidates.push(ByteMatchCandidate {
          pattern: m.pattern().as_u32(),
          start: os,
          end: oe,
        });
      }
    }

    let selected = select_leftmost_longest_whole_word_matches(candidates);
    let mut packed = Vec::with_capacity(packed_capacity(selected.len()));
    for m in selected {
      packed.push(m.pattern);
      packed.push(u32_from_usize(m.start));
      packed.push(u32_from_usize(m.end));
    }
    Ok(packed)
  }

  fn find_iter_simple(&self, haystack: &str) -> Result<Vec<u32>> {
    let prep = self.search.prepare(haystack);

    if haystack.is_ascii() {
      let mut packed = Vec::new();
      for m in self.search.find_iter(&prep) {
        let start = prep.orig_pos(m.start());
        let end = prep.orig_pos(m.end());
        packed.push(m.pattern().as_u32());
        packed.push(u32_from_usize(start));
        packed.push(u32_from_usize(end));
      }
      return Ok(packed);
    }

    let mut packed = Vec::new();
    let mut cursor = Utf16Cursor::new(haystack);
    for m in self.search.find_iter(&prep) {
      packed.push(m.pattern().as_u32());
      packed.push(cursor.advance_to(prep.orig_pos(m.start()))?);
      packed.push(cursor.advance_to(prep.orig_pos(m.end()))?);
    }
    Ok(packed)
  }

  pub fn find_overlapping_iter_packed(
    &self,
    haystack: &str,
  ) -> Result<Vec<u32>> {
    let prep = self.search.prepare(haystack);

    if haystack.is_ascii() {
      let mut packed = Vec::new();
      for m in self.search.overlapping_find_iter(&prep)? {
        let os = prep.orig_pos(m.start());
        let oe = prep.orig_pos(m.end());
        if self.whole_words
          && !is_whole_word(haystack, os, oe, self.boundary_mode)
        {
          continue;
        }
        packed.push(m.pattern().as_u32());
        packed.push(u32_from_usize(os));
        packed.push(u32_from_usize(oe));
      }
      return Ok(packed);
    }

    let raw: Vec<_> = self
      .search
      .overlapping_find_iter(&prep)?
      .into_iter()
      .filter(|m| {
        let os = prep.orig_pos(m.start());
        let oe = prep.orig_pos(m.end());
        !self.whole_words || is_whole_word(haystack, os, oe, self.boundary_mode)
      })
      .collect();

    if raw.is_empty() {
      return Ok(Vec::new());
    }

    let mut offsets: Vec<usize> =
      Vec::with_capacity(double_capacity(raw.len()));
    for m in &raw {
      let os = prep.orig_pos(m.start());
      let oe = prep.orig_pos(m.end());
      offsets.push(os);
      offsets.push(oe);
    }
    offsets.sort_unstable();
    offsets.dedup();

    let mut offset_map: Vec<(usize, u32)> = Vec::with_capacity(offsets.len());
    let mut utf16_idx = 0u32;
    let mut offsets = offsets.into_iter().peekable();

    for (byte_idx, ch) in haystack.char_indices() {
      while offsets.peek().is_some_and(|offset| *offset == byte_idx) {
        offset_map.push((byte_idx, utf16_idx));
        _ = offsets.next();
      }
      utf16_idx = utf16_idx.saturating_add(char_utf16_len(ch));
    }
    let end_byte = haystack.len();
    while offsets.peek().is_some_and(|offset| *offset == end_byte) {
      offset_map.push((end_byte, utf16_idx));
      _ = offsets.next();
    }

    let lookup = |byte_off: usize| -> u32 {
      offset_map
        .binary_search_by_key(&byte_off, |&(b, _)| b)
        .map_or(0, |i| offset_map.get(i).map_or(0, |(_, value)| *value))
    };

    let mut packed = Vec::with_capacity(packed_capacity(raw.len()));
    for m in &raw {
      let os = prep.orig_pos(m.start());
      let oe = prep.orig_pos(m.end());
      packed.push(m.pattern().as_u32());
      packed.push(lookup(os));
      packed.push(lookup(oe));
    }
    Ok(packed)
  }

  /// Like [`find_overlapping_iter_packed`](Self::find_overlapping_iter_packed)
  /// but emits UTF-8 byte offsets instead of UTF-16 code-unit offsets.
  pub fn find_overlapping_iter_packed_bytes(
    &self,
    haystack: &str,
  ) -> Result<Vec<u32>> {
    let prep = self.search.prepare(haystack);
    let mut packed = Vec::new();
    for m in self.search.overlapping_find_iter(&prep)? {
      let os = prep.orig_pos(m.start());
      let oe = prep.orig_pos(m.end());
      if self.whole_words
        && !is_whole_word(haystack, os, oe, self.boundary_mode)
      {
        continue;
      }
      packed.push(m.pattern().as_u32());
      packed.push(u32_from_usize(os));
      packed.push(u32_from_usize(oe));
    }
    Ok(packed)
  }

  pub fn replace_all(
    &self,
    haystack: &str,
    replacements: &[String],
  ) -> Result<String> {
    let Some(expected_replacements) = usize_from_u32(self.pattern_count) else {
      return Err(Error::PatternCountDoesNotFit);
    };

    if replacements.len() != expected_replacements {
      return Err(Error::ReplacementCountMismatch {
        expected: self.pattern_count,
        actual: replacements.len(),
      });
    }

    let prep = self.search.prepare(haystack);

    if !self.whole_words {
      let mut result = String::with_capacity(haystack.len());
      let mut last = 0usize;
      for m in self.search.find_iter(&prep) {
        let os = prep.orig_pos(m.start());
        let oe = prep.orig_pos(m.end());
        result.push_str(str_span(haystack, last, os)?);
        result.push_str(replacement_for(replacements, m.pattern().as_u32())?);
        last = oe;
      }
      result.push_str(str_span(haystack, last, haystack.len())?);
      return Ok(result);
    }

    let mut candidates = Vec::new();
    for m in self.search.overlapping_find_iter(&prep)? {
      let os = prep.orig_pos(m.start());
      let oe = prep.orig_pos(m.end());
      if is_whole_word(haystack, os, oe, self.boundary_mode) {
        candidates.push(ByteMatchCandidate {
          pattern: m.pattern().as_u32(),
          start: os,
          end: oe,
        });
      }
    }

    let selected = select_leftmost_longest_whole_word_matches(candidates);
    let mut result = String::with_capacity(haystack.len());
    let mut last_orig = 0usize;
    for m in selected {
      result.push_str(str_span(haystack, last_orig, m.start)?);
      result.push_str(replacement_for(replacements, m.pattern)?);
      last_orig = m.end;
    }
    result.push_str(str_span(haystack, last_orig, haystack.len())?);
    Ok(result)
  }

  #[must_use]
  pub fn find_iter_buf(&self, haystack: &[u8]) -> Vec<Match> {
    let prep = self.search.prepare_bytes(haystack);
    self
      .search
      .find_iter_bytes(&prep)
      .into_iter()
      .map(|m| Match {
        pattern: m.pattern().as_u32(),
        start: u32_from_usize(prep.orig_pos(m.start())),
        end: u32_from_usize(prep.orig_pos(m.end())),
      })
      .collect()
  }

  #[must_use]
  pub fn find_iter_packed_buf(&self, haystack: &[u8]) -> Vec<u32> {
    let prep = self.search.prepare_bytes(haystack);
    let mut packed = Vec::new();
    for m in self.search.find_iter_bytes(&prep) {
      packed.push(m.pattern().as_u32());
      packed.push(u32_from_usize(prep.orig_pos(m.start())));
      packed.push(u32_from_usize(prep.orig_pos(m.end())));
    }
    packed
  }

  #[must_use]
  pub fn is_match_buf(&self, haystack: &[u8]) -> bool {
    let prep = self.search.prepare_bytes(haystack);
    self.search.is_match_bytes_prep(&prep)
  }

  #[must_use]
  pub fn find_in_chunk(&self, chunk: &[u8]) -> Vec<Match> {
    self.find_iter_buf(chunk)
  }
}

pub struct StreamMatcher {
  search: CaseFoldingAC,
  max_pattern_len: usize,
  overlap_buf: Vec<u8>,
  global_offset: usize,
}

impl StreamMatcher {
  pub fn new(patterns: Vec<String>, options: Options) -> Result<Self> {
    let max_pattern_len = patterns.iter().map(String::len).max().unwrap_or(0);
    let search = CaseFoldingAC::build(
      patterns,
      resolve_match_kind(options.match_kind),
      options.case_insensitive,
      options.dfa,
    )?;

    Ok(Self {
      search,
      max_pattern_len,
      overlap_buf: Vec::new(),
      global_offset: 0,
    })
  }

  pub fn write(&mut self, chunk: &[u8]) -> Vec<Match> {
    if self.max_pattern_len <= 1 {
      let prep = self.search.prepare_bytes(chunk);
      let matches = self
        .search
        .find_iter_bytes(&prep)
        .into_iter()
        .map(|m| Match {
          pattern: m.pattern().as_u32(),
          start: u32_from_usize(
            self.global_offset.saturating_add(prep.orig_pos(m.start())),
          ),
          end: u32_from_usize(
            self.global_offset.saturating_add(prep.orig_pos(m.end())),
          ),
        })
        .collect();
      self.global_offset = self.global_offset.saturating_add(chunk.len());
      return matches;
    }

    let overlap_len = self.overlap_buf.len();
    let mut combined =
      Vec::with_capacity(overlap_len.saturating_add(chunk.len()));
    combined.extend_from_slice(&self.overlap_buf);
    combined.extend_from_slice(chunk);

    let search_offset = self.global_offset.saturating_sub(overlap_len);
    let prep = self.search.prepare_bytes(&combined);

    let mut matches = Vec::new();
    for m in self.search.find_iter_bytes(&prep) {
      let os = prep.orig_pos(m.start());
      let oe = prep.orig_pos(m.end());
      if os < overlap_len && oe <= overlap_len {
        continue;
      }
      matches.push(Match {
        pattern: m.pattern().as_u32(),
        start: u32_from_usize(search_offset.saturating_add(os)),
        end: u32_from_usize(search_offset.saturating_add(oe)),
      });
    }

    let overlap_size =
      self.max_pattern_len.saturating_sub(1).min(combined.len());
    let mut cut = combined.len().saturating_sub(overlap_size);
    while cut < combined.len()
      && combined.get(cut).is_some_and(|byte| (byte & 0xC0) == 0x80)
    {
      cut = cut.saturating_add(1);
    }
    self.overlap_buf =
      combined.get(cut..).map_or_else(Vec::new, <[u8]>::to_vec);
    self.global_offset = self.global_offset.saturating_add(chunk.len());
    matches
  }

  #[must_use]
  pub fn flush(&mut self) -> Vec<Match> {
    self.overlap_buf.clear();
    self.global_offset = 0;
    Vec::new()
  }

  pub fn reset(&mut self) {
    self.overlap_buf.clear();
    self.global_offset = 0;
  }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::missing_assert_message)]
mod tests {
  use super::{
    AhoCorasick, Error, MatchKind, Options, StreamMatcher, Utf16Cursor,
  };

  #[test]
  fn options_builder_preserves_defaults_and_overrides() {
    assert_eq!(Options::builder().build(), Options::default());
    assert_eq!(
      Options::builder()
        .match_kind(MatchKind::LeftmostLongest)
        .case_insensitive(true)
        .dfa(true)
        .whole_words(true)
        .unicode_boundaries(false)
        .build(),
      Options {
        match_kind: MatchKind::LeftmostLongest,
        case_insensitive: true,
        dfa: true,
        whole_words: true,
        unicode_boundaries: false,
      }
    );
  }

  #[test]
  fn packed_bytes_emit_byte_offsets() {
    // `ä` is 2 UTF-8 bytes but 1 UTF-16 code unit, so the units diverge.
    let ac =
      AhoCorasick::new(vec![String::from("b")], Options::default()).unwrap();

    // Existing packed output is UTF-16: [pattern, start, end] = [0, 1, 2].
    assert_eq!(ac.find_iter_packed("äb").unwrap(), vec![0, 1, 2]);
    // Byte variant reports byte offsets: [0, 2, 3].
    assert_eq!(ac.find_iter_packed_bytes("äb").unwrap(), vec![0, 2, 3]);
    assert_eq!(
      ac.find_overlapping_iter_packed_bytes("äb").unwrap(),
      vec![0, 2, 3]
    );
  }

  #[test]
  fn utf16_cursor_accepts_only_ascending_character_boundaries() {
    let text = "aé🦊";
    let mut cursor = Utf16Cursor::new(text);
    for (byte, utf16) in [(0, 0), (1, 1), (3, 2), (3, 2), (7, 4)] {
      assert_eq!(cursor.advance_to(byte), Ok(utf16));
    }
    for (first, second) in [(0, 2), (0, 8), (3, 1), (7, 3), (0, usize::MAX)] {
      let mut rejecting = Utf16Cursor::new(text);
      assert!(rejecting.advance_to(first).is_ok());
      assert_eq!(rejecting.advance_to(second), Err(Error::InvalidUtf8Span));
    }
    assert_eq!(Utf16Cursor::new("").advance_to(0), Ok(0));
  }

  #[test]
  fn utf16_offsets_agree_with_a_scan_at_the_edges_of_the_text() {
    let long = "é🦊 ".repeat(50_000);
    let ending = format!("{long}日");
    for whole_words in [false, true] {
      let options = Options::builder().whole_words(whole_words).build();
      for match_kind in [MatchKind::LeftmostFirst, MatchKind::LeftmostLongest] {
        let options = Options {
          match_kind,
          ..options
        };
        let ac = AhoCorasick::new(strings(&["日"]), options).unwrap();
        for text in ["", "日", "é 日", "日 日", "🦊 é 日 ", &long, &ending]
        {
          let mut expected = Vec::new();
          for (offset, found) in text.match_indices('日') {
            let (before, _) = text.split_at(offset);
            let start = before.encode_utf16().count();
            let end = start.checked_add(found.encode_utf16().count()).unwrap();
            expected.extend([
              0,
              u32::try_from(start).unwrap(),
              u32::try_from(end).unwrap(),
            ]);
          }
          assert_eq!(ac.find_iter_packed(text).unwrap(), expected);
        }
      }
    }
  }

  #[test]
  fn empty_patterns_are_rejected_at_their_original_index() {
    for case_insensitive in [false, true] {
      let options = Options {
        case_insensitive,
        ..Options::default()
      };
      for (patterns, index) in
        [(vec![""], 0), (vec!["a", "a", ""], 2), (vec!["", "a"], 0)]
      {
        let patterns: Vec<String> =
          patterns.into_iter().map(String::from).collect();
        let expected = Error::empty_pattern(index);
        assert_eq!(expected.empty_pattern_index(), Some(index));
        assert_eq!(
          AhoCorasick::new(patterns.clone(), options).err(),
          Some(expected.clone())
        );
        assert_eq!(
          AhoCorasick::prepare(patterns.clone(), options).err(),
          Some(expected.clone())
        );
        assert_eq!(StreamMatcher::new(patterns, options).err(), Some(expected));
      }
    }
    assert_eq!(
      Error::empty_pattern(2).to_string(),
      "ERR_EMPTY_PATTERN: pattern at index 2 must not be empty"
    );
  }

  #[test]
  fn empty_pattern_errors_preserve_the_original_exhaustive_variant_set() {
    let classify = |error: &Error| match error {
      Error::BuildAutomaton(_) => "build",
      Error::BuildOverlappingAutomaton(_) => "overlap",
      Error::InvalidPreparedAutomaton(_) => "prepared",
      Error::InvalidUtf8Span => "span",
      Error::PatternIndexDoesNotFit => "index",
      Error::PatternCountDoesNotFit => "count",
      Error::MissingReplacement { .. } => "replacement",
      Error::ReplacementCountMismatch { .. } => "replacement-count",
    };
    for index in [0, 2, u32::MAX] {
      let error = Error::empty_pattern(index);
      assert_eq!(classify(&error), "build");
      assert_eq!(error.empty_pattern_index(), Some(index));
      assert_eq!(
        error.to_string(),
        format!(
          "ERR_EMPTY_PATTERN: pattern at index {index} must not be empty"
        )
      );
    }
    for reason in [
      "other failure",
      "ERR_EMPTY_PATTERN: pattern at index +2 must not be empty",
      "ERR_EMPTY_PATTERN: pattern at index 02 must not be empty",
      "ERR_EMPTY_PATTERN: pattern at index 4294967296 must not be empty",
      "ERR_EMPTY_PATTERN: pattern at index 2 must not be empty extra",
    ] {
      let error = Error::BuildAutomaton(reason.to_owned());
      assert_eq!(error.empty_pattern_index(), None);
      assert_eq!(
        error.to_string(),
        format!("Failed to build automaton: {reason}")
      );
    }
    assert_eq!(
      Error::BuildOverlappingAutomaton(
        "ERR_EMPTY_PATTERN: pattern at index 2 must not be empty".to_owned()
      )
      .empty_pattern_index(),
      None
    );
  }

  #[test]
  fn prepared_membership_reports_each_index_once_across_word_boundaries() {
    let patterns = strings(&["a", "b", "a", "ab", "b"]);
    let options = Options::builder().whole_words(true).build();
    let bytes = AhoCorasick::prepare(patterns, options).unwrap();
    let matcher = AhoCorasick::from_prepared(&bytes).unwrap();
    assert_eq!(
      matcher.which_match("ab a ab b a b").unwrap(),
      vec![3, 0, 2, 1, 4]
    );
  }

  #[test]
  fn membership_agrees_with_first_overlapping_occurrences() {
    let mut patterns = strings(&["a", "ab", "i", "İ", "a", "é"]);
    patterns.extend((6..64).map(|i| format!("id{i}")));
    patterns.extend(strings(&["abé", "ABÉ", "a", "😀"]));
    for match_kind in [MatchKind::LeftmostFirst, MatchKind::LeftmostLongest] {
      for whole_words in [false, true] {
        for unicode_boundaries in [false, true] {
          let options = Options {
            match_kind,
            case_insensitive: true,
            whole_words,
            unicode_boundaries,
            ..Options::default()
          };
          let direct = AhoCorasick::new(patterns.clone(), options).unwrap();
          let prepared =
            AhoCorasick::from_prepared(&direct.to_prepared().unwrap()).unwrap();
          for matcher in [&direct, &prepared] {
            for text in [
              "",
              "ab a İ",
              "abab a",
              "😀É abé abé abé İ",
              "xabéx abé id63 😀",
            ] {
              let mut expected = Vec::new();
              for (index, _) in pattern_starts(
                &matcher.find_overlapping_iter_packed(text).unwrap(),
              ) {
                if !expected.contains(&index) {
                  expected.push(index);
                }
              }
              assert_eq!(
                matcher.which_match(text).unwrap(),
                expected,
                "{text:?} {options:?}"
              );
            }
          }
        }
      }
    }
  }

  #[test]
  fn whole_word_probe_agrees_with_reported_spans() {
    for match_kind in [MatchKind::LeftmostFirst, MatchKind::LeftmostLongest] {
      for unicode_boundaries in [false, true] {
        let options = Options {
          match_kind,
          case_insensitive: true,
          whole_words: true,
          unicode_boundaries,
          ..Options::default()
        };
        let direct =
          AhoCorasick::new(strings(&["i", "İ", "a", "ab", "é"]), options)
            .unwrap();
        let prepared =
          AhoCorasick::from_prepared(&direct.to_prepared().unwrap()).unwrap();
        for ac in [&direct, &prepared] {
          for text in
            ["", "abc", "ab ", "éabé", "abc İ", "İx İ", "😀É!", "xé y"]
          {
            assert_eq!(
              ac.is_match(text).unwrap(),
              !ac.find_overlapping_iter_packed(text).unwrap().is_empty(),
              "whole-word probe for {text:?} with {options:?}"
            );
          }
        }
      }
    }
  }

  #[test]
  fn nonempty_patterns_preserve_unicode_boundaries() {
    for match_kind in [MatchKind::LeftmostFirst, MatchKind::LeftmostLongest] {
      for case_insensitive in [false, true] {
        for whole_words in [false, true] {
          for unicode_boundaries in [false, true] {
            let options = Options {
              match_kind,
              case_insensitive,
              whole_words,
              unicode_boundaries,
              ..Options::default()
            };
            for patterns in
              [vec!["😀"], vec!["é", "İ"], vec!["Ⱥ", "\u{212A}", "İ"]]
            {
              let patterns: Vec<String> =
                patterns.into_iter().map(String::from).collect();
              let direct = AhoCorasick::new(patterns.clone(), options).unwrap();
              let bytes = direct.to_prepared().unwrap();
              let prepared = AhoCorasick::from_prepared(&bytes).unwrap();
              for haystack in ["", "😀", "é😀İ", " 😀 İ ", "ȺȺ\u{212A}"]
              {
                for ac in [&direct, &prepared] {
                  for (byte_matches, utf16_matches) in [
                    (
                      ac.find_iter_packed_bytes(haystack).unwrap(),
                      ac.find_iter_packed(haystack).unwrap(),
                    ),
                    (
                      ac.find_overlapping_iter_packed_bytes(haystack).unwrap(),
                      ac.find_overlapping_iter_packed(haystack).unwrap(),
                    ),
                  ] {
                    let mut expected = Vec::new();
                    for packed_match in byte_matches.as_chunks::<3>().0 {
                      let mut fields = packed_match.iter().copied();
                      let pattern = fields.next();
                      assert!(
                        pattern.is_some(),
                        "packed match must contain a pattern index"
                      );
                      let start = fields.next();
                      assert!(
                        start.is_some(),
                        "packed match must contain a start offset"
                      );
                      let end = fields.next();
                      assert!(
                        end.is_some(),
                        "packed match must contain an end offset"
                      );
                      let pattern = pattern.unwrap();
                      let start = usize::try_from(start.unwrap()).unwrap();
                      let end = usize::try_from(end.unwrap()).unwrap();
                      assert!(
                        haystack.get(start..end).is_some(),
                        "match offsets must be valid UTF-8 boundaries"
                      );
                      let prefix_to_start = haystack.get(..start);
                      assert!(
                        prefix_to_start.is_some(),
                        "match start must be a valid UTF-8 boundary"
                      );
                      let prefix_to_end = haystack.get(..end);
                      assert!(
                        prefix_to_end.is_some(),
                        "match end must be a valid UTF-8 boundary"
                      );
                      let prefix_to_start = prefix_to_start.unwrap();
                      let prefix_to_end = prefix_to_end.unwrap();
                      expected.push(pattern);
                      expected.push(
                        u32::try_from(prefix_to_start.encode_utf16().count())
                          .unwrap(),
                      );
                      expected.push(
                        u32::try_from(prefix_to_end.encode_utf16().count())
                          .unwrap(),
                      );
                    }
                    assert_eq!(utf16_matches, expected);
                  }
                  let replacements = vec![String::from("_"); patterns.len()];
                  assert!(ac.replace_all(haystack, &replacements).is_ok());
                }
                assert_eq!(
                  direct.find_iter_packed(haystack).unwrap(),
                  prepared.find_iter_packed(haystack).unwrap()
                );
              }
            }
          }
        }
      }
    }
  }

  #[test]
  fn prepared_roundtrip_preserves_matching() {
    let options = Options {
      match_kind: MatchKind::LeftmostLongest,
      case_insensitive: true,
      whole_words: true,
      unicode_boundaries: true,
      ..Options::default()
    };
    let patterns = vec![String::from("istanbul"), String::from("city")];
    let direct = AhoCorasick::new(patterns.clone(), options).unwrap();
    let prepared_bytes = AhoCorasick::prepare(patterns, options).unwrap();
    let prepared = AhoCorasick::from_prepared(&prepared_bytes).unwrap();
    let haystack = "Visit İstanbul city today";

    assert_eq!(
      direct.find_iter_packed(haystack).unwrap(),
      prepared.find_iter_packed(haystack).unwrap()
    );
    assert_eq!(
      direct
        .replace_all(haystack, &[String::from("X"), String::from("Y")])
        .unwrap(),
      prepared
        .replace_all(haystack, &[String::from("X"), String::from("Y")])
        .unwrap()
    );
  }

  #[test]
  fn prepared_roundtrip_preserves_ascii_boundaries() {
    let options = Options {
      whole_words: true,
      unicode_boundaries: false,
      ..Options::default()
    };
    let patterns = vec![String::from("idea")];
    let direct = AhoCorasick::new(patterns.clone(), options).unwrap();
    let prepared_bytes = AhoCorasick::prepare(patterns, options).unwrap();
    let prepared = AhoCorasick::from_prepared(&prepared_bytes).unwrap();

    assert_eq!(
      direct.find_iter_packed("нетidea ok").unwrap(),
      prepared.find_iter_packed("нетidea ok").unwrap()
    );
    assert_eq!(prepared.find_iter_packed("нетidea ok").unwrap().len(), 3);
  }

  #[test]
  fn prepared_roundtrip_supports_an_empty_pattern_set() {
    let prepared_bytes =
      AhoCorasick::prepare(Vec::new(), Options::default()).unwrap();
    let prepared = AhoCorasick::from_prepared(&prepared_bytes).unwrap();

    assert_eq!(prepared.pattern_count(), 0);
    assert!(!prepared.is_match("anything").unwrap());
    assert_eq!(
      prepared.find_iter_packed("anything").unwrap(),
      Vec::<u32>::new()
    );
  }

  #[test]
  fn prepared_rejects_invalid_bytes() {
    let result = AhoCorasick::from_prepared(b"nope");

    assert!(result.is_err(), "invalid prepared bytes should fail");
    let message = result
      .err()
      .map_or_else(String::new, |error| error.to_string());
    assert!(
      message.contains("Invalid prepared automaton"),
      "error should explain that the prepared automaton is invalid"
    );
  }

  #[test]
  fn prepared_rejects_missing_overlap_bytes_for_non_standard_match_kind() {
    let options = Options {
      match_kind: MatchKind::LeftmostFirst,
      ..Options::default()
    };
    let mut bytes =
      AhoCorasick::prepare(vec![String::from("alpha")], options).unwrap();
    let main_len_offset = 20usize;
    let overlap_len_offset = 24usize;
    let main_len_bytes: [u8; 4] = bytes
      .get(main_len_offset..overlap_len_offset)
      .unwrap()
      .try_into()
      .unwrap();
    let main_len = usize::try_from(u32::from_le_bytes(main_len_bytes)).unwrap();
    bytes
      .get_mut(overlap_len_offset..overlap_len_offset + 4)
      .unwrap()
      .copy_from_slice(&0u32.to_le_bytes());
    bytes.truncate(28usize.saturating_add(main_len));
    // Keep the (empty) repeated-pattern table so only the overlap is missing.
    bytes.extend_from_slice(&0u32.to_le_bytes());

    let result = AhoCorasick::from_prepared(&bytes);

    assert!(
      result.is_err(),
      "non-standard prepared automata must carry overlap bytes"
    );
    let message = result
      .err()
      .map_or_else(String::new, |error| error.to_string());
    assert!(
      message.contains("missing overlap bytes"),
      "error should explain that overlap bytes are required"
    );
  }

  fn strings(patterns: &[&str]) -> Vec<String> {
    patterns
      .iter()
      .map(|pattern| (*pattern).to_owned())
      .collect()
  }

  /// Packed `[pattern, start, end]` triples as `(pattern, start)` pairs.
  fn pattern_starts(packed: &[u32]) -> Vec<(u32, u32)> {
    packed
      .as_chunks::<3>()
      .0
      .iter()
      .map(|[pattern, start, _]| (*pattern, *start))
      .collect()
  }

  #[test]
  fn overlapping_search_reports_every_index_of_a_repeated_pattern() {
    for (match_kind, whole_words) in [
      (MatchKind::LeftmostFirst, false),
      (MatchKind::LeftmostLongest, false),
      (MatchKind::LeftmostFirst, true),
    ] {
      let options = Options {
        match_kind,
        whole_words,
        ..Options::default()
      };
      let ac =
        AhoCorasick::new(strings(&["a", "b", "a", "b"]), options).unwrap();
      assert_eq!(
        pattern_starts(&ac.find_overlapping_iter_packed("a b").unwrap()),
        vec![(0, 0), (2, 0), (1, 2), (3, 2)],
        "{match_kind:?} whole_words: {whole_words}"
      );
    }
  }

  #[test]
  fn overlapping_search_reports_patterns_repeated_after_case_folding() {
    let options = Options {
      case_insensitive: true,
      ..Options::default()
    };
    let ac = AhoCorasick::new(strings(&["x", "X", "y", "x"]), options).unwrap();
    assert_eq!(
      pattern_starts(&ac.find_overlapping_iter_packed("xY").unwrap()),
      vec![(0, 0), (1, 0), (3, 0), (2, 1)]
    );
    assert_eq!(
      pattern_starts(&ac.find_overlapping_iter_packed_bytes("xY").unwrap()),
      vec![(0, 0), (1, 0), (3, 0), (2, 1)]
    );
  }

  #[test]
  fn non_overlapping_search_reports_the_first_index_of_a_repeated_pattern() {
    for whole_words in [false, true] {
      let options = Options {
        whole_words,
        ..Options::default()
      };
      let ac = AhoCorasick::new(strings(&["b", "a", "a"]), options).unwrap();
      assert_eq!(
        pattern_starts(&ac.find_iter_packed("a").unwrap()),
        vec![(1, 0)],
        "whole_words: {whole_words}"
      );
    }
  }

  #[test]
  fn prepared_roundtrip_preserves_repeated_patterns() {
    let options = Options {
      match_kind: MatchKind::LeftmostLongest,
      case_insensitive: true,
      ..Options::default()
    };
    let patterns = strings(&["ab", "AB", "b", "ab"]);
    let direct = AhoCorasick::new(patterns.clone(), options).unwrap();
    let prepared = AhoCorasick::from_prepared(
      &AhoCorasick::prepare(patterns, options).unwrap(),
    )
    .unwrap();
    assert_eq!(
      prepared.find_overlapping_iter_packed("xAb").unwrap(),
      direct.find_overlapping_iter_packed("xAb").unwrap()
    );
    assert_eq!(
      pattern_starts(&prepared.find_overlapping_iter_packed("xAb").unwrap()),
      vec![(0, 1), (1, 1), (3, 1), (2, 2)]
    );
  }

  #[test]
  fn version_one_prepared_automata_are_rejected() {
    let mut bytes =
      AhoCorasick::prepare(strings(&["he", "she"]), Options::default())
        .unwrap();
    // Version 1 stored no repeated-pattern table: drop its empty count.
    bytes.truncate(bytes.len() - 4);
    bytes
      .get_mut(8..12)
      .unwrap()
      .copy_from_slice(&1u32.to_le_bytes());
    let message = AhoCorasick::from_prepared(&bytes)
      .err()
      .map_or_else(String::new, |error| error.to_string());
    assert!(message.contains("unsupported version"), "{message}");
  }

  #[test]
  fn prepared_repeated_patterns_must_refer_forward() {
    let options = Options::default();
    let mut bytes =
      AhoCorasick::prepare(strings(&["a", "a"]), options).unwrap();
    // The table's single pair is (0, 1); make it (1, 0).
    let pair = bytes.len() - 8;
    bytes
      .get_mut(pair..)
      .unwrap()
      .copy_from_slice(&[1u32.to_le_bytes(), 0u32.to_le_bytes()].concat());
    assert!(AhoCorasick::from_prepared(&bytes).is_err());
  }

  /// Overwrites the last repeated-pattern pair of a prepared automaton.
  fn with_last_pair(mut bytes: Vec<u8>, first: u32, repeat: u32) -> Vec<u8> {
    let pair = bytes.len().saturating_sub(8);
    bytes
      .get_mut(pair..)
      .unwrap()
      .copy_from_slice(&[first.to_le_bytes(), repeat.to_le_bytes()].concat());
    bytes
  }

  #[test]
  fn prepared_repeats_must_belong_to_one_first_index() {
    let options = Options::default();
    // The table is (0, 2), (1, 3); listing 2 under 1 as well would make
    // matches of "b" report the index of "a".
    let bytes =
      AhoCorasick::prepare(strings(&["a", "b", "a", "b"]), options).unwrap();
    assert!(AhoCorasick::from_prepared(&with_last_pair(bytes, 1, 2)).is_err());
    // The table is (0, 1), (0, 2); a repeat must not stand as a first index.
    let chained =
      AhoCorasick::prepare(strings(&["a", "a", "a"]), options).unwrap();
    assert!(
      AhoCorasick::from_prepared(&with_last_pair(chained, 1, 2)).is_err()
    );
  }

  #[test]
  fn prepared_duplicate_count_is_bounded_by_the_pairs_present() {
    let mut bytes =
      AhoCorasick::prepare(strings(&["a", "a"]), Options::default()).unwrap();
    // Claim the largest pattern count and nearly as many repeats while only
    // one pair follows: loading must fail before reserving for the claim.
    bytes
      .get_mut(12..16)
      .unwrap()
      .copy_from_slice(&u32::MAX.to_le_bytes());
    let count = bytes.len() - 12;
    bytes
      .get_mut(count..count + 4)
      .unwrap()
      .copy_from_slice(&(u32::MAX - 1).to_le_bytes());
    let message = AhoCorasick::from_prepared(&bytes)
      .err()
      .map_or_else(String::new, |error| error.to_string());
    assert!(message.contains("missing duplicate pairs"), "{message}");
  }
}
