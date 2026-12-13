//! `rastium-mem`: bir süreç ağacının gerçek RAM kullanımını (PSS) ölçer.
//!
//! Kullanım:
//!   rastium-mem --self
//!   rastium-mem <pid>

use std::process::ExitCode;

use rastium_core::memory::{process_tree, read_pss_bytes};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(arg) = args.next() else {
        eprintln!("kullanım: rastium-mem <pid> | --self");
        return ExitCode::from(2);
    };
    if args.next().is_some() {
        eprintln!("fazla argüman: yalnızca bir pid veya --self");
        return ExitCode::from(2);
    }

    let pid = if arg == "--self" {
        std::process::id()
    } else {
        match arg.parse::<u32>() {
            Ok(pid) => pid,
            Err(_) => {
                eprintln!("geçersiz pid: {arg}");
                return ExitCode::from(2);
            }
        }
    };

    let mut rows: Vec<(u32, u64)> = process_tree(pid)
        .into_iter()
        .filter_map(|p| read_pss_bytes(p).map(|b| (p, b)))
        .collect();

    if rows.is_empty() {
        eprintln!("pid {pid} için okunabilir süreç yok (yetki veya süreç yok)");
        return ExitCode::FAILURE;
    }

    rows.sort_by_key(|(_, bytes)| std::cmp::Reverse(*bytes));
    let total: u64 = rows.iter().map(|(_, b)| b).sum();

    println!("kök pid : {pid}");
    println!("süreç   : {}", rows.len());
    println!("toplam  : {:.1} MB (PSS)", total as f64 / (1024.0 * 1024.0));
    println!();
    println!("{:>8}  {:>10}  pay", "pid", "MB");
    for (p, bytes) in &rows {
        let mb = *bytes as f64 / (1024.0 * 1024.0);
        println!(
            "{p:>8}  {mb:>10.1}  %{:.1}",
            mb * 100.0 / (total as f64 / (1024.0 * 1024.0))
        );
    }
    ExitCode::SUCCESS
}
