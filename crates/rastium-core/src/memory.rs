//! Gerçek bellek ölçümü.
//!
//! Chrome'un "kaç MB yiyor" sorusunun doğru cevabı RSS değil **PSS**'tir:
//! paylaşılan sayfalar her süreçte bir kez sayılmaz, böylece toplam gerçek
//! fiziksel kullanımı verir. Linux'ta `/proc/<pid>/smaps_rollup` okunur.

use std::collections::HashMap;
use std::fs;
use std::io;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoryReport {
    pub root: u32,
    pub processes: usize,
    pub pss_bytes: u64,
}

impl MemoryReport {
    pub fn pss_mb(&self) -> f64 {
        self.pss_bytes as f64 / (1024.0 * 1024.0)
    }
}

/// `smaps_rollup` içeriğinden `Pss:` satırını kB cinsinden okur.
pub fn parse_pss_kb(contents: &str) -> Option<u64> {
    contents.lines().find_map(|line| {
        let rest = line.strip_prefix("Pss:")?;
        rest.split_whitespace().next()?.parse::<u64>().ok()
    })
}

/// `/proc/<pid>/stat` içeriğinden ebeveyn pid'i okur.
///
/// `comm` alanı boşluk ve parantez içerebildiği için son `)` noktasından
/// sonrası ayrıştırılır: `pid (comm) state ppid ...`
pub fn parse_ppid(stat: &str) -> Option<u32> {
    let close = stat.rfind(')')?;
    let rest = stat.get(close + 1..)?;
    let mut fields = rest.split_whitespace();
    let _state = fields.next()?;
    fields.next()?.parse::<u32>().ok()
}

pub fn read_pss_bytes(pid: u32) -> Option<u64> {
    let contents = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).ok()?;
    parse_pss_kb(&contents).map(|kb| kb * 1024)
}

/// Kök süreçten başlayarak tüm torunlarını (kendisi dahil) döndürür.
pub fn process_tree(root: u32) -> Vec<u32> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return vec![root];
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        let Some(ppid) = parse_ppid(&stat) else {
            continue;
        };
        children.entry(ppid).or_default().push(pid);
    }

    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(pid) = stack.pop() {
        if out.contains(&pid) {
            continue;
        }
        out.push(pid);
        if let Some(kids) = children.get(&pid) {
            stack.extend(kids);
        }
    }
    out
}

/// Bir süreç ağacının toplam PSS'i.
pub fn measure_tree(root: u32) -> io::Result<MemoryReport> {
    if root == 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "geçersiz pid"));
    }
    let pids = process_tree(root);
    let mut report = MemoryReport {
        root,
        processes: 0,
        pss_bytes: 0,
    };
    for pid in pids {
        if let Some(bytes) = read_pss_bytes(pid) {
            report.processes += 1;
            report.pss_bytes += bytes;
        }
    }
    if report.processes == 0 {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("pid {root} için okunabilir süreç yok"),
        ));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pss_line() {
        let sample =
            "Rss:             1000 kB\nPss:              640 kB\nPss_Anon:         320 kB\n";
        assert_eq!(parse_pss_kb(sample), Some(640));
        assert_eq!(parse_pss_kb("Rss: 10 kB\n"), None);
    }

    #[test]
    fn parses_ppid_with_tricky_comm() {
        assert_eq!(parse_ppid("42 (rastium) S 7 42 42 0 -1"), Some(7));
        // comm alanı boşluk ve ')' içerebilir; son ')' esas alınır.
        assert_eq!(parse_ppid("42 (weird)name) S 9 0 0"), Some(9));
        assert_eq!(parse_ppid("bozuk"), None);
    }

    #[test]
    fn measures_own_process_tree() {
        let report = measure_tree(std::process::id()).unwrap();
        assert!(report.processes >= 1);
        assert!(report.pss_bytes > 0);
    }

    #[test]
    fn invalid_root_is_error() {
        assert!(measure_tree(0).is_err());
    }
}
