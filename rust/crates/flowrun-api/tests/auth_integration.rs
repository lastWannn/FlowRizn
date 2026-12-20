use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use flowrun_api::email::MockEmailSender;
use flowrun_api::{serve_on, AuthContext};

static SEQ: AtomicU64 = AtomicU64::new(1);

struct TestServer {
    addr: std::net::SocketAddr,
    data_root: PathBuf,
    email: Arc<MockEmailSender>,
}

impl TestServer {
    fn start(
        with_email: bool,
        admin_google_emails: Vec<String>,
        invite_code: Option<String>,
    ) -> Self {
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let data_root =
            std::env::temp_dir().join(format!("flowrun_http_integ_{}_{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data_root);
        std::fs::create_dir_all(&data_root).expect("mkdir data_root");
        let email = Arc::new(MockEmailSender::default());
        let sender: Option<Arc<dyn flowrun_api::email::EmailSender>> = if with_email {
            Some(email.clone())
        } else {
            None
        };
        let ctx = Arc::new(
            AuthContext::new_custom(
                data_root.clone(),
                sender,
                admin_google_emails,
                vec![],
                invite_code,
            )
            .expect("build AuthContext"),
        );
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral");
        let addr = listener.local_addr().expect("local_addr");
        std::thread::spawn(move || {
            let _ = serve_on(listener, ctx);
        });
        std::thread::sleep(Duration::from_millis(20));
        Self {
            addr,
            data_root,
            email,
        }
    }

    fn req(
        &self,
        method: &str,
        path: &str,
        body: Option<&str>,
        cookie: Option<&str>,
        user_agent: &str,
    ) -> (u16, Vec<(String, String)>, String) {
        let mut s = TcpStream::connect(self.addr).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let body_str = body.unwrap_or("");
        let mut raw = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nUser-Agent: {user_agent}\r\nX-Forwarded-Proto: https\r\n"
        );
        if let Some(c) = cookie {
            raw.push_str(&format!("Cookie: {c}\r\n"));
        }
        if body.is_some() {
            raw.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body_str.len()
            ));
        }
        raw.push_str("\r\n");
        raw.push_str(body_str);
        s.write_all(raw.as_bytes()).expect("write req");
        let mut resp = String::new();
        s.read_to_string(&mut resp).expect("read resp");
        let (head, resp_body) = resp.split_once("\r\n\r\n").expect("header split");
        let mut lines = head.split("\r\n");
        let status_line = lines.next().expect("status line");
        let status: u16 = status_line
            .split_whitespace()
            .nth(1)
            .expect("status code")
            .parse()
            .expect("parse status");
        let mut headers = Vec::new();
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
            }
        }
        (status, headers, resp_body.to_string())
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data_root);
    }
}

fn find_cookie(headers: &[(String, String)], name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    for (k, v) in headers {
        if k == "set-cookie" && v.starts_with(&prefix) {
            return v.split(';').next().map(str::to_string);
        }
    }
    None
}

fn has_cookie_attr(headers: &[(String, String)], name: &str, attr: &str) -> bool {
    let prefix = format!("{name}=");
    headers.iter().any(|(k, v)| {
        k == "set-cookie"
            && v.starts_with(&prefix)
            && v.to_ascii_lowercase().contains(&attr.to_ascii_lowercase())
    })
}

fn sample_program_json(srv: &TestServer) -> String {
    let (st, _, body) = srv.req("GET", "/api/sample", None, None, "Chrome/130");
    assert_eq!(st, 200);
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    serde_json::json!({ "program": v["program"] }).to_string()
}

