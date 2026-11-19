//! PDH (Performance Data Helper) readings of this computer (ARCHITECTURE §13.1): per-core CPU, network rates and
//! page-file use, the figures that `GetSystemTimes` and `GlobalMemoryStatusEx` ([`super::local`]) cannot give.
//!
//! One [`PdhSampler`] owns ONE query with four counters, added by their English names (`PdhAddEnglishCounterW`: the
//! counter names of a non-English Windows are localised, these are not):
//!
//! | reading | counter |
//! |---|---|
//! | `per_core` | `\Processor(*)\% Processor Time` |
//! | `net_rx_bps` | `\Network Interface(*)\Bytes Received/sec` |
//! | `net_tx_bps` | `\Network Interface(*)\Bytes Sent/sec` |
//! | `page_file_pct` | `\Paging File(_Total)\% Usage` |
//!
//! **The network rates are PDH's own.** The two `/sec` counters are rates that PDH computes from the last two
//! [`PdhSampler::collect`] calls (it keeps the raw counters and its own clock and copes with a counter that resets);
//! this module only adds the adapters up. The other way, reading cumulative byte counters and dividing by our own
//! clock, would redo what PDH already does.
//!
//! The arithmetic is pure and tested without the OS, the buffer reader is tested on a hand-built PDH buffer, and only
//! `os` talks to PDH; off Windows it finds nothing, so the crate still compiles.
//!
//! Known limits (believed, not measured on this 12-processor machine):
//! - More than 64 logical processors span processor groups; the `Processor` object reports only the first group, so
//!   `per_core` is then shorter than the machine. `\Processor Information(*)` (instance names like `0,3`) would
//!   cover them, when such a machine matters.
//! - Traffic that crosses a virtual switch (WSL, Hyper-V), when the switch shows up as an adapter, is counted on the
//!   virtual adapter AND on the physical one, so the sum over adapters can count it twice. On this machine PDH lists
//!   only the two physical adapters.

/// One reading from [`PdhSampler::collect`]. A counter that failed leaves its own field empty (`per_core`) or `None`;
/// the others keep their figures.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PdhReading {
    /// Percent busy (0..=100) of each logical processor; index = processor number. Empty when the counter failed or
    /// a processor had no figure.
    pub per_core: Vec<f32>,
    /// Bytes per second received, summed over the adapters (loopback, ISATAP and Teredo left out) and averaged over
    /// the time between the last two collects. `Some(0)` is an idle machine, `None` a counter that failed.
    pub net_rx_bps: Option<u64>,
    /// Bytes per second sent; same rules as `net_rx_bps`.
    pub net_tx_bps: Option<u64>,
    /// Page file in use now, 0..=100 percent (`\Paging File(_Total)\% Usage`). `Sample.swap_used_mb` of M11-T01 is only
    /// an upper estimate; the real figure is `swap_total_mb * page_file_pct / 100` (M11-T04 does that).
    pub page_file_pct: Option<f32>,
}

/// One PDH query that reads the figures of [`PdhReading`].
///
/// Call [`collect`](Self::collect) on a steady timer (M11-T04: every 5 s): a rate is the average over the time between
/// two calls, and the first call after [`open`](Self::open) only sets the baseline.
///
/// **Threads.** It is neither `Send` nor `Sync`: it holds raw PDH handles (`*mut c_void`), so the compiler derives
/// neither, and no `unsafe impl` adds one, because nothing here proves that PDH takes a query on another thread than
/// the one that opened it. Create it on the thread that uses it (M11-T04: inside the sampler thread) and keep it there.
pub struct PdhSampler {
    query: Option<os::Query>,
}

impl PdhSampler {
    /// Opens the query and adds the counters. It never fails: when PDH does not open (or off Windows) the sampler has
    /// no query and [`collect`](Self::collect) returns `None` every time; build a new sampler to try again. A counter
    /// that cannot be added (no page file, say) only leaves its own reading empty.
    pub fn open() -> Self {
        Self {
            query: os::Query::open(),
        }
    }

