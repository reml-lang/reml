use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use unicode_segmentation::{Graphemes, UnicodeSegmentation, UNICODE_VERSION};
use unicode_width::UnicodeWidthStr;

use serde_json::{json, Map as JsonMap, Value};

/// Local compatibility version of the offset cache.
const CACHE_VERSION: u32 = 1;
/// Unicode data version used to validate cached offsets.
const UNICODE_VERSION_TUPLE: (u8, u8, u8) = (
    UNICODE_VERSION.0 as u8,
    UNICODE_VERSION.1 as u8,
    UNICODE_VERSION.2 as u8,
);
/// Number of script buckets used for statistics.
const SCRIPT_BUCKETS: usize = 6;

/// Version used to check offset cache compatibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IndexCacheVersion {
    cache_version: u32,
    unicode_version: (u8, u8, u8),
}

impl IndexCacheVersion {
    /// Builds the current cache version.
    fn current() -> Self {
        Self {
            cache_version: CACHE_VERSION,
            unicode_version: UNICODE_VERSION_TUPLE,
        }
    }

    /// Checks whether this matches the current version.
    fn matches(&self) -> bool {
        self.cache_version == CACHE_VERSION && self.unicode_version == UNICODE_VERSION_TUPLE
    }
}

/// Identifier combining the cache generation and version.
#[derive(Debug, Clone, Copy)]
struct IndexCacheGeneration {
    id: u32,
    version: IndexCacheVersion,
}

impl IndexCacheGeneration {
    /// Combines a new generation ID with the current version.
    fn new(id: u32) -> Self {
        Self {
            id,
            version: IndexCacheVersion::current(),
        }
    }
}

/// Result of a cache lookup.
enum CacheLookup {
    /// The cache contained the offsets.
    Hit {
        offsets: Arc<Vec<usize>>,
        generation: IndexCacheGeneration,
    },
    /// The Unicode version mismatch invalidated the entry.
    VersionMismatch,
    /// No entry was found.
    Miss,
}

/// Coarse Unicode script and character categories.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{ScriptCategory, clusters_for};
///
/// let input = "\u{304b}\u{306a}A";
/// let seq = clusters_for(input);
/// let script = seq.get(0).unwrap().script();
/// assert_eq!(script, ScriptCategory::Kana);
/// ```
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScriptCategory {
    /// Latin script.
    Latin = 0,
    /// Han ideographs.
    Han = 1,
    /// Kana, including hiragana and katakana.
    Kana = 2,
    /// Arabic script.
    Arabic = 3,
    /// Emoji.
    Emoji = 4,
    /// Other characters.
    Other = 5,
}

impl ScriptCategory {
    /// All categories.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::ScriptCategory;
    ///
    /// assert!(ScriptCategory::ALL.contains(&ScriptCategory::Latin));
    /// ```
    pub const ALL: [ScriptCategory; SCRIPT_BUCKETS] = [
        ScriptCategory::Latin,
        ScriptCategory::Han,
        ScriptCategory::Kana,
        ScriptCategory::Arabic,
        ScriptCategory::Emoji,
        ScriptCategory::Other,
    ];

    /// Converts the category to a bucket index.
    fn as_index(self) -> usize {
        self as usize
    }

    /// Gets the category for a bucket index.
    fn from_index(index: usize) -> ScriptCategory {
        ScriptCategory::ALL
            .get(index)
            .copied()
            .unwrap_or(ScriptCategory::Other)
    }

    /// Returns the text direction category.
    fn direction(self) -> TextDirection {
        match self {
            ScriptCategory::Arabic => TextDirection::RightToLeft,
            ScriptCategory::Emoji => TextDirection::Neutral,
            _ => TextDirection::LeftToRight,
        }
    }

