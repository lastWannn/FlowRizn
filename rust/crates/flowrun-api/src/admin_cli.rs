use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::auth_db::{AuthDb, AuthError};

const USAGE: &str = "Penggunaan:\n  \
  flowrun-api admin grant <username_or_email>\n  \
  flowrun-api admin revoke <username_or_email>\n  \
  flowrun-api admin grant-super <username_or_email_or_sub>\n  \
  flowrun-api admin revoke-super <username_or_email_or_sub>\n  \
  flowrun-api admin reset-password <username_or_email> [--password <pw>]\n  \
  flowrun-api admin set-email <username_or_email> <new_email>\n  \
  flowrun-api admin list [--query <q>]";

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn fmt_err(e: AuthError) -> String {
    match e {
        AuthError::InvalidInput(m)
        | AuthError::Conflict(m)
        | AuthError::Unauthorized(m)
        | AuthError::Forbidden(m)
        | AuthError::NotFound(m)
        | AuthError::Internal(m) => m,
        AuthError::RateLimited(secs) => {
            format!("Terlalu banyak percobaan. Coba lagi dalam {secs} detik.")
        }
    }
}

pub(crate) fn try_run(args: &[String], data_root: &Path) -> Option<Result<String, String>> {
    if args.get(1).map(String::as_str) != Some("admin") {
        return None;
    }
    Some(run_admin(&args[2..], data_root))
}