    /// Reads every counter now. `None` for the first call after `open` (the baseline), when there is no query, and
    /// when PDH cannot collect; the next tick tries again. Makes a few PDH calls and some small allocations: a few
    /// milliseconds of wall time (2.7 ms median over 30 calls on this machine).
    ///
    /// Keep the calls well apart. Two collects a millisecond apart still return valid figures, but meaningless ones
    /// (measured here: every processor at 100 %, network rates jumping tenfold between calls).
    pub fn collect(&mut self) -> Option<PdhReading> {
        let raw = self.query.as_mut()?.collect()?;
        Some(PdhReading {
            per_core: raw.cpu.map(|i| per_core_from(&i)).unwrap_or_default(),
            net_rx_bps: raw.rx.map(|i| sum_net_rates(&i)),
            net_tx_bps: raw.tx.map(|i| sum_net_rates(&i)),
            page_file_pct: raw.page.and_then(|i| page_file_pct_from(&i)),
        })
    }
}

/// `(instance name, value)` of every instance of one counter; a value PDH could not give is NaN.
type Items = Vec<(String, f64)>;

/// What one collect read, counter by counter; `None` is a counter that gave nothing.
struct Raw {
    cpu: Option<Items>,
    rx: Option<Items>,
    tx: Option<Items>,
    page: Option<Items>,
}

/// A percentage as `f32`, pulled into 0..=100; NaN is 0.
fn pct(v: f64) -> f32 {
    if v.is_nan() {
        0.0
    } else {
        v.clamp(0.0, 100.0) as f32
    }
}

/// The processor number in an instance name of `\Processor(*)`: digits only. `_Total` is no processor, and neither is
/// the `group,number` form of a machine with more than 64 logical processors (not handled, see the module docs).
fn core_number(name: &str) -> Option<u32> {
    // ponytail: more than 64 processors are not handled; `\Processor Information(*)` and `group,number` names would be.
    // `parse` alone would take "+2" too
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    name.parse().ok()
}

/// The percents of `\Processor(*)` in processor order, `_Total` dropped. PDH lists instances as text, where "10" sorts
/// before "2"; this sorts by number. Empty when a processor has no figure: one missing bar would shift the others.
fn per_core_from(items: &[(String, f64)]) -> Vec<f32> {
    let mut cores: Vec<(u32, f64)> = items
        .iter()
        .filter_map(|(name, v)| Some((core_number(name)?, *v)))
        .collect();
    if cores.iter().any(|&(_, v)| v.is_nan()) {
        return Vec::new();
    }
    cores.sort_by_key(|&(n, _)| n);
    cores.into_iter().map(|(_, v)| pct(v)).collect()
}

/// Instance names (a case-insensitive part of the name) that are no real adapter: the loopback, and the IPv6
/// transition tunnels ISATAP and Teredo, which carry bytes that the physical adapter counts too.
const PSEUDO_ADAPTERS: [&str; 3] = ["loopback", "isatap", "teredo"];

fn is_pseudo_adapter(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    PSEUDO_ADAPTERS.iter().any(|p| name.contains(p))
}

/// The bytes per second of `\Network Interface(*)\Bytes ... /sec` (the value of each adapter, as PDH computed it) as
/// one figure: the adapters added up, pseudo adapters left out, rounded once at the end. A negative, NaN or infinite
/// rate counts as 0.
fn sum_net_rates(items: &[(String, f64)]) -> u64 {
    let total: f64 = items
        .iter()
        .filter(|(name, _)| !is_pseudo_adapter(name))
        .map(|&(_, v)| v)
        .filter(|v| v.is_finite() && *v > 0.0)
        .sum();
    // `as` saturates: the sum is finite and not negative, so this is the rounded total
    total.round() as u64
}

/// The page-file use of `\Paging File(_Total)\% Usage`: the `_Total` instance. `None` when it is missing or had no
/// figure.
fn page_file_pct_from(items: &[(String, f64)]) -> Option<f32> {
    let &(_, v) = items.iter().find(|(name, _)| name == "_Total")?;
    (!v.is_nan()).then(|| pct(v))
}

#[cfg(windows)]
mod os {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Performance::{
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W,
        PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    };

    use super::{Items, Raw};

    const CPU: &str = r"\Processor(*)\% Processor Time";
    const NET_RX: &str = r"\Network Interface(*)\Bytes Received/sec";
    const NET_TX: &str = r"\Network Interface(*)\Bytes Sent/sec";
    const PAGE_FILE: &str = r"\Paging File(_Total)\% Usage";

    // The buffer of `read` is a `Vec<u64>` and `items_from_buffer` views it as items: that needs the item type to be
    // no stricter in alignment than u64.
    const _: () =
        assert!(std::mem::align_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() <= std::mem::align_of::<u64>());

