#![forbid(unsafe_code)]
//! sigmaos-alpm-rs CLI — ALPM algorithms toolkit.
//!
//! Usage: sigmaos-alpm-rs vercmp <v1> <v2> | parse-dep <spec> | version <ver>

use sigmaos_alpm_rs::{compare_versions, parse_dep, Version};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("vercmp") if args.len() == 3 => {
            println!("{:?}", compare_versions(&args[1], &args[2]));
            ExitCode::SUCCESS
        }
        Some("parse-dep") if args.len() == 2 => match parse_dep(&args[1]) {
            Ok(d) => {
                println!("{d:?}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        Some("version") if args.len() == 2 => match Version::parse(&args[1]) {
            Ok(v) => {
                println!("{v:?}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: sigmaos-alpm-rs vercmp <v1> <v2> | parse-dep <spec> | version <ver>");
            ExitCode::from(2)
        }
    }
}