    /// Returns the category label.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::ScriptCategory;
    ///
    /// assert_eq!(ScriptCategory::Latin.label(), "latin");
    /// ```
    pub fn label(self) -> &'static str {
        match self {
            ScriptCategory::Latin => "latin",
            ScriptCategory::Han => "han",
            ScriptCategory::Kana => "kana",
            ScriptCategory::Arabic => "arabic",
            ScriptCategory::Emoji => "emoji",
            ScriptCategory::Other => "other",
        }
    }
}

impl Default for ScriptCategory {
    /// Defaults to `Other`.
    fn default() -> Self {
        ScriptCategory::Other
    }
}

/// Text direction.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{TextDirection, clusters_for};
///
/// let input = "ا";
/// let seq = clusters_for(input);
/// assert_eq!(seq.get(0).unwrap().direction(), TextDirection::RightToLeft);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextDirection {
    /// Left to right.
    LeftToRight,
    /// Right to left.
    RightToLeft,
    /// Neutral.
    Neutral,
}

/// Script statistics.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{clusters_for, ScriptCategory};
///
/// let stats = clusters_for("\u{304b}\u{306a}A").stats();
/// assert_eq!(stats.scripts.primary, ScriptCategory::Kana);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ScriptStats {
    /// Most common script category.
    pub primary: ScriptCategory,
    /// Proportion of the primary script.
    pub primary_ratio: f64,
    /// Proportion of clusters outside the primary script category.
    pub mix_ratio: f64,
}

impl Default for ScriptStats {
    /// Initializes the primary script to `Other`.
    fn default() -> Self {
        ScriptStats {
            primary: ScriptCategory::Other,
            primary_ratio: 0.0,
            mix_ratio: 0.0,
        }
    }
}

/// Text direction statistics.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{clusters_for};
///
/// let stats = clusters_for("ا").stats();
/// assert!(stats.direction.rtl_ratio > 0.0);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct DirectionStats {
    /// Proportion of right-to-left clusters.
    pub rtl_ratio: f64,
}

impl Default for DirectionStats {
    /// Initializes the right-to-left ratio to zero.
    fn default() -> Self {
        DirectionStats { rtl_ratio: 0.0 }
    }
}

/// Histogram of script categories.
#[derive(Default)]
struct ScriptHistogram {
    counts: [usize; SCRIPT_BUCKETS],
}

impl ScriptHistogram {
    /// Increments the count of the given category.
    fn record(&mut self, script: ScriptCategory) {
        self.counts[script.as_index()] += 1;
    }

    /// Returns the most common category and its count.
    fn primary(&self) -> (ScriptCategory, usize) {
        let mut best_script = ScriptCategory::Other;
        let mut best_count = 0usize;
        for (idx, &count) in self.counts.iter().enumerate() {
            if count > best_count {
                best_count = count;
                best_script = ScriptCategory::from_index(idx);
            }
        }
        (best_script, best_count)
    }
}

#[derive(Default)]
struct IndexCacheStore {
    entries: HashMap<u64, CacheEntry>,
}

/// Cached offset entry.
struct CacheEntry {
    len: usize,
    hash: u64,
    offsets: Arc<Vec<usize>>,
    generation: IndexCacheGeneration,
}

/// Shared cache handle.
static INDEX_CACHE: OnceLock<Mutex<IndexCacheStore>> = OnceLock::new();
/// Monotonically increasing cache generation counter.
static CACHE_GENERATION: AtomicU32 = AtomicU32::new(0);

/// Gets a reference to the global cache.
fn cache_handle() -> &'static Mutex<IndexCacheStore> {
    INDEX_CACHE.get_or_init(|| Mutex::new(IndexCacheStore::default()))
}

/// Information about a grapheme cluster.
///
/// Exposes the display width, script, and direction of clusters produced by [`clusters_for`].
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{clusters_for};
///
/// let input = "A";
/// let seq = clusters_for(input);
/// let grapheme = seq.get(0).unwrap();
/// assert_eq!(grapheme.as_str(), "A");
/// ```
#[derive(Debug, Clone)]
pub struct Grapheme {
    cluster: String,
    display_width: usize,
    byte_len: usize,
    is_emoji: bool,
    script: ScriptCategory,
    direction: TextDirection,
}