    /// An open PDH query and its counters; `None` for a counter that could not be added.
    pub(super) struct Query {
        query: PDH_HQUERY,
        cpu: Option<PDH_HCOUNTER>,
        rx: Option<PDH_HCOUNTER>,
        tx: Option<PDH_HCOUNTER>,
        page: Option<PDH_HCOUNTER>,
        /// A collect has succeeded, so the next one has a baseline to measure its rates from.
        primed: bool,
    }

    impl Query {
        /// Opens a query on this computer's live counters and adds the four counters. `None` when PDH does not open
        /// or not one counter could be added.
        pub(super) fn open() -> Option<Query> {
            let mut query: PDH_HQUERY = null_mut();
            // SAFETY: a null data source means "this computer, live"; the user-data word is 0; &mut query is a
            // valid, writable out-pointer.
            if unsafe { PdhOpenQueryW(null(), 0, &mut query) } != ERROR_SUCCESS {
                return None;
            }
            // From here `Drop` closes the query on every path, the `None` below included.
            let mut q = Query {
                query,
                cpu: None,
                rx: None,
                tx: None,
                page: None,
                primed: false,
            };
            q.cpu = q.add(CPU);
            q.rx = q.add(NET_RX);
            q.tx = q.add(NET_TX);
            q.page = q.add(PAGE_FILE);
            // a query without one counter would only ever collect nothing
            let any = q.cpu.is_some() || q.rx.is_some() || q.tx.is_some() || q.page.is_some();
            any.then_some(q)
        }

        /// Adds `path`, an English counter path, to the query; `None` when PDH refuses it.
        fn add(&self, path: &str) -> Option<PDH_HCOUNTER> {
            let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
            let mut counter: PDH_HCOUNTER = null_mut();
            // SAFETY: self.query is an open query; wide is NUL-terminated and outlives the call; the user-data word
            // is 0; &mut counter is a valid, writable out-pointer.
            let status =
                unsafe { PdhAddEnglishCounterW(self.query, wide.as_ptr(), 0, &mut counter) };
            (status == ERROR_SUCCESS).then_some(counter)
        }

        /// Collects every counter once and reads them. `None` when PDH cannot collect, and for the first collect
        /// of this query, which only sets the baseline the rates are measured from.
        pub(super) fn collect(&mut self) -> Option<Raw> {
            // SAFETY: self.query is an open query.
            if unsafe { PdhCollectQueryData(self.query) } != ERROR_SUCCESS {
                return None;
            }
            if !std::mem::replace(&mut self.primed, true) {
                return None;
            }
            Some(Raw {
                cpu: self.cpu.and_then(read),
                rx: self.rx.and_then(read),
                tx: self.tx.and_then(read),
                page: self.page.and_then(read),
            })
        }
    }

    impl Drop for Query {
        fn drop(&mut self) {
            // SAFETY: self.query came from a successful PdhOpenQueryW and is closed here, once; the counters die
            // with it and are never used again.
            unsafe { PdhCloseQuery(self.query) };
        }
    }

    /// The most bytes `read` allocates for one counter: 1 MiB holds the items of some 40,000 instances. PDH names the
    /// size it needs, and a wrong figure from it should not become a huge allocation.
    const MAX_ARRAY_BYTES: u32 = 1 << 20;