#[test]
fn register_me_single_device_takeover_cancel_and_revoked_guards() {
    let srv = TestServer::start(true, vec![], None);

    // 1. Register on Device A
    let reg_body = serde_json::json!({
        "name": "Budi Santoso",
        "username": "2301100",
        "email": "budi@kampus.ac.id",
        "password": "password123"
    })
    .to_string();
    let (st, hdrs, body) = srv.req(
        "POST",
        "/api/auth/register",
        Some(&reg_body),
        None,
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/130.0.0.0 Safari/537.36",
    );
    assert_eq!(st, 201, "register body: {body}");
    assert!(has_cookie_attr(&hdrs, "flowrun_session", "HttpOnly"));
    assert!(has_cookie_attr(&hdrs, "flowrun_session", "Secure"));
    let cookie_a = find_cookie(&hdrs, "flowrun_session").expect("session cookie A");
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["user"]["isAdmin"], false);
    assert_eq!(v["user"]["mustChangePassword"], false);

    let (st, _, me_body) = srv.req("GET", "/api/auth/me", None, Some(&cookie_a), "Chrome/130");
    assert_eq!(st, 200);
    let me_v: serde_json::Value = serde_json::from_str(&me_body).unwrap();
    assert_eq!(me_v["authenticated"], true);

    // 2. Second client logs in -> 409 Conflict with HttpOnly pending cookie, no raw token in JSON
    let login_body = serde_json::json!({
        "identifier": "2301100",
        "password": "password123"
    })
    .to_string();
    let (st, hdrs_b, body_b) = srv.req(
        "POST",
        "/api/auth/login",
        Some(&login_body),
        None,
        "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Version/18.0 Mobile/15E148 Safari/604.1",
    );
    assert_eq!(st, 409, "login conflict body: {body_b}");
    let vb: serde_json::Value = serde_json::from_str(&body_b).unwrap();
    assert_eq!(vb["requiresConfirmation"], true);
    assert_eq!(vb["activeSession"]["deviceLabel"], "Chrome di Windows");
    assert!(vb.get("pendingToken").is_none());
    let pending_b = find_cookie(&hdrs_b, "flowrun_pending_login").expect("pending cookie");
    assert!(has_cookie_attr(
        &hdrs_b,
        "flowrun_pending_login",
        "HttpOnly"
    ));

    // 3. GET /api/auth/login/pending returns metadata
    let (st, _, pbody) = srv.req(
        "GET",
        "/api/auth/login/pending",
        None,
        Some(&pending_b),
        "Safari/604",
    );
    assert_eq!(st, 200);
    let pv: serde_json::Value = serde_json::from_str(&pbody).unwrap();
    assert_eq!(pv["pending"], true);
    assert_eq!(pv["activeSession"]["deviceLabel"], "Chrome di Windows");

    // 4. Cancel clears pending login so confirm fails 401
    let (st, chdrs, _) = srv.req(
        "POST",
        "/api/auth/login/cancel",
        Some("{}"),
        Some(&pending_b),
        "Safari/604",
    );
    assert_eq!(st, 200);
    assert!(has_cookie_attr(
        &chdrs,
        "flowrun_pending_login",
        "Max-Age=0"
    ));
    let (st, _, _) = srv.req(
        "POST",
        "/api/auth/login/confirm",
        Some("{}"),
        Some(&pending_b),
        "Safari/604",
    );
    assert_eq!(st, 401);

    // 5. Re-login Device B and confirm takeover
    let (st, hdrs_b2, _) = srv.req(
        "POST",
        "/api/auth/login",
        Some(&login_body),
        None,
        "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) Version/18.0 Mobile/15E148 Safari/604.1",
    );
    assert_eq!(st, 409);
    let pending_b2 = find_cookie(&hdrs_b2, "flowrun_pending_login").expect("pending cookie 2");
    let (st, conf_hdrs, conf_body) = srv.req(
        "POST",
        "/api/auth/login/confirm",
        Some("{}"),
        Some(&pending_b2),
        "Safari/604",
    );
    assert_eq!(st, 200, "confirm body: {conf_body}");
    let _cookie_b = find_cookie(&conf_hdrs, "flowrun_session").expect("session cookie B");
    assert!(has_cookie_attr(
        &conf_hdrs,
        "flowrun_pending_login",
        "Max-Age=0"
    ));

    // 6. Device A is immediately revoked on /api/auth/me AND POST /api/programs
    let (st, a_hdrs, a_body) = srv.req("GET", "/api/auth/me", None, Some(&cookie_a), "Chrome/130");
    assert_eq!(st, 200);
    let av: serde_json::Value = serde_json::from_str(&a_body).unwrap();
    assert_eq!(av["authenticated"], false);
    assert_eq!(av["revokedReason"], "replaced_by_other_device");
    assert!(has_cookie_attr(&a_hdrs, "flowrun_session", "Max-Age=0"));

    let save_body = sample_program_json(&srv);
    let (st, p_hdrs, p_body) = srv.req(
        "POST",
        "/api/programs",
        Some(&save_body),
        Some(&cookie_a),
        "Chrome/130",
    );
    assert_eq!(st, 401);
    let pv2: serde_json::Value = serde_json::from_str(&p_body).unwrap();
    assert_eq!(pv2["revokedReason"], "replaced_by_other_device");
    assert!(has_cookie_attr(&p_hdrs, "flowrun_session", "Max-Age=0"));
}