impl Grapheme {
    /// Returns the grapheme text.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A";
    /// let seq = clusters_for(input);
    /// let grapheme = seq.get(0).unwrap();
    /// assert_eq!(grapheme.as_str(), "A");
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned text borrows from the internal buffer for the lifetime of the borrow of `self`.
    pub fn as_str(&self) -> &str {
        &self.cluster
    }

    /// Returns the display width.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A";
    /// let seq = clusters_for(input);
    /// let grapheme = seq.get(0).unwrap();
    /// assert_eq!(grapheme.display_width(), 1);
    /// ```
    pub fn display_width(&self) -> usize {
        self.display_width
    }

    /// Returns whether the cluster is an emoji.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "🙂";
    /// let seq = clusters_for(input);
    /// let grapheme = seq.get(0).unwrap();
    /// assert!(grapheme.is_emoji());
    /// ```
    pub fn is_emoji(&self) -> bool {
        self.is_emoji
    }

    /// Returns the byte length.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A";
    /// let seq = clusters_for(input);
    /// let grapheme = seq.get(0).unwrap();
    /// assert_eq!(grapheme.byte_len(), 1);
    /// ```
    pub fn byte_len(&self) -> usize {
        self.byte_len
    }

    /// Returns the script category.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for, ScriptCategory};
    ///
    /// let input = "\u{304b}\u{306a}";
    /// let seq = clusters_for(input);
    /// let grapheme = seq.get(0).unwrap();
    /// assert_eq!(grapheme.script(), ScriptCategory::Kana);
    /// ```
    pub fn script(&self) -> ScriptCategory {
        self.script
    }

    /// Returns the text direction.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for, TextDirection};
    ///
    /// let input = "ا";
    /// let seq = clusters_for(input);
    /// let grapheme = seq.get(0).unwrap();
    /// assert_eq!(grapheme.direction(), TextDirection::RightToLeft);
    /// ```
    pub fn direction(&self) -> TextDirection {
        self.direction
    }
}

/// Sequence of `GraphemeCluster` values with cached offsets.
///
/// Stores UTF-8 byte offsets for index lookups and statistics.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{clusters_for};
///
/// let input = "A🙂";
/// let seq = clusters_for(input);
/// assert_eq!(seq.len(), 2);
/// assert_eq!(seq.byte_offsets(), &[0, 1]);
/// ```
#[derive(Debug, Clone)]
pub struct GraphemeSeq {
    clusters: Vec<Grapheme>,
    byte_offsets: Arc<Vec<usize>>,
    total_bytes: usize,
    cache_hits: usize,
    cache_miss: usize,
    cache_generation: u32,
    cache_version: u32,
    unicode_version: (u8, u8, u8),
    version_mismatch_evictions: usize,
}

impl GraphemeSeq {
    /// Returns the grapheme slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.clusters().len(), 2);
    /// ```
    pub fn clusters(&self) -> &[Grapheme] {
        &self.clusters
    }

    /// Returns the start byte offsets.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.byte_offsets(), &[0, 1]);
    /// ```
    pub fn byte_offsets(&self) -> &[usize] {
        self.byte_offsets.as_ref().as_slice()
    }

    /// Returns the number of graphemes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.len(), 2);
    /// ```
    pub fn len(&self) -> usize {
        self.clusters.len()
    }