    /// Every instance of `counter` as `(name, value)`; `None` when PDH cannot give the list.
    fn read(counter: PDH_HCOUNTER) -> Option<Items> {
        // The two-call pattern: a call without a buffer answers PDH_MORE_DATA and the size it needs. An instance
        // that appears between the two calls makes the second one ask again, so the loop is short, not endless.
        let mut buf: Vec<u64> = Vec::new(); // u64 units: the items need 8-byte alignment
        for _ in 0..4 {
            let mut bytes = (buf.len() * 8) as u32;
            let mut count = 0u32;
            let items = if buf.is_empty() {
                null_mut()
            } else {
                buf.as_mut_ptr().cast()
            };
            // SAFETY: counter belongs to a live query; bytes and count are valid, writable out-pointers; items is
            // null while bytes is 0, otherwise the start of buf, which is 8-aligned (Vec<u64>), zeroed and `bytes`
            // long.
            let status = unsafe {
                PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items)
            };
            match status {
                ERROR_SUCCESS => return items_from_buffer(&buf, count as usize),
                PDH_MORE_DATA if bytes <= MAX_ARRAY_BYTES => {
                    buf = vec![0u64; (bytes as usize).div_ceil(8)]
                }
                _ => return None,
            }
        }
        None
    }

    /// The `count` items PDH wrote at the start of `buf`, as `(instance name, value)`.
    ///
    /// `szName` points INTO `buf` (PDH puts the names after the item array), and it is used as a number only: the name
    /// is read from `buf` by index, so a pointer PDH got wrong cannot lead out of the buffer. `None` when the items or
    /// a name do not fit in `buf`. An item whose status is not valid data reads as NaN.
    pub(super) fn items_from_buffer(buf: &[u64], count: usize) -> Option<Items> {
        if count == 0 {
            return Some(Vec::new());
        }
        let item_bytes = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        if count.checked_mul(item_bytes)? > buf.len() * 8 {
            return None;
        }
        // SAFETY: buf is a u64 slice, so it starts 8-aligned, which the item type does not exceed (const assert
        // above); count items of item_bytes lie inside it (checked above); every byte is initialised, and every bit
        // pattern is valid for the item's fields (integers, floats, raw pointers).
        let items = unsafe {
            std::slice::from_raw_parts(buf.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>(), count)
        };
        // SAFETY: the same bytes as UTF-16 units: 4 per u64, u16 needs less alignment than u64, every bit pattern is
        // a valid u16.
        let units =
            unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u16>(), buf.len() * 4) };
        let base = buf.as_ptr() as usize;
        items
            .iter()
            .map(|item| {
                // where the name starts inside buf, in bytes
                let at = (item.szName as usize).checked_sub(base)?;
                if at % 2 != 0 {
                    return None;
                }
                let rest = units.get(at / 2..)?;
                let name = String::from_utf16_lossy(&rest[..rest.iter().position(|&u| u == 0)?]);
                // SAFETY: field read, no union: the status PDH wrote for this item.
                let status = item.FmtValue.CStatus;
                let value = if status == PDH_CSTATUS_VALID_DATA || status == PDH_CSTATUS_NEW_DATA {
                    // SAFETY: union read: the status says the value is valid and the call asked for
                    // PDH_FMT_DOUBLE, so PDH wrote `doubleValue`; any 8 bytes are a valid f64.
                    unsafe { item.FmtValue.Anonymous.doubleValue }
                } else {
                    f64::NAN
                };
                Some((name, value))
            })
            .collect()
    }
}

#[cfg(not(windows))]
mod os {
    use super::Raw;

    /// There is no PDH here: this type has no value, so a sampler never holds a query.
    pub(super) enum Query {}

    impl Query {
        pub(super) fn open() -> Option<Query> {
            None
        }