fn run_admin(args: &[String], data_root: &Path) -> Result<String, String> {
    let sub = args.first().map(String::as_str).unwrap_or("");
    if sub.is_empty() || matches!(sub, "-h" | "--help" | "help") {
        return Ok(USAGE.to_string());
    }
    let db = AuthDb::open(data_root)?;
    let _ = db.migrate_legacy_json(data_root);
    let now = now_unix();

    match sub {
        "grant-super" | "revoke-super" => {
            let Some(identifier) = args.get(1) else {
                return Err(USAGE.to_string());
            };
            let is_super = sub == "grant-super";
            let user = db
                .admin_set_super_admin_flag("cli", identifier, is_super, now)
                .map_err(fmt_err)?;
            let label = user.username.as_deref().unwrap_or(&user.email);
            let status = if is_super { "diberikan" } else { "dicabut" };
            Ok(format!(
                "Hak super admin {status} untuk {label} ({}).",
                user.sub
            ))
        }
        "grant" | "revoke" => {
            let Some(identifier) = args.get(1) else {
                return Err(USAGE.to_string());
            };
            let is_admin = sub == "grant";
            let user = db
                .admin_set_admin_flag("cli", identifier, is_admin, now)
                .map_err(fmt_err)?;
            let label = user.username.as_deref().unwrap_or(&user.email);
            let status = if is_admin { "diberikan" } else { "dicabut" };
            Ok(format!("Hak admin {status} untuk {label} ({}).", user.sub))
        }
        "reset-password" => {
            let Some(identifier) = args.get(1) else {
                return Err(USAGE.to_string());
            };
            let mut custom_pw: Option<&str> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--password" => {
                        let Some(pw) = args.get(i + 1) else {
                            return Err("Flag --password membutuhkan nilai.\n".to_string() + USAGE);
                        };
                        custom_pw = Some(pw.as_str());
                        i += 2;
                    }
                    _ => return Err(USAGE.to_string()),
                }
            }
            let user = db.resolve_unique_user(identifier).map_err(fmt_err)?;
            let temp_pw = db
                .admin_reset_temp_password("cli", &user.sub, custom_pw, now)
                .map_err(fmt_err)?;
            let label = user.username.as_deref().unwrap_or(&user.email);
            Ok(format!(
                "Password sementara untuk {label} ({}): {temp_pw}\nSesi aktif telah dicabut. Pengguna wajib mengganti password saat login berikutnya.",
                user.sub
            ))
        }
        "set-email" => {
            let (Some(identifier), Some(new_email)) = (args.get(1), args.get(2)) else {
                return Err(USAGE.to_string());
            };
            let user = db.resolve_unique_user(identifier).map_err(fmt_err)?;
            let updated = db
                .admin_update_user("cli", &user.sub, Some(new_email), None, now)
                .map_err(fmt_err)?;
            let label = updated.username.as_deref().unwrap_or(&updated.sub);
            Ok(format!(
                "Email untuk {label} diperbarui menjadi {}.",
                updated.email
            ))
        }
        "list" => {
            let mut query = "";
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--query" | "-q" => {
                        let Some(q) = args.get(i + 1) else {
                            return Err("Flag --query membutuhkan nilai.\n".to_string() + USAGE);
                        };
                        query = q.as_str();
                        i += 2;
                    }
                    _ => return Err(USAGE.to_string()),
                }
            }
            let (items, total) = db.admin_list_users(query, 1, 50, now).map_err(fmt_err)?;
            let mut lines = Vec::with_capacity(items.len() + 1);
            lines.push(format!(
                "Total akun cocok: {total} (menampilkan {})",
                items.len()
            ));
            for it in items {
                let u = it.user;
                let uname = u.username.as_deref().unwrap_or("-");
                let dev = it
                    .active_session
                    .map(|s| s.device_label)
                    .unwrap_or_else(|| "tidak aktif".into());
                let mut flags = Vec::new();
                if u.is_super_admin_flag {
                    flags.push("super-admin");
                } else if u.is_admin_flag {
                    flags.push("admin");
                }
                if u.disabled {
                    flags.push("nonaktif");
                }
                if u.must_change_password {
                    flags.push("wajib-ganti-pw");
                }
                let flag_str = if flags.is_empty() {
                    "-".to_string()
                } else {
                    flags.join(",")
                };
                lines.push(format!(
                    "{}\t{}\t{}\t{}\t{}\t[{}]\t{}",
                    u.sub, u.provider, uname, u.email, u.name, flag_str, dev
                ));
            }
            Ok(lines.join("\n"))
        }
        _ => Err(USAGE.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_dir(label: &str) -> PathBuf {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "flowrun_admin_cli_test_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| (*x).to_string()).collect()
    }

    #[test]
    fn cli_admin_subcommands_grant_reset_email_and_list() {
        let dir = temp_dir("cli");
        let db = AuthDb::open(&dir).expect("open db");
        db.register_local_user(
            "Rizal",
            "2301099",
            "old@kampus.ac.id",
            "passAwal123",
            1_700_000_000,
        )
        .expect("register");
        drop(db);

        assert!(try_run(&s(&["flowrun-api"]), &dir).is_none());

        let out_grant = try_run(&s(&["flowrun-api", "admin", "grant", "2301099"]), &dir)
            .expect("handled")
            .expect("grant ok");
        assert!(out_grant.contains("2301099") || out_grant.contains("admin"));
        let db = AuthDb::open(&dir).unwrap();
        assert!(
            db.find_user_by_identifier("2301099")
                .unwrap()
                .unwrap()
                .is_admin_flag
        );
        drop(db);

        try_run(&s(&["flowrun-api", "admin", "revoke", "2301099"]), &dir)
            .expect("handled")
            .expect("revoke ok");
        let db = AuthDb::open(&dir).unwrap();
        assert!(
            !db.find_user_by_identifier("2301099")
                .unwrap()
                .unwrap()
                .is_admin_flag
        );
        drop(db);

        try_run(
            &s(&[
                "flowrun-api",
                "admin",
                "set-email",
                "2301099",
                "new@kampus.ac.id",
            ]),
            &dir,
        )
        .expect("handled")
        .expect("set-email ok");
        let db = AuthDb::open(&dir).unwrap();
        assert_eq!(
            db.find_user_by_identifier("2301099")
                .unwrap()
                .unwrap()
                .email,
            "new@kampus.ac.id"
        );
        drop(db);

        let out_pw = try_run(
            &s(&["flowrun-api", "admin", "reset-password", "2301099"]),
            &dir,
        )
        .expect("handled")
        .expect("reset ok");
        assert!(out_pw.contains("Password sementara"));
        let db = AuthDb::open(&dir).unwrap();
        assert!(
            db.find_user_by_identifier("2301099")
                .unwrap()
                .unwrap()
                .must_change_password
        );
        drop(db);

        let out_list = try_run(
            &s(&["flowrun-api", "admin", "list", "--query", "2301099"]),
            &dir,
        )
        .expect("handled")
        .expect("list ok");
        assert!(out_list.contains("2301099"));
        assert!(out_list.contains("new@kampus.ac.id"));

        // Unknown subcommand returns Err with usage
        assert!(try_run(&s(&["flowrun-api", "admin", "bogus"]), &dir)
            .expect("handled")
            .is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