    /// Whether the collection is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "";
    /// let seq = clusters_for(input);
    /// assert!(seq.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.clusters.is_empty()
    }

    /// Iterates over the graphemes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "ab";
    /// let seq = clusters_for(input);
    /// let mut iter = seq.iter();
    /// assert_eq!(iter.next().map(|g| g.as_str()), Some("a"));
    /// assert_eq!(iter.next_back().map(|g| g.as_str()), Some("b"));
    /// ```
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &Grapheme> + ExactSizeIterator + '_ {
        self.clusters.iter()
    }

    /// Returns the grapheme at the given index.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.get(1).map(|g| g.as_str()), Some("🙂"));
    /// ```
    pub fn get(&self, index: usize) -> Option<&Grapheme> {
        self.clusters.get(index)
    }

    /// Returns the total number of bytes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.total_bytes(), "A🙂".len());
    /// ```
    pub fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Returns the start byte offset at the given index.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.byte_offset_at(1), Some(1));
    /// ```
    pub fn byte_offset_at(&self, index: usize) -> Option<usize> {
        self.byte_offsets.get(index).copied()
    }

    /// Finds the grapheme index for a byte offset.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.grapheme_index_for_byte(1), Some(1));
    /// ```
    pub fn grapheme_index_for_byte(&self, byte_offset: usize) -> Option<usize> {
        self.byte_offsets.binary_search(&byte_offset).ok()
    }

    /// Returns the grapheme containing the byte offset.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert_eq!(seq.grapheme_at_byte_offset(1).map(|g| g.as_str()), Some("🙂"));
    /// ```
    pub fn grapheme_at_byte_offset(&self, byte_offset: usize) -> Option<&Grapheme> {
        if byte_offset >= self.total_bytes {
            return None;
        }
        match self.byte_offsets.binary_search(&byte_offset) {
            Ok(index) => self.clusters.get(index),
            Err(0) => None,
            Err(pos) => self.clusters.get(pos - 1),
        }
    }

    /// Returns the total display width.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for};
    ///
    /// let input = "A🙂";
    /// let seq = clusters_for(input);
    /// assert!(seq.total_display_width() >= 2);
    /// ```
    pub fn total_display_width(&self) -> usize {
        self.clusters.iter().map(|g| g.display_width()).sum()
    }

    /// Computes grapheme statistics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_text_core::grapheme::{clusters_for, ScriptCategory};
    ///
    /// let input = "\u{304b}\u{306a}A";
    /// let seq = clusters_for(input);
    /// let stats = seq.stats();
    /// assert_eq!(stats.scripts.primary, ScriptCategory::Kana);
    /// ```
    pub fn stats(&self) -> GraphemeStats {
        let total_display_width = self.total_display_width();
        let emoji_clusters = self.clusters.iter().filter(|g| g.is_emoji()).count();
        let grapheme_count = self.clusters.len();
        let mut script_hist = ScriptHistogram::default();
        let mut rtl_clusters = 0usize;
        for cluster in &self.clusters {
            script_hist.record(cluster.script());
            if cluster.direction() == TextDirection::RightToLeft {
                rtl_clusters += 1;
            }
        }
        let (primary_script, primary_count) = script_hist.primary();
        let script_stats = if grapheme_count == 0 {
            ScriptStats::default()
        } else {
            let primary_ratio = primary_count as f64 / grapheme_count as f64;
            ScriptStats {
                primary: primary_script,
                primary_ratio,
                mix_ratio: (1.0 - primary_ratio).max(0.0),
            }
        };
        let direction = if grapheme_count == 0 {
            DirectionStats::default()
        } else {
            DirectionStats {
                rtl_ratio: rtl_clusters as f64 / grapheme_count as f64,
            }
        };
        GraphemeStats {
            grapheme_count,
            total_bytes: self.total_bytes,
            total_display_width,
            avg_width: if grapheme_count == 0 {
                0.0
            } else {
                total_display_width as f64 / grapheme_count as f64
            },
            emoji_ratio: if grapheme_count == 0 {
                0.0
            } else {
                emoji_clusters as f64 / grapheme_count as f64
            },
            scripts: script_stats,
            direction,
            cache_hits: self.cache_hits,
            cache_miss: self.cache_miss,
            cache_generation: self.cache_generation,
            cache_version: self.cache_version,
            unicode_version: format_unicode_version(self.unicode_version),
            version_mismatch_evictions: self.version_mismatch_evictions,
        }
    }
}