        pub(super) fn collect(&mut self) -> Option<Raw> {
            match *self {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `(instance name, value)` pairs as a test writes them.
    type Instances<'a> = &'a [(&'a str, f64)];

    fn pairs(list: Instances) -> Items {
        list.iter()
            .map(|&(name, v)| (name.to_string(), v))
            .collect()
    }

    #[test]
    fn per_core_order_numeric() {
        // Each core's value is its own number, so a wrong order shows at once.
        let table: [(&str, Instances, &[f32]); 5] = [
            (
                "already in order",
                &[("0", 0.0), ("1", 1.0), ("2", 2.0)],
                &[0.0, 1.0, 2.0],
            ),
            (
                "10 comes after 9, not after 1",
                &[
                    ("0", 0.0),
                    ("1", 1.0),
                    ("10", 10.0),
                    ("11", 11.0),
                    ("2", 2.0),
                    ("9", 9.0),
                ],
                &[0.0, 1.0, 2.0, 9.0, 10.0, 11.0],
            ),
            (
                "_Total is dropped wherever it is",
                &[("_Total", 77.0), ("1", 1.0), ("0", 0.0)],
                &[0.0, 1.0],
            ),
            (
                "only plain numbers are cores",
                &[
                    ("0", 0.0),
                    ("0,1", 5.0),
                    ("1#1", 5.0),
                    ("+2", 5.0),
                    (" 3", 5.0),
                    ("", 5.0),
                    ("1", 1.0),
                ],
                &[0.0, 1.0],
            ),
            ("nothing", &[], &[]),
        ];
        for (what, items, want) in table {
            assert_eq!(per_core_from(&pairs(items)), want, "{what}");
        }
    }

    #[test]
    fn per_core_values_clamped_or_empty() {
        // a stray value is pulled into 0..=100
        assert_eq!(
            per_core_from(&pairs(&[("0", 120.5), ("1", -3.0), ("2", 42.0)])),
            [100.0, 0.0, 42.0]
        );
        // a core without a figure would shift the bars of the others: no list at all
        assert!(per_core_from(&pairs(&[("0", 1.0), ("1", f64::NAN), ("2", 3.0)])).is_empty());
        // a NaN on a name that is not a core does not matter
        assert_eq!(
            per_core_from(&pairs(&[("_Total", f64::NAN), ("0", 1.0)])),
            [1.0]
        );
    }

    // The plan's test name: the per-adapter values PDH computed, as one figure.
    #[test]
    fn net_rate_from_counters() {
        let table: [(&str, Instances, u64); 8] = [
            (
                "one adapter",
                &[("Intel[R] Ethernet Connection [2] I219-V", 1500.0)],
                1500,
            ),
            (
                "adapters add up",
                &[
                    ("Intel[R] Wi-Fi 6 AX201 160MHz", 1000.0),
                    ("Realtek PCIe GbE Family Controller", 2000.0),
                ],
                3000,
            ),
            ("rounded once, after the sum", &[("a", 0.4), ("b", 0.4)], 1),
            (
                "loopback, isatap and teredo are left out, in any case",
                &[
                    ("Realtek PCIe GbE Family Controller", 100.0),
                    ("Loopback Pseudo-Interface 1", 9_000_000.0),
                    ("isatap.{9C7B1E2A-0000-0000-0000-000000000000}", 700.0),
                    ("ISATAP.{9C7B1E2A-0000-0000-0000-000000000001}", 1.0),
                    ("Teredo Tunneling Pseudo-Interface", 300.0),
                    ("TEREDO", 2.0),
                ],
                100,
            ),
            (
                "negative, NaN and infinite rates count as 0",
                &[
                    ("a", 10.0),
                    ("b", -5.0),
                    ("c", f64::NAN),
                    ("d", f64::INFINITY),
                ],
                10,
            ),
            ("no adapter", &[], 0),
            (
                "only pseudo adapters",
                &[("Loopback Pseudo-Interface 1", 5.0)],
                0,
            ),
            ("an idle adapter", &[("Realtek", 0.0)], 0),
        ];
        for (what, items, want) in table {
            assert_eq!(sum_net_rates(&pairs(items)), want, "{what}");
        }
    }

    /// A buffer shaped like the one PDH fills in: `items` (name, status, value) as an array of
    /// `PDH_FMT_COUNTERVALUE_ITEM_W`, then the NUL-terminated UTF-16 names, each `szName` pointing into the buffer.
    #[cfg(windows)]
    fn pdh_buffer(items: &[(&str, u32, f64)]) -> Vec<u64> {
        use windows_sys::Win32::System::Performance::{
            PDH_FMT_COUNTERVALUE, PDH_FMT_COUNTERVALUE_0, PDH_FMT_COUNTERVALUE_ITEM_W,
        };

        let item_bytes = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let names: Vec<Vec<u16>> = items
            .iter()
            .map(|&(name, ..)| name.encode_utf16().chain([0]).collect())
            .collect();
        let name_bytes: usize = names.iter().map(|n| n.len() * 2).sum();
        let mut buf = vec![0u64; (items.len() * item_bytes + name_bytes).div_ceil(8)];
        let base = buf.as_mut_ptr().cast::<u8>();
        let mut name_at = items.len() * item_bytes;
        for (i, (&(_, status, value), name)) in items.iter().zip(&names).enumerate() {
            // SAFETY: name_at + 2 * name.len() and (i + 1) * item_bytes never pass items.len() * item_bytes +
            // name_bytes, which fits in buf; base is 8-aligned (Vec<u64>), so the item write is aligned, and the
            // names are copied as bytes. The buffer is not moved while these pointers are made (the Vec is only
            // returned, its heap block stays put).
            unsafe {
                let name_ptr = base.add(name_at);
                std::ptr::copy_nonoverlapping(name.as_ptr().cast::<u8>(), name_ptr, name.len() * 2);
                base.add(i * item_bytes)
                    .cast::<PDH_FMT_COUNTERVALUE_ITEM_W>()
                    .write(PDH_FMT_COUNTERVALUE_ITEM_W {
                        szName: name_ptr.cast(),
                        FmtValue: PDH_FMT_COUNTERVALUE {
                            CStatus: status,
                            Anonymous: PDH_FMT_COUNTERVALUE_0 { doubleValue: value },
                        },
                    });
            }
            name_at += name.len() * 2;
        }
        buf
    }

    #[cfg(windows)]
    #[test]
    fn items_from_pdh_buffer() {
        use windows_sys::Win32::System::Performance::{
            PDH_CSTATUS_INVALID_DATA, PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA,
        };

        let buf = pdh_buffer(&[
            ("0", PDH_CSTATUS_VALID_DATA, 12.5),
            ("_Total", PDH_CSTATUS_NEW_DATA, 40.0),
            ("Ethernet Việt [2]", PDH_CSTATUS_VALID_DATA, 7.0),
            ("bad", PDH_CSTATUS_INVALID_DATA, 99.0),
        ]);
        let got = os::items_from_buffer(&buf, 4).expect("4 items in the buffer");
        let names: Vec<_> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["0", "_Total", "Ethernet Việt [2]", "bad"]);
        assert_eq!([got[0].1, got[1].1, got[2].1], [12.5, 40.0, 7.0]);
        // a status that is not valid data is NaN, never the stale number next to it
        assert!(got[3].1.is_nan(), "{:?}", got[3]);
        // fewer items than the buffer holds is fine
        assert_eq!(os::items_from_buffer(&buf, 1).map(|v| v.len()), Some(1));
        assert_eq!(os::items_from_buffer(&buf, 0), Some(vec![]));
    }

    #[cfg(windows)]
    #[test]
    fn items_from_pdh_buffer_stays_in_bounds() {
        use windows_sys::Win32::System::Performance::PDH_CSTATUS_VALID_DATA;

        let mut buf = pdh_buffer(&[
            ("0", PDH_CSTATUS_VALID_DATA, 1.0),
            ("1", PDH_CSTATUS_VALID_DATA, 2.0),
        ]);
        // the buffer itself is good, so each None below is a refusal and not a reader that never reads
        assert_eq!(os::items_from_buffer(&buf, 2).map(|v| v.len()), Some(2));
        // more items than the buffer can hold
        assert_eq!(os::items_from_buffer(&buf, 1000), None);
        // an empty buffer holds no item
        assert_eq!(os::items_from_buffer(&[], 1), None);
        // the names are cut off: szName points past the end of what we were given
        let items_only = 2 * std::mem::size_of::<
            windows_sys::Win32::System::Performance::PDH_FMT_COUNTERVALUE_ITEM_W,
        >() / 8;
        buf.truncate(items_only);
        assert_eq!(os::items_from_buffer(&buf, 2), None);
    }

    #[cfg(windows)]
    #[test]
    fn pdh_per_core_len_eq_cores() {
        let mut pdh = PdhSampler::open();
        // a rate needs two samples: nothing right after the query was opened
        assert_eq!(pdh.collect(), None, "first collect");
        std::thread::sleep(std::time::Duration::from_millis(250));
        let r = pdh
            .collect()
            .expect("a reading 250 ms after the first collect");
        // Known limit (module docs): more than 64 logical processors span processor groups and the Processor object
        // does not report them all, so this holds up to 64 (this machine has 12).
        let cores = std::thread::available_parallelism()
            .expect("logical processors")
            .get();
        assert_eq!(r.per_core.len(), cores, "{r:?}");
        assert!(
            r.per_core.iter().all(|p| (0.0..=100.0).contains(p)),
            "{r:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn net_rates_some_on_windows() {
        let mut pdh = PdhSampler::open();
        let _ = pdh.collect();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let r = pdh
            .collect()
            .expect("a reading 250 ms after the first collect");
        // this machine has a network adapter; an idle one reads Some(0)
        assert!(r.net_rx_bps.is_some(), "{r:?}");
        assert!(r.net_tx_bps.is_some(), "{r:?}");
    }

    #[cfg(windows)]
    #[test]
    fn page_file_pct_some_on_windows() {
        let mut pdh = PdhSampler::open();
        let _ = pdh.collect();
        std::thread::sleep(std::time::Duration::from_millis(250));
        let r = pdh
            .collect()
            .expect("a reading 250 ms after the first collect");
        let pct = r.page_file_pct.expect("this machine has a page file");
        assert!((0.0..=100.0).contains(&pct), "{pct}");
    }
}
