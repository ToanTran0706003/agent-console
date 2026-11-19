//! PDH readings of this computer (ARCHITECTURE §13.1): per-core CPU, network rates and page-file use.
//!
//! RED STUB: the types and function signatures are final, nothing is read yet.

/// One reading from [`PdhSampler::collect`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PdhReading {
    pub per_core: Vec<f32>,
    pub net_rx_bps: Option<u64>,
    pub net_tx_bps: Option<u64>,
    pub page_file_pct: Option<f32>,
}

/// One PDH query.
pub struct PdhSampler {}

impl PdhSampler {
    pub fn open() -> Self {
        Self {}
    }

    pub fn collect(&mut self) -> Option<PdhReading> {
        None
    }
}

/// `(instance name, value)` of every instance of one counter.
type Items = Vec<(String, f64)>;

fn per_core_from(_items: &[(String, f64)]) -> Vec<f32> {
    Vec::new()
}

fn sum_net_rates(_items: &[(String, f64)]) -> u64 {
    0
}

#[cfg(windows)]
mod os {
    pub(super) fn items_from_buffer(_buf: &[u64], _count: usize) -> Option<super::Items> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, f64)]) -> Items {
        list.iter()
            .map(|&(name, v)| (name.to_string(), v))
            .collect()
    }

    #[test]
    fn per_core_order_numeric() {
        // Each core's value is its own number, so a wrong order shows at once.
        let table: [(&str, &[(&str, f64)], &[f32]); 5] = [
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
        let table: [(&str, &[(&str, f64)], u64); 8] = [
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
        // ponytail: more than 64 logical processors span processor groups; the Processor object does not report
        // them all, so this holds up to 64 (this machine has 12).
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