impl IntoIterator for GraphemeSeq {
    type Item = Grapheme;
    type IntoIter = std::vec::IntoIter<Grapheme>;

    fn into_iter(self) -> Self::IntoIter {
        self.clusters.into_iter()
    }
}

impl<'a> IntoIterator for &'a GraphemeSeq {
    type Item = &'a Grapheme;
    type IntoIter = std::slice::Iter<'a, Grapheme>;

    fn into_iter(self) -> Self::IntoIter {
        self.clusters.iter()
    }
}

/// Grapheme statistics used by `log_grapheme_stats`.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{clusters_for};
///
/// let stats = clusters_for("A🙂").stats();
/// assert_eq!(stats.grapheme_count, 2);
/// ```
///
/// # Notes
///
/// - The statistics come from `clusters_for` measurements.
#[derive(Debug, Clone)]
pub struct GraphemeStats {
    /// Number of graphemes.
    pub grapheme_count: usize,
    /// Total bytes.
    pub total_bytes: usize,
    /// Total display width.
    pub total_display_width: usize,
    /// Average display width.
    pub avg_width: f64,
    /// Proportion of emoji clusters.
    pub emoji_ratio: f64,
    /// Script statistics.
    pub scripts: ScriptStats,
    /// Text direction statistics.
    pub direction: DirectionStats,
    /// Cache hits.
    pub cache_hits: usize,
    /// Cache misses.
    pub cache_miss: usize,
    /// Cache generation ID.
    pub cache_generation: u32,
    /// Cache version.
    pub cache_version: u32,
    /// Unicode version string.
    pub unicode_version: String,
    /// Number of entries discarded because of a version mismatch.
    pub version_mismatch_evictions: usize,
}

/// Flattened representation for the public read-only Reml `GraphemeStats` record.
///
/// Projects internal `ScriptStats` and `DirectionStats` into stable
/// labels and ratios. Counts use `u64`, corresponding to Reml `UInt`.
#[derive(Debug, Clone, PartialEq)]
pub struct GraphemeStatsRecord {
    pub grapheme_count: u64,
    pub total_bytes: u64,
    pub total_display_width: u64,
    pub avg_width: f64,
    pub emoji_ratio: f64,
    pub primary_script: String,
    pub primary_ratio: f64,
    pub script_mix_ratio: f64,
    pub rtl_ratio: f64,
    pub cache_hits: u64,
    pub cache_miss: u64,
    pub cache_generation: u64,
    pub cache_version: u64,
    pub unicode_version: String,
    pub version_mismatch_evictions: u64,
}

impl GraphemeStats {
    /// Flattens all information into the public read-only record.
    pub fn to_public_record(&self) -> GraphemeStatsRecord {
        let uint = |value: usize| {
            u64::try_from(value).expect("usize grapheme statistic must fit Reml UInt")
        };
        GraphemeStatsRecord {
            grapheme_count: uint(self.grapheme_count),
            total_bytes: uint(self.total_bytes),
            total_display_width: uint(self.total_display_width),
            avg_width: self.avg_width,
            emoji_ratio: self.emoji_ratio,
            primary_script: self.scripts.primary.label().to_string(),
            primary_ratio: self.scripts.primary_ratio,
            script_mix_ratio: self.scripts.mix_ratio,
            rtl_ratio: self.direction.rtl_ratio,
            cache_hits: uint(self.cache_hits),
            cache_miss: uint(self.cache_miss),
            cache_generation: u64::from(self.cache_generation),
            cache_version: u64::from(self.cache_version),
            unicode_version: self.unicode_version.clone(),
            version_mismatch_evictions: uint(self.version_mismatch_evictions),
        }
    }
}

