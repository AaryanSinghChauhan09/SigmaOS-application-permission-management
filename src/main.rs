#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-permissions — manage Flatpak app permissions.
//!
//! usage: sigmaos-permissions <command>
//!   tables                     list permission tables
//!   list [table]               entries (all tables if omitted)
//!   show <app-id>              all permissions for an app
//!   set <table> <id> <app> [values...]
//!   reset <app-id>             remove app overrides
//!   apps                       installed flatpak apps

use std::process::ExitCode;

use application_permission_management::{PermissionManager, TABLES};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-permissions: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-permissions <command>\n\
         \n\
         commands:\n\
         \x20 tables\n\
         \x20 list [table]\n\
         \x20 show <app-id>\n\
         \x20 set <table> <id> <app-id> [values...]\n\
         \x20 reset <app-id>\n\
         \x20 apps";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    let mgr = PermissionManager::new();
    let Some(cmd) = args.first().map(String::as_str) else {
        usage()
    };
    let rest = &args[1..];

    match cmd {
        "tables" => {
            for t in TABLES {
                println!("{t}");
            }
            ExitCode::SUCCESS
        }
        "list" => match rest.first() {
            Some(table) => match mgr.list(table) {
                Ok(perms) => {
                    for p in &perms {
                        println!("{}\t{}", p.id, p.fields.join("\t"));
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            },
            None => match mgr.list_all() {
                Ok(tables) => {
                    for (table, perms) in tables {
                        for p in &perms {
                            println!("{}\t{}\t{}", table, p.id, p.fields.join("\t"));
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            },
        },
        "show" => match rest.first() {
            Some(app) => match mgr.show(app) {
                Ok(t) => {
                    print!("{t}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            },
            None => usage(),
        },
        "set" => {
            let (Some(table), Some(id), Some(app)) = (rest.first(), rest.get(1), rest.get(2))
            else {
                usage()
            };
            let values: Vec<String> = rest[3..].to_vec();
            match mgr.set(table, id, app, &values) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(e),
            }
        }
        "reset" => match rest.first() {
            Some(app) => match mgr.reset(app) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(e),
            },
            None => usage(),
        },
        "apps" => match mgr.apps() {
            Ok(apps) => {
                for a in apps {
                    println!("{a}");
                }
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        _ => usage(),
    }
}