#[test]
fn must_change_password_blocks_program_writes_until_changed() {
    let srv = TestServer::start(true, vec![], None);
    let reg = r#"{"name":"Lina","username":"2301103","email":"lina@kampus.ac.id","password":"password123"}"#;
    let (st, _, _) = srv.req("POST", "/api/auth/register", Some(reg), None, "Chrome/130");
    assert_eq!(st, 201);

    let args: Vec<String> = [
        "flowrun-api",
        "admin",
        "reset-password",
        "2301103",
        "--password",
        "TempPass99",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    flowrun_api::run_admin_cli(&args, &srv.data_root)
        .expect("handled")
        .expect("reset ok");

    let login = r#"{"identifier":"2301103","password":"TempPass99"}"#;
    let (st, hdrs, body) = srv.req("POST", "/api/auth/login", Some(login), None, "Chrome/130");
    assert_eq!(st, 200, "login body: {body}");
    let cookie = find_cookie(&hdrs, "flowrun_session").expect("cookie");

    let save_body = sample_program_json(&srv);
    let (st, _, pbody) = srv.req(
        "POST",
        "/api/programs",
        Some(&save_body),
        Some(&cookie),
        "Chrome/130",
    );
    assert_eq!(st, 403, "expected password_change_required, got {pbody}");
    let pv: serde_json::Value = serde_json::from_str(&pbody).unwrap();
    assert_eq!(pv["error"], "password_change_required");

    let chg = r#"{"currentPassword":"TempPass99","newPassword":"FinalPassword1"}"#;
    let (st, _, cbody) = srv.req(
        "POST",
        "/api/auth/change-password",
        Some(chg),
        Some(&cookie),
        "Chrome/130",
    );
    assert_eq!(st, 200, "change pw body: {cbody}");

    let (st, _, sbody) = srv.req(
        "POST",
        "/api/programs",
        Some(&save_body),
        Some(&cookie),
        "Chrome/130",
    );
    assert!(st == 200 || st == 201, "expected save ok, got {st} {sbody}");
}

#[test]
fn forgot_password_generic_message_and_503_when_unset() {
    let srv_no_email = TestServer::start(false, vec![], None);
    let (st, _, _) = srv_no_email.req(
        "POST",
        "/api/auth/forgot-password",
        Some(r#"{"identifier":"siapa@kampus.ac.id"}"#),
        None,
        "Chrome/130",
    );
    assert_eq!(st, 503);

    let srv = TestServer::start(true, vec![], None);
    let reg = r#"{"name":"Tono","username":"2301101","email":"tono@kampus.ac.id","password":"password123"}"#;
    assert_eq!(
        srv.req("POST", "/api/auth/register", Some(reg), None, "Chrome/130")
            .0,
        201
    );
    let (st1, _, b1) = srv.req(
        "POST",
        "/api/auth/forgot-password",
        Some(r#"{"identifier":"2301101"}"#),
        None,
        "Chrome/130",
    );
    let (st2, _, b2) = srv.req(
        "POST",
        "/api/auth/forgot-password",
        Some(r#"{"identifier":"tidakada999"}"#),
        None,
        "Chrome/130",
    );
    assert_eq!(st1, 200);
    assert_eq!(st2, 200);
    assert_eq!(b1, b2);
    let mut sent_len = 0;
    for _ in 0..40 {
        sent_len = srv.email.sent.lock().unwrap().len();
        if sent_len >= 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let sent = srv.email.sent.lock().unwrap();
    assert_eq!(sent_len, 1);
    assert_eq!(sent[0].0, "tono@kampus.ac.id");
    assert_eq!(sent[0].2.len(), 6);
}

#[test]
fn invite_code_gates_local_registration() {
    let srv = TestServer::start(true, vec![], Some("IF2026".into()));
    let (_, _, cfg_body) = srv.req("GET", "/api/auth/config", None, None, "Chrome/130");
    let cfg: serde_json::Value = serde_json::from_str(&cfg_body).unwrap();
    assert_eq!(cfg["inviteCodeRequired"], true);
    assert_eq!(cfg["localAuthEnabled"], true);

    let bad = r#"{"name":"Nia","username":"2301102","email":"nia@kampus.ac.id","password":"password123","inviteCode":"SALAH"}"#;
    let st_bad = srv
        .req("POST", "/api/auth/register", Some(bad), None, "Chrome/130")
        .0;
    assert!(st_bad == 400 || st_bad == 403, "got {st_bad}");

    let good = r#"{"name":"Nia","username":"2301102","email":"nia@kampus.ac.id","password":"password123","inviteCode":"IF2026"}"#;
    assert_eq!(
        srv.req("POST", "/api/auth/register", Some(good), None, "Chrome/130")
            .0,
        201
    );
}

#[test]
fn admin_endpoints_enforce_rbac_and_manage_students() {
    let srv = TestServer::start(true, vec!["dosen@kampus.ac.id".into()], None);

    // 1. Unauthenticated -> 401
    let (st, _, _) = srv.req("GET", "/api/admin/users", None, None, "Chrome/130");
    assert_eq!(st, 401);

    // 2. Local student registering with admin Google email -> NOT admin -> 403
    let fake_admin = r#"{"name":"Penyusup","username":"mhsfake","email":"dosen@kampus.ac.id","password":"password123"}"#;
    let (st, h_fake, b_fake) = srv.req(
        "POST",
        "/api/auth/register",
        Some(fake_admin),
        None,
        "Chrome/130",
    );
    assert_eq!(st, 201, "{b_fake}");
    let v_fake: serde_json::Value = serde_json::from_str(&b_fake).unwrap();
    assert_eq!(v_fake["user"]["isAdmin"], false);
    let c_fake = find_cookie(&h_fake, "flowrun_session").unwrap();
    assert_eq!(
        srv.req("GET", "/api/admin/users", None, Some(&c_fake), "Chrome/130")
            .0,
        403
    );

    // 3. Normal student
    let stu = r#"{"name":"Budi Mahasiswa","username":"2301200","email":"budi.m@kampus.ac.id","password":"password123"}"#;
    let (st, h_stu, b_stu) = srv.req(
        "POST",
        "/api/auth/register",
        Some(stu),
        None,
        "Chrome/130 (Windows)",
    );
    assert_eq!(st, 201, "{b_stu}");
    let v_stu: serde_json::Value = serde_json::from_str(&b_stu).unwrap();
    let stu_sub = v_stu["user"]["sub"].as_str().unwrap().to_string();
    let c_stu = find_cookie(&h_stu, "flowrun_session").unwrap();
    assert_eq!(
        srv.req("GET", "/api/admin/users", None, Some(&c_stu), "Chrome/130")
            .0,
        403
    );

    // 4. Grant admin via real CLI to a dedicated local admin account
    let adm = r#"{"name":"Admin Kampus","username":"adminkampus","email":"admink@kampus.ac.id","password":"password123"}"#;
    let (st, h_adm, b_adm) = srv.req("POST", "/api/auth/register", Some(adm), None, "Chrome/130");
    assert_eq!(st, 201, "{b_adm}");
    let v_adm: serde_json::Value = serde_json::from_str(&b_adm).unwrap();
    let adm_sub = v_adm["user"]["sub"].as_str().unwrap().to_string();
    let c_adm = find_cookie(&h_adm, "flowrun_session").unwrap();

    let args: Vec<String> = ["flowrun-api", "admin", "grant", "adminkampus"]
        .iter()
        .map(|x| x.to_string())
        .collect();
    flowrun_api::run_admin_cli(&args, &srv.data_root)
        .expect("handled")
        .expect("grant ok");

    // 5. Search student
    let (st, _, list_body) = srv.req(
        "GET",
        "/api/admin/users?q=budi",
        None,
        Some(&c_adm),
        "Chrome/130",
    );
    assert_eq!(st, 200, "{list_body}");
    let lv: serde_json::Value = serde_json::from_str(&list_body).unwrap();
    assert_eq!(lv["total"], 1);
    assert_eq!(lv["users"][0]["username"], "2301200");
    assert_eq!(
        lv["users"][0]["activeSession"]["deviceLabel"],
        "Chrome di Windows"
    );

    // 6. Reset password (temp_password) -> revokes student session & forces change on next login
    let (st, _, rp_body) = srv.req(
        "POST",
        &format!("/api/admin/users/{stu_sub}/reset-password"),
        Some(r#"{"mode":"temp_password"}"#),
        Some(&c_adm),
        "Chrome/130",
    );
    assert_eq!(st, 200, "{rp_body}");
    let rpv: serde_json::Value = serde_json::from_str(&rp_body).unwrap();
    let temp_pw = rpv["tempPassword"].as_str().unwrap().to_string();
    assert_eq!(temp_pw.len(), 10);

    let (_, _, me_stu) = srv.req("GET", "/api/auth/me", None, Some(&c_stu), "Chrome/130");
    let msv: serde_json::Value = serde_json::from_str(&me_stu).unwrap();
    assert_eq!(msv["revokedReason"], "password_reset");

    let login_temp =
        serde_json::json!({ "identifier": "2301200", "password": temp_pw }).to_string();
    let (st, h_stu2, b_stu2) = srv.req(
        "POST",
        "/api/auth/login",
        Some(&login_temp),
        None,
        "Chrome/130",
    );
    assert_eq!(st, 200, "{b_stu2}");
    let v_stu2: serde_json::Value = serde_json::from_str(&b_stu2).unwrap();
    assert_eq!(v_stu2["user"]["mustChangePassword"], true);
    let c_stu2 = find_cookie(&h_stu2, "flowrun_session").unwrap();

    // 7. Send reset OTP via admin
    let (st, _, se_body) = srv.req(
        "POST",
        &format!("/api/admin/users/{stu_sub}/reset-password"),
        Some(r#"{"mode":"send_email"}"#),
        Some(&c_adm),
        "Chrome/130",
    );
    assert_eq!(st, 200, "{se_body}");
    assert_eq!(srv.email.sent.lock().unwrap().len(), 1);

    // 8. Admin revoke-session -> admin_revoked
    let (st, _, _) = srv.req(
        "POST",
        &format!("/api/admin/users/{stu_sub}/revoke-session"),
        Some("{}"),
        Some(&c_adm),
        "Chrome/130",
    );
    assert_eq!(st, 200);
    let (_, _, me_stu2) = srv.req("GET", "/api/auth/me", None, Some(&c_stu2), "Chrome/130");
    let msv2: serde_json::Value = serde_json::from_str(&me_stu2).unwrap();
    assert_eq!(msv2["revokedReason"], "admin_revoked");

    // 9. Admin PATCH email + disabled, self-disable rejected 400
    assert_eq!(
        srv.req(
            "PATCH",
            &format!("/api/admin/users/{adm_sub}"),
            Some(r#"{"disabled":true}"#),
            Some(&c_adm),
            "Chrome/130",
        )
        .0,
        400
    );
    let (st, _, patch_b) = srv.req(
        "PATCH",
        &format!("/api/admin/users/{stu_sub}"),
        Some(r#"{"email":"budi.fix@kampus.ac.id","disabled":true}"#),
        Some(&c_adm),
        "Chrome/130",
    );
    assert_eq!(st, 200, "{patch_b}");
    let pv: serde_json::Value = serde_json::from_str(&patch_b).unwrap();
    assert_eq!(pv["user"]["email"], "budi.fix@kampus.ac.id");
    assert_eq!(pv["user"]["disabled"], true);
}

#[test]
fn super_admin_manages_admins_and_is_protected_from_regular_admins() {
    let srv = TestServer::start(true, vec![], None);

    // 1. Register future Super Admin, Regular Admin (via promotion), and Student
    let sa_reg = r#"{"name":"Super Owner","username":"owner","email":"owner@kampus.ac.id","password":"password123"}"#;
    let (st, h_sa, b_sa) = srv.req(
        "POST",
        "/api/auth/register",
        Some(sa_reg),
        None,
        "Chrome/130",
    );
    assert_eq!(st, 201, "{b_sa}");
    let sa_sub = serde_json::from_str::<serde_json::Value>(&b_sa).unwrap()["user"]["sub"]
        .as_str()
        .unwrap()
        .to_string();
    let c_sa = find_cookie(&h_sa, "flowrun_session").unwrap();

    let stu_reg = r#"{"name":"Student One","username":"2302001","email":"s1@kampus.ac.id","password":"password123"}"#;
    let (st, h_stu, b_stu) = srv.req(
        "POST",
        "/api/auth/register",
        Some(stu_reg),
        None,
        "Chrome/130",
    );
    assert_eq!(st, 201, "{b_stu}");
    let stu_sub = serde_json::from_str::<serde_json::Value>(&b_stu).unwrap()["user"]["sub"]
        .as_str()
        .unwrap()
        .to_string();
    let c_stu = find_cookie(&h_stu, "flowrun_session").unwrap();

    // 2. Grant super admin via real CLI
    let args: Vec<String> = ["flowrun-api", "admin", "grant-super", "owner"]
        .iter()
        .map(|x| x.to_string())
        .collect();
    flowrun_api::run_admin_cli(&args, &srv.data_root)
        .expect("handled")
        .expect("grant-super ok");

    let (_, _, me_sa) = srv.req("GET", "/api/auth/me", None, Some(&c_sa), "Chrome/130");
    let me_v: serde_json::Value = serde_json::from_str(&me_sa).unwrap();
    assert_eq!(me_v["user"]["isSuperAdmin"], true);
    assert_eq!(me_v["user"]["isAdmin"], true);

    // 3. Super admin creates a brand-new local admin with auto temp password
    let create_body =
        r#"{"name":"Admin Baru","username":"adminbaru","email":"adminbaru@kampus.ac.id"}"#;
    let (st, _, cb) = srv.req(
        "POST",
        "/api/admin/admins",
        Some(create_body),
        Some(&c_sa),
        "Chrome/130",
    );
    assert_eq!(st, 201, "create admin failed: {cb}");
    let cv: serde_json::Value = serde_json::from_str(&cb).unwrap();
    assert_eq!(cv["user"]["isAdmin"], true);
    assert_eq!(cv["user"]["isSuperAdmin"], false);
    assert_eq!(cv["user"]["mustChangePassword"], true);
    assert_eq!(cv["tempPassword"].as_str().unwrap().len(), 10);
    let peer_adm_sub = cv["user"]["sub"].as_str().unwrap().to_string();

    // 4. Super admin promotes student to regular admin
    let (st, _, pb) = srv.req(
        "PATCH",
        &format!("/api/admin/users/{stu_sub}"),
        Some(r#"{"isAdmin":true}"#),
        Some(&c_sa),
        "Chrome/130",
    );
    assert_eq!(st, 200, "promote failed: {pb}");
    let pv: serde_json::Value = serde_json::from_str(&pb).unwrap();
    assert_eq!(pv["user"]["isAdmin"], true);
    assert_eq!(pv["user"]["isSuperAdmin"], false);

    // 5. Regular admin CANNOT create admin, promote/demote, or touch super admin
    assert_eq!(
        srv.req(
            "POST",
            "/api/admin/admins",
            Some(r#"{"name":"X","username":"xadm","email":"x@kampus.ac.id"}"#),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    assert_eq!(
        srv.req(
            "PATCH",
            &format!("/api/admin/users/{stu_sub}"),
            Some(r#"{"isAdmin":false}"#),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    assert_eq!(
        srv.req(
            "PATCH",
            &format!("/api/admin/users/{sa_sub}"),
            Some(r#"{"disabled":true}"#),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    assert_eq!(
        srv.req(
            "POST",
            &format!("/api/admin/users/{sa_sub}/revoke-session"),
            Some("{}"),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    assert_eq!(
        srv.req(
            "POST",
            &format!("/api/admin/users/{sa_sub}/reset-password"),
            Some(r#"{"mode":"temp_password"}"#),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );

    // 5b. Regular admin CANNOT manage peer regular admin (PATCH, revoke, reset)
    assert_eq!(
        srv.req(
            "PATCH",
            &format!("/api/admin/users/{peer_adm_sub}"),
            Some(r#"{"disabled":true}"#),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    assert_eq!(
        srv.req(
            "PATCH",
            &format!("/api/admin/users/{peer_adm_sub}"),
            Some(r#"{"email":"hijack@kampus.ac.id"}"#),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    assert_eq!(
        srv.req(
            "POST",
            &format!("/api/admin/users/{peer_adm_sub}/revoke-session"),
            Some("{}"),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    assert_eq!(
        srv.req(
            "POST",
            &format!("/api/admin/users/{peer_adm_sub}/reset-password"),
            Some(r#"{"mode":"temp_password"}"#),
            Some(&c_stu),
            "Chrome/130"
        )
        .0,
        403
    );
    let (st_list, _, list_body) =
        srv.req("GET", "/api/admin/users", None, Some(&c_stu), "Chrome/130");
    assert_eq!(st_list, 200);
    let lv: serde_json::Value = serde_json::from_str(&list_body).unwrap();
    let sa_item = lv["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["sub"] == sa_sub)
        .unwrap();
    assert!(
        sa_item["activeSession"].is_null(),
        "super admin session must be hidden from regular admin"
    );

    // 6. Super admin cannot demote own super-admin role via web API
    let st_self = srv
        .req(
            "PATCH",
            &format!("/api/admin/users/{sa_sub}"),
            Some(r#"{"isAdmin":false}"#),
            Some(&c_sa),
            "Chrome/130",
        )
        .0;
    assert!(st_self == 400 || st_self == 403, "got {st_self}");

    // 7. Super admin demotes student back to normal user -> student loses admin access
    let (st, _, db_body) = srv.req(
        "PATCH",
        &format!("/api/admin/users/{stu_sub}"),
        Some(r#"{"isAdmin":false}"#),
        Some(&c_sa),
        "Chrome/130",
    );
    assert_eq!(st, 200, "demote failed: {db_body}");
    assert_eq!(
        srv.req("GET", "/api/admin/users", None, Some(&c_stu), "Chrome/130")
            .0,
        403
    );
}