/// 文字列を拡張書記素クラスタへ分割し、元のバイト位置を保存する。
pub fn clusters_for(source: &str) -> GraphemeSeq {
    let bytes = source.as_bytes();

    let mut version_mismatch_evictions = 0usize;
    let (clusters, offsets, cache_hits, cache_miss, cache_generation) =
        match fetch_cached_offsets(bytes) {
            CacheLookup::Hit {
                offsets,
                generation,
            } => {
                let clusters = build_clusters_from_offsets(source, offsets.as_ref());
                let hit_count = offsets.len();
                (clusters, offsets, hit_count, 0, generation)
            }
            CacheLookup::VersionMismatch => {
                version_mismatch_evictions = 1;
                let (clusters, offsets, generation) = build_and_store_offsets(source, bytes);
                let cache_miss = clusters.len();
                (clusters, offsets, 0, cache_miss, generation)
            }
            CacheLookup::Miss => {
                let (clusters, offsets, generation) = build_and_store_offsets(source, bytes);
                let cache_miss = clusters.len();
                (clusters, offsets, 0, cache_miss, generation)
            }
        };

    GraphemeSeq {
        clusters,
        byte_offsets: offsets,
        total_bytes: source.len(),
        cache_hits,
        cache_miss,
        cache_generation: cache_generation.id,
        cache_version: cache_generation.version.cache_version,
        unicode_version: cache_generation.version.unicode_version,
        version_mismatch_evictions,
    }
}

/// Checks whether the text contains a likely emoji sequence.
fn contains_emoji(cluster: &str) -> bool {
    cluster.chars().any(|ch| {
        let code = ch as u32;
        (0x1F1E6..=0x1F1FF).contains(&code) // Regional indicators
      || (0x1F300..=0x1FAFF).contains(&code)
      || ch == '\u{200D}' // ZWJ joins emoji family sequences
    })
}

/// Detects the representative script category for a cluster.
fn detect_script(cluster: &str, is_emoji: bool) -> ScriptCategory {
    if is_emoji {
        return ScriptCategory::Emoji;
    }
    for ch in cluster.chars() {
        if let Some(script) = classify_scalar(ch) {
            return script;
        }
    }
    ScriptCategory::Other
}

/// Classifies the script of a single Unicode scalar value.
fn classify_scalar(ch: char) -> Option<ScriptCategory> {
    let code = ch as u32;
    if is_latin_scalar(code) {
        Some(ScriptCategory::Latin)
    } else if is_kana_scalar(code) {
        Some(ScriptCategory::Kana)
    } else if is_han_scalar(code) {
        Some(ScriptCategory::Han)
    } else if is_arabic_scalar(code) {
        Some(ScriptCategory::Arabic)
    } else {
        None
    }
}

/// Checks whether a scalar belongs to the Latin script.
fn is_latin_scalar(code: u32) -> bool {
    (0x0041..=0x02AF).contains(&code)
        || (0x0030..=0x0039).contains(&code)
        || (0x1E00..=0x1EFF).contains(&code)
        || (0x2C60..=0x2C7F).contains(&code)
        || (0xA720..=0xA7FF).contains(&code)
}

/// Checks whether a scalar is hiragana or katakana.
fn is_kana_scalar(code: u32) -> bool {
    (0x3040..=0x30FF).contains(&code)
        || (0x31F0..=0x31FF).contains(&code)
        || (0xFF66..=0xFF9F).contains(&code)
}

/// Checks whether a scalar is a Han ideograph.
fn is_han_scalar(code: u32) -> bool {
    (0x3400..=0x9FFF).contains(&code)
        || (0xF900..=0xFAFF).contains(&code)
        || (0x20000..=0x2CEAF).contains(&code)
}

/// Checks whether a scalar belongs to the Arabic script.
fn is_arabic_scalar(code: u32) -> bool {
    (0x0600..=0x077F).contains(&code)
        || (0x08A0..=0x08FF).contains(&code)
        || (0xFB50..=0xFDFF).contains(&code)
        || (0xFE70..=0xFEFF).contains(&code)
}

/// Wrapper for iterating over grapheme clusters in a `Str`.
///
/// 書記素を必要な分だけ取り出す。
///
/// # Examples
///
/// ```rust,ignore
/// use reml_text_core::grapheme::{GraphemeIter};
///
/// let text = Str::from("ab");
/// let mut iter = GraphemeIter::new(text.as_str());
/// assert_eq!(iter.next(), Some("a"));
/// ```
pub struct GraphemeIter<'a> {
    inner: Graphemes<'a>,
}

impl<'a> GraphemeIter<'a> {
    /// Builds a grapheme iterator from a string.
    pub fn new(source: &'a str) -> Self {
        Self {
            inner: source.graphemes(true),
        }
    }
}

impl<'a> Iterator for GraphemeIter<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }
}

/// Builds clusters and their start byte offsets.
fn build_clusters_with_offsets(source: &str) -> (Vec<Grapheme>, Vec<usize>) {
    let mut clusters = Vec::new();
    let mut offsets = Vec::new();
    for (offset, cluster) in source.grapheme_indices(true) {
        offsets.push(offset);
        clusters.push(make_grapheme(cluster));
    }
    (clusters, offsets)
}

/// Rebuilds clusters from existing byte offsets.
fn build_clusters_from_offsets(source: &str, offsets: &[usize]) -> Vec<Grapheme> {
    let mut clusters = Vec::with_capacity(offsets.len());
    for (index, start) in offsets.iter().enumerate() {
        let end = offsets.get(index + 1).copied().unwrap_or(source.len());
        if *start > end || end > source.len() {
            continue;
        }
        let cluster = &source[*start..end];
        clusters.push(make_grapheme(cluster));
    }
    clusters
}

/// Builds the clusters and caches their byte offsets.
fn build_and_store_offsets(
    source: &str,
    bytes: &[u8],
) -> (Vec<Grapheme>, Arc<Vec<usize>>, IndexCacheGeneration) {
    let (clusters, offsets_vec) = build_clusters_with_offsets(source);
    let offsets_arc = Arc::new(offsets_vec);
    let generation = store_cached_offsets(bytes, offsets_arc.clone());
    (clusters, offsets_arc, generation)
}

/// Converts one cluster to a `Grapheme`.
fn make_grapheme(cluster: &str) -> Grapheme {
    let display_width = UnicodeWidthStr::width(cluster).max(1);
    let is_emoji = contains_emoji(cluster);
    let script = detect_script(cluster, is_emoji);
    Grapheme {
        cluster: cluster.to_owned(),
        display_width,
        byte_len: cluster.len(),
        is_emoji,
        script,
        direction: script.direction(),
    }
}

/// Formats the Unicode version as a string.
fn format_unicode_version(version: (u8, u8, u8)) -> String {
    format!("{}.{}.{}", version.0, version.1, version.2)
}

/// Looks up offsets in the cache.
fn fetch_cached_offsets(bytes: &[u8]) -> CacheLookup {
    let hash = hash_bytes(bytes);
    let cache = cache_handle();
    if let Ok(store) = cache.lock() {
        if let Some(entry) = store.entries.get(&hash) {
            if entry.len == bytes.len() && entry.hash == hash {
                if entry.generation.version.matches() {
                    return CacheLookup::Hit {
                        offsets: entry.offsets.clone(),
                        generation: entry.generation,
                    };
                } else {
                    return CacheLookup::VersionMismatch;
                }
            }
        }
    }
    CacheLookup::Miss
}

/// Caches the offsets and returns the generation ID.
fn store_cached_offsets(bytes: &[u8], offsets: Arc<Vec<usize>>) -> IndexCacheGeneration {
    let hash = hash_bytes(bytes);
    let next_id = CACHE_GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let generation = IndexCacheGeneration::new(next_id);
    let entry = CacheEntry {
        len: bytes.len(),
        hash,
        offsets,
        generation,
    };
    let cache = cache_handle();
    if let Ok(mut guard) = cache.lock() {
        guard.entries.insert(hash, entry);
    }
    generation
}

/// Hashes the input bytes.
fn hash_bytes(bytes: &[u8]) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    let mut hasher = DefaultHasher::new();
    hasher.write_u64(bytes.len() as u64);
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// Clears the cache to keep test results independent.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::clear_grapheme_cache_for_tests;
///
/// clear_grapheme_cache_for_tests();
/// ```
///
/// # Notes
///
/// - Use only for test isolation.
pub fn clear_grapheme_cache_for_tests() {
    if let Ok(mut guard) = cache_handle().lock() {
        guard.entries.clear();
    }
    CACHE_GENERATION.store(0, Ordering::Relaxed);
}

/// Builds `text.grapheme_stats` metadata from grapheme statistics.
///
/// The returned `JsonMap` is a fragment of audit metadata.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{clusters_for, grapheme_stats_metadata};
///
/// let stats = clusters_for("A🙂").stats();
/// let metadata = grapheme_stats_metadata(&stats);
/// assert_eq!(metadata.get("length").and_then(|value| value.as_u64()), Some(2));
/// ```
///
/// # Notes
///
/// - The caller owns the returned `JsonMap`.
/// - Copies the needed values from `stats` without retaining an input borrow.
pub fn grapheme_stats_metadata(stats: &GraphemeStats) -> JsonMap<String, Value> {
    let public = stats.to_public_record();
    let mut info = JsonMap::new();
    info.insert("length".into(), json!(public.grapheme_count));
    info.insert("bytes".into(), json!(public.total_bytes));
    info.insert(
        "total_display_width".into(),
        json!(public.total_display_width),
    );
    info.insert("avg_width".into(), json!(public.avg_width));
    info.insert("emoji_ratio".into(), json!(public.emoji_ratio));
    info.insert(
        "primary_script".into(),
        Value::String(public.primary_script.clone()),
    );
    info.insert("primary_ratio".into(), json!(public.primary_ratio));
    info.insert("script_mix_ratio".into(), json!(public.script_mix_ratio));
    info.insert("rtl_ratio".into(), json!(public.rtl_ratio));
    info.insert("cache_hits".into(), json!(public.cache_hits));
    info.insert("cache_miss".into(), json!(public.cache_miss));
    info.insert("cache_generation".into(), json!(public.cache_generation));
    info.insert("cache_version".into(), json!(public.cache_version));
    info.insert(
        "version_mismatch_evictions".into(),
        json!(public.version_mismatch_evictions),
    );
    info.insert(
        "unicode_version".into(),
        Value::String(public.unicode_version.clone()),
    );
    info.insert("version".into(), Value::String(public.unicode_version));
    let denominator = (public.cache_hits + public.cache_miss) as f64;
    if denominator > 0.0 {
        info.insert(
            "cache_hit_ratio".into(),
            json!(public.cache_hits as f64 / denominator),
        );
    }
    info
}

/// Inserts statistics into `AuditEnvelope.metadata["text.grapheme_stats"]`.
///
/// # Examples
///
/// ```
/// use reml_text_core::grapheme::{clusters_for, insert_grapheme_stats_metadata};
/// use serde_json::{Map as JsonMap, Value};
///
/// let stats = clusters_for("Reml").stats();
/// let mut metadata = JsonMap::<String, Value>::new();
/// insert_grapheme_stats_metadata(&mut metadata, &stats);
/// assert!(metadata.contains_key("text.grapheme_stats"));
/// ```
///
/// # Notes
///
/// - Updates the borrowed `metadata` map and retains its other entries.
/// - Replaces an existing key with the same name.
pub fn insert_grapheme_stats_metadata(
    metadata: &mut JsonMap<String, Value>,
    stats: &GraphemeStats,
) {
    metadata.insert(
        "text.grapheme_stats".into(),
        Value::Object(grapheme_stats_metadata(stats)),
    );
}
