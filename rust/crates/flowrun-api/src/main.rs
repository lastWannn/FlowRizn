//! Minimal HTTP API for FlowRun: run `.flowrun` programs and generate code.
//!
//! Endpoints (std-only HTTP, no web framework):
//! - `GET /`            — browser playground
//! - `GET /health`      — liveness probe
//! - `POST /api/run`    — `{"program": "<.flowrun JSON>"}` → `{"output": ...}`
//! - `POST /api/codegen`— `{"program": ..., "lang": "python"}` → `{"code": ...}`

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const SESSION_COOKIE_NAME: &str = "flowrun_session";
const SESSION_TTL_SECS: u64 = 30 * 24 * 3600;

use flowrun_codegen::Language;
use flowrun_core::{Program, Statement};

const SAMPLE: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");
const EX_INPUT_ECHO: &str = include_str!("../../../fixtures/input_echo.flowrun");
const EX_LOOPS: &str = include_str!("../../../fixtures/fx_loops.flowrun");
const EX_FUNCTIONS: &str = include_str!("../../../fixtures/fx_functions.flowrun");
const EX_ARRAYS: &str = include_str!("../../../fixtures/fx_arrays.flowrun");
const EX_INPUT: &str = r#"{"id":"id_00000000000000000000000000000055","name":"InputDanString","version":"0.3","revision":1,"functions":[],"main":{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{"@type":"Begin","id":"id_00000000000000000000000000000048"},{"@type":"Comment","id":"id_00000000000000000000000000000049","text":"uji input dan manipulasi string"},{"@type":"Declare","id":"id_00000000000000000000000000000046","name":"nama","tpe":"String","initValue":null,"lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_00000000000000000000000000000047","name":"umur","tpe":"Integer","initValue":null,"lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Input","id":"id_0000000000000000000000000000004a","name":"nama","prompt":"Siapa namamu?"},{"@type":"Input","id":"id_0000000000000000000000000000004b","name":"umur","prompt":"Berapa umurmu?"},{"@type":"Output","id":"id_0000000000000000000000000000004c","value":"\"Hai \" + nama","newline":true},{"@type":"If","id":"id_0000000000000000000000000000004d","condition":"umur >= 18","trueBlock":{"id":"id_0000000000000000000000000000004f","statements":[{"@type":"Output","id":"id_0000000000000000000000000000004e","value":"\"Kategori: dewasa\"","newline":true}]},"falseBlock":{"id":"id_00000000000000000000000000000051","statements":[{"@type":"Output","id":"id_00000000000000000000000000000050","value":"\"Kategori: anak\"","newline":true}]}},{"@type":"Declare","id":"id_00000000000000000000000000000052","name":"sapaan","tpe":"String","initValue":"\"Halo \" + nama","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Output","id":"id_00000000000000000000000000000053","value":"sapaan","newline":true},{"@type":"Return","maybeValue":null,"id":"id_00000000000000000000000000000054"}]},"config":{"showDebugVars":false,"useInputPrompt":false,"echoEnteredValue":false,"showIoBtns":true,"showFunctions":true,"lang":"java","showGenCode":true}}"#;
const EX_CTIME_BENCH: &str = r#"{"id":"id_ctime_benchmark_01","name":"Benchmark_ctime","version":"0.3","revision":1,"functions":[],"main":{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{"@type":"Begin","id":"id_ct_begin"},{"@type":"Comment","id":"id_ct_comment","text":"Mengukur waktu eksekusi ala C++ <ctime>: clock(), clocksPerSec(), dan fixed()"},{"@type":"Declare","id":"id_ct_n","name":"n","tpe":"Integer","initValue":"30","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_ct_arr","name":"data","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"30","lengthValue2":"30"},{"@type":"Declare","id":"id_ct_i","name":"i","tpe":"Integer","initValue":"0","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_ct_min","name":"terkecil","tpe":"Integer","initValue":"1000","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_ct_max","name":"terbesar","tpe":"Integer","initValue":"0","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_ct_t1","name":"tMulai","tpe":"Real","initValue":"clock()","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"ForLoop","id":"id_ct_for","varName":"i","start":"0","incr":"1","end":"n - 1","body":{"id":"id_ct_for_body","statements":[{"@type":"Assign","id":"id_ct_fill","name":"data[i]","value":"randomRange(1, 1000)"},{"@type":"Assign","id":"id_ct_upd_min","name":"terkecil","value":"min(terkecil, data[i])"},{"@type":"Assign","id":"id_ct_upd_max","name":"terbesar","value":"max(terbesar, data[i])"}]}},{"@type":"Declare","id":"id_ct_t2","name":"tSelesai","tpe":"Real","initValue":"clock()","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_ct_sec","name":"durasiDetik","tpe":"Real","initValue":"(tSelesai - tMulai) / clocksPerSec()","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Output","id":"id_ct_out1","value":"\"Jumlah data: \" + n + \" | min = \" + terkecil + \", max = \" + terbesar","newline":true},{"@type":"Output","id":"id_ct_out2","value":"\"Waktu eksekusi (<ctime>): \" + fixed(durasiDetik, 6) + \" detik (\" + fixed(durasiDetik * 1000, 3) + \" ms)\"","newline":true},{"@type":"Return","id":"id_ct_ret","maybeValue":null}]},"config":{"showDebugVars":true,"useInputPrompt":false,"echoEnteredValue":false,"showIoBtns":true,"showFunctions":true,"lang":"c++","showGenCode":true}}"#;
const EX_STRUCT_MAHASISWA: &str = r#"{"id":"id_struct_mhs_01","name":"Data_Mahasiswa_Struct","version":"0.3","revision":1,"structs":[{"id":"id_st_mhs","name":"Mahasiswa","fields":[{"id":"id_sf_nim","name":"nim","tpe":"String"},{"id":"id_sf_nama","name":"nama","tpe":"String"},{"id":"id_sf_nilai","name":"nilai","tpe":"Integer"}]}],"functions":[{"rawId":"id_fn_urut","name":"urutkanNilai","tpe":"Void","parameters":[{"id":"id_sp_mhs","name":"mhs","tpe":"StructArray","structName":"Mahasiswa"},{"id":"id_sp_n","name":"n","tpe":"Integer"}],"statements":[{"@type":"Begin","id":"id_u_b"},{"@type":"Declare","id":"id_u_i","name":"i","tpe":"Integer","initValue":"0","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_u_j","name":"j","tpe":"Integer","initValue":"0","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Declare","id":"id_u_tmp","name":"tmp","tpe":"Struct","structName":"Mahasiswa","initValue":null,"lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"ForLoop","id":"id_u_f1","varName":"i","start":"0","incr":"1","end":"n - 2","body":{"id":"id_u_fb1","statements":[{"@type":"ForLoop","id":"id_u_f2","varName":"j","start":"0","incr":"1","end":"n - i - 2","body":{"id":"id_u_fb2","statements":[{"@type":"If","id":"id_u_if","condition":"mhs[j].nilai < mhs[j + 1].nilai","trueBlock":{"id":"id_u_t","statements":[{"@type":"Assign","id":"id_u_a1","name":"tmp","value":"mhs[j]"},{"@type":"Assign","id":"id_u_a2","name":"mhs[j]","value":"mhs[j + 1]"},{"@type":"Assign","id":"id_u_a3","name":"mhs[j + 1]","value":"tmp"}]},"falseBlock":{"id":"id_u_f","statements":[]}}]}}]}},{"@type":"Return","id":"id_u_r","maybeValue":null}]}],"main":{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{"@type":"Begin","id":"id_sm_b"},{"@type":"Comment","id":"id_sm_c","text":"Contoh tipe data bentukan struct Mahasiswa & pengurutan array of struct"},{"@type":"Declare","id":"id_sm_d1","name":"daftar","tpe":"StructArray","structName":"Mahasiswa","initValue":null,"lengthValue":-1,"lengthValue1":"3","lengthValue2":""},{"@type":"Assign","id":"id_sm_0a","name":"daftar[0].nim","value":"\"230101\""},{"@type":"Assign","id":"id_sm_0b","name":"daftar[0].nama","value":"\"Andi\""},{"@type":"Assign","id":"id_sm_0c","name":"daftar[0].nilai","value":"78"},{"@type":"Assign","id":"id_sm_1a","name":"daftar[1].nim","value":"\"230102\""},{"@type":"Assign","id":"id_sm_1b","name":"daftar[1].nama","value":"\"Citra\""},{"@type":"Assign","id":"id_sm_1c","name":"daftar[1].nilai","value":"95"},{"@type":"Assign","id":"id_sm_2a","name":"daftar[2].nim","value":"\"230103\""},{"@type":"Assign","id":"id_sm_2b","name":"daftar[2].nama","value":"\"Budi\""},{"@type":"Assign","id":"id_sm_2c","name":"daftar[2].nilai","value":"88"},{"@type":"Call","id":"id_sm_sort","value":"urutkanNilai(daftar, 3)"},{"@type":"Declare","id":"id_sm_i","name":"i","tpe":"Integer","initValue":"0","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Output","id":"id_sm_hdr","value":"\"=== Peringkat Nilai Mahasiswa ===\"","newline":true},{"@type":"ForLoop","id":"id_sm_for","varName":"i","start":"0","incr":"1","end":"2","body":{"id":"id_sm_fb","statements":[{"@type":"Output","id":"id_sm_out","value":"\"Peringkat \" + (i + 1) + \": \" + daftar[i].nama + \" (\" + daftar[i].nim + \") - Nilai \" + daftar[i].nilai","newline":true}]}},{"@type":"Return","id":"id_sm_r","maybeValue":null}]},"config":{"showDebugVars":true,"useInputPrompt":false,"echoEnteredValue":false,"showIoBtns":true,"showFunctions":true,"lang":"c++","showGenCode":true}}"#;

const EX_VECTOR_DINAMIS: &str = r#"{"id":"id_vec_dinamis_01","name":"Vector_Dinamis","version":"0.3","revision":1,"structs":[],"functions":[],"main":{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{"@type":"Begin","id":"id_vb"},{"@type":"Comment","id":"id_vc","text":"Demo pustaka C++ <vector>: pushBack, vecInsert, vecSort, vecReverse, popBack, vecSum, vecJoin"},{"@type":"Declare","id":"id_vd1","name":"v","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},{"@type":"Call","id":"id_vp1","value":"pushBack(v, 40)"},{"@type":"Call","id":"id_vp2","value":"pushBack(v, 10)"},{"@type":"Call","id":"id_vp3","value":"pushBack(v, 35)"},{"@type":"Call","id":"id_vp4","value":"pushBack(v, 20)"},{"@type":"Call","id":"id_vi1","value":"vecInsert(v, 1, 25)"},{"@type":"Output","id":"id_vo1","value":"\"Awal (\" + vecSize(v) + \" elemen): [\" + vecJoin(v, \", \") + \"]\"","newline":true},{"@type":"Call","id":"id_vs","value":"vecSort(v)"},{"@type":"Output","id":"id_vo2","value":"\"Setelah vecSort: [\" + vecJoin(v, \", \") + \"]\"","newline":true},{"@type":"Output","id":"id_vo3","value":"\"front=\" + vecFront(v) + \", back=\" + vecBack(v) + \", min=\" + vecMin(v) + \", max=\" + vecMax(v) + \", sum=\" + vecSum(v)","newline":true},{"@type":"Declare","id":"id_vpop","name":"terhapus","tpe":"Integer","initValue":"popBack(v)","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Call","id":"id_vrev","value":"vecReverse(v)"},{"@type":"Output","id":"id_vo4","value":"\"popBack=\" + terhapus + \" | setelah vecReverse: [\" + vecJoin(v, \", \") + \"]\"","newline":true},{"@type":"Output","id":"id_vo5","value":"\"Cari 25 -> indeks \" + vecFind(v, 25) + \" (ada? \" + vecContains(v, 25) + \")\"","newline":true},{"@type":"Return","id":"id_vr","maybeValue":null}]},"config":{"showDebugVars":true,"useInputPrompt":false,"echoEnteredValue":false,"showIoBtns":true,"showFunctions":true,"lang":"c++","showGenCode":true}}"#;

const EX_STL_DATA_STRUCTURES: &str = r#"{"id":"id_stl_p2_01","name":"Struktur_Data_STL","version":"0.3","revision":1,"structs":[{"id":"id_st_mhs2","name":"Mahasiswa","fields":[{"id":"id_f_nim","name":"nim","tpe":"String"},{"id":"id_f_nama","name":"nama","tpe":"String"},{"id":"id_f_nilai","name":"nilai","tpe":"Integer"},{"id":"id_f_tugas","name":"tugas","tpe":"IntegerArray"}]}],"functions":[],"main":{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{"@type":"Begin","id":"id_p2_b"},{"@type":"Comment","id":"id_p2_c","text":"Demo Struct Constructor, Array dalam Struct, vecSortByDesc, Stack, Queue & Map"},{"@type":"Declare","id":"id_p2_d1","name":"daftar","tpe":"StructArray","structName":"Mahasiswa","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},{"@type":"Call","id":"id_p2_c1","value":"pushBack(daftar, Mahasiswa(\"230101\", \"Andi\", 78))"},{"@type":"Call","id":"id_p2_c2","value":"pushBack(daftar, Mahasiswa(\"230102\", \"Citra\", 95))"},{"@type":"Call","id":"id_p2_c3","value":"pushBack(daftar, Mahasiswa(\"230103\", \"Budi\", 88))"},{"@type":"Call","id":"id_p2_t1","value":"pushBack(daftar[0].tugas, 80)"},{"@type":"Call","id":"id_p2_t2","value":"pushBack(daftar[0].tugas, 90)"},{"@type":"Output","id":"id_p2_o0","value":"\"Rata tugas Andi: \" + fixed(vecAvg(daftar[0].tugas), 1)","newline":true},{"@type":"Call","id":"id_p2_sort","value":"vecSortByDesc(daftar, \"nilai\")"},{"@type":"Declare","id":"id_p2_pos","name":"posBudi","tpe":"Integer","initValue":"vecFindBy(daftar, \"nim\", \"230103\")","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Output","id":"id_p2_o1","value":"\"Juara 1: \" + daftar[0].nama + \" (\" + daftar[0].nilai + \") | Budi di indeks \" + posBudi","newline":true},{"@type":"Declare","id":"id_p2_stk","name":"tumpukan","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},{"@type":"Call","id":"id_p2_sp1","value":"stackPush(tumpukan, 10)"},{"@type":"Call","id":"id_p2_sp2","value":"stackPush(tumpukan, 20)"},{"@type":"Call","id":"id_p2_sp3","value":"stackPush(tumpukan, 30)"},{"@type":"Output","id":"id_p2_o2","value":"\"Stack pop (LIFO): \" + stackPop(tumpukan) + \", top sekarang: \" + stackTop(tumpukan)","newline":true},{"@type":"Declare","id":"id_p2_que","name":"antrean","tpe":"StringArray","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},{"@type":"Call","id":"id_p2_qp1","value":"queuePush(antrean, \"A1\")"},{"@type":"Call","id":"id_p2_qp2","value":"queuePush(antrean, \"A2\")"},{"@type":"Call","id":"id_p2_qp3","value":"queuePush(antrean, \"A3\")"},{"@type":"Output","id":"id_p2_o3","value":"\"Queue pop (FIFO): \" + queuePop(antrean) + \", depan sekarang: \" + queueFront(antrean)","newline":true},{"@type":"Declare","id":"id_p2_map","name":"skor","tpe":"Map","initValue":null,"lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Call","id":"id_p2_ms1","value":"mapSet(skor, \"Andi\", 78)"},{"@type":"Call","id":"id_p2_ms2","value":"mapSet(skor, \"Citra\", 95)"},{"@type":"Call","id":"id_p2_ms3","value":"mapSet(skor, \"Budi\", mapGetOr(skor, \"Budi\", 80) + 8)"},{"@type":"Output","id":"id_p2_o4","value":"\"Map (\" + mapSize(skor) + \"): Citra=\" + mapGet(skor, \"Citra\") + \", Budi=\" + mapGet(skor, \"Budi\") + \" | ada Dini? \" + mapHas(skor, \"Dini\")","newline":true},{"@type":"Return","id":"id_p2_r","maybeValue":null}]},"config":{"showDebugVars":true,"useInputPrompt":false,"echoEnteredValue":false,"showIoBtns":true,"showFunctions":true,"lang":"c++","showGenCode":true}}"#;

const EX_RECURSION: &str = r#"{"id":"id_rec_tpl_01","name":"Rekursi Faktorial & Deret","version":"0.3","revision":1,"structs":[],"functions":[{"rawId":"id_fn_fakt","name":"faktorial","tpe":"Integer","parameters":[{"id":"id_fp_n","name":"n","tpe":"Integer"}],"statements":[{"@type":"Begin","id":"id_fb_1"},{"@type":"If","id":"id_fif_1","condition":"n <= 1","trueBlock":{"id":"id_ft_1","statements":[{"@type":"Return","id":"id_fr_base","maybeValue":"1"}]},"falseBlock":{"id":"id_ff_1","statements":[{"@type":"Return","id":"id_fr_rec","maybeValue":"n * faktorial(n - 1)"}]}},{"@type":"Return","id":"id_fr_end","maybeValue":"1"}]},{"rawId":"id_fn_deret","name":"buatDeret","tpe":"IntegerArray","parameters":[{"id":"id_dp_n","name":"n","tpe":"Integer"}],"statements":[{"@type":"Begin","id":"id_db_1"},{"@type":"Declare","id":"id_dd_1","name":"arr","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},{"@type":"If","id":"id_dif_1","condition":"n <= 0","trueBlock":{"id":"id_dt_1","statements":[{"@type":"Return","id":"id_dr_base","maybeValue":"arr"}]},"falseBlock":{"id":"id_df_1","statements":[{"@type":"Assign","id":"id_da_1","name":"arr","value":"buatDeret(n - 1)"},{"@type":"Call","id":"id_dc_1","value":"pushBack(arr, n * 10)"},{"@type":"Return","id":"id_dr_rec","maybeValue":"arr"}]}},{"@type":"Return","id":"id_dr_end","maybeValue":"arr"}]}],"main":{"rawId":"main","name":"main","tpe":"Void","parameters":[],"statements":[{"@type":"Begin","id":"id_rm_b"},{"@type":"Comment","id":"id_rm_c","text":"Contoh rekursi skalar (faktorial) dan rekursi yang mengembalikan array"},{"@type":"Declare","id":"id_rm_d1","name":"f","tpe":"Integer","initValue":"faktorial(5)","lengthValue":-1,"lengthValue1":"","lengthValue2":""},{"@type":"Output","id":"id_rm_o1","value":"\"5! = \" + f","newline":true},{"@type":"Declare","id":"id_rm_d2","name":"deret","tpe":"IntegerArray","initValue":null,"lengthValue":-1,"lengthValue1":"0","lengthValue2":""},{"@type":"Assign","id":"id_rm_a2","name":"deret","value":"buatDeret(4)"},{"@type":"Output","id":"id_rm_o2","value":"\"Deret rekursif: [\" + vecJoin(deret, \", \") + \"]\"","newline":true},{"@type":"Return","id":"id_rm_r","maybeValue":null}]},"config":{"showDebugVars":true,"useInputPrompt":false,"echoEnteredValue":false,"showIoBtns":true,"showFunctions":true,"lang":"python","showGenCode":true}}"#;

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn fnv1a_hash(chunks: &[&[u8]]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for chunk in chunks {
        for &b in *chunk {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    format!("{h:016x}")
}

fn file_sig(p: &Path) -> (u64, u128) {
    let Ok(m) = std::fs::metadata(p) else {
        return (0, 0);
    };
    let mt = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    (m.len(), mt)
}

/// Content-addressed version tag for the WASM bundle (`flowrun_wasm_bg.wasm` + `flowrun_wasm.js`).
/// Recomputes automatically whenever either file changes on disk so Cloudflare/browsers
/// never pair a stale cached JS glue file with a newly built `.wasm`.
type WasmSig = (u64, u128, u64, u128);
type WasmCacheEntry = Option<(WasmSig, String)>;

fn wasm_version_tag() -> String {
    static CACHE: OnceLock<Mutex<WasmCacheEntry>> = OnceLock::new();
    let (static_root, _) = static_roots();
    let wasm_path = static_root.join("wasm/flowrun_wasm_bg.wasm");
    let js_path = static_root.join("wasm/flowrun_wasm.js");
    let (wl, wm) = file_sig(&wasm_path);
    let (jl, jm) = file_sig(&js_path);
    let sig = (wl, wm, jl, jm);
    let lock = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = lock.lock() {
        if let Some((cached_sig, tag)) = guard.as_ref() {
            if *cached_sig == sig {
                return tag.clone();
            }
        }
    }
    let wb = std::fs::read(&wasm_path).unwrap_or_default();
    let jb = std::fs::read(&js_path).unwrap_or_default();
    let tag = if wb.is_empty() && jb.is_empty() {
        "dev".to_string()
    } else {
        fnv1a_hash(&[&wb, &jb])
    };
    if let Ok(mut guard) = lock.lock() {
        *guard = Some((sig, tag.clone()));
    }
    tag
}

fn rendered_editor_html() -> String {
    WASM_EDITOR_HTML.replace("__WASM_VER__", &wasm_version_tag())
}

/// The Rust/WASM editor page: same engine, served entirely by this binary
/// (the .wasm and its JS glue live in docs/static/wasm/).
const WASM_EDITOR_HTML: &str = include_str!("wasm_editor.html");

const MAX_CONCURRENT_CONNS: usize = 128;
static ACTIVE_CONNS: AtomicUsize = AtomicUsize::new(0);

struct ConnGuard;

impl Drop for ConnGuard {
    fn drop(&mut self) {
        ACTIVE_CONNS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn try_acquire_conn() -> Option<ConnGuard> {
    let mut cur = ACTIVE_CONNS.load(Ordering::Acquire);
    loop {
        if cur >= MAX_CONCURRENT_CONNS {
            return None;
        }
        match ACTIVE_CONNS.compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => return Some(ConnGuard),
            Err(next) => cur = next,
        }
    }
}

fn main() {
    let addr = std::env::var("FLOWRUN_API_ADDR").unwrap_or_else(|_| "0.0.0.0:8088".into());
    let listener = TcpListener::bind(&addr).expect("bind");
    eprintln!("flowrun-api listening on {addr}");
    for mut stream in listener.incoming().flatten() {
        let Some(guard) = try_acquire_conn() else {
            let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(2)));
            let _ = respond(
                &mut stream,
                "503 Service Unavailable",
                "application/json",
                &json_error("server busy"),
            );
            continue;
        };
        std::thread::spawn(move || {
            let _guard = guard;
            let _ = handle(stream);
        });
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
    cookie: String,
    body: String,
    accept_gzip: bool,
    is_https: bool,
}

fn read_request(mut stream: &TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    // Read until end of headers, then the body per Content-Length.
    let header_end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_headers_end(&buf) {
            break pos;
        }
        if buf.len() > 1 << 20 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    // split path and optional query string
    let raw_target = parts.next()?;
    let (path, query) = match raw_target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (raw_target.to_string(), String::new()),
    };
    let mut content_length = 0usize;
    let mut accept_gzip = false;
    let mut is_https = false;
    let mut cookie = String::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let n = name.trim();
        let v = value.trim();
        if n.eq_ignore_ascii_case("content-length") {
            content_length = v.parse().unwrap_or(0);
        }
        if n.eq_ignore_ascii_case("accept-encoding") {
            accept_gzip = v.split(',').any(|e| e.trim().eq_ignore_ascii_case("gzip"));
        }
        if n.eq_ignore_ascii_case("x-forwarded-proto")
            && v.split(',')
                .next()
                .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
        {
            is_https = true;
        }
        if n.eq_ignore_ascii_case("cf-visitor") && v.contains("\"https\"") {
            is_https = true;
        }
        if n.eq_ignore_ascii_case("cookie") {
            if !cookie.is_empty() {
                cookie.push_str("; ");
            }
            cookie.push_str(v);
        }
    }
    if content_length > 8 << 20 {
        return None;
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Some(Request {
        method,
        path,
        query,
        cookie,
        body: String::from_utf8_lossy(&body).into_owned(),
        accept_gzip,
        is_https,
    })
}

fn find_headers_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    respond_extra(stream, status, content_type, "", body)
}

fn respond_extra(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: &str,
    body: &str,
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-store, private\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    Ok(())
}

/// 302 with a RELATIVE Location: works both behind the nginx `/flowrun/`
/// prefix and on the direct tailnet URL.
fn redirect(stream: &mut TcpStream, location: &str) -> std::io::Result<()> {
    redirect_extra(stream, location, "")
}

fn redirect_extra(
    stream: &mut TcpStream,
    location: &str,
    extra_headers: &str,
) -> std::io::Result<()> {
    let body = format!("moved to {location}");
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nCache-Control: no-store\r\n{extra_headers}Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    Ok(())
}

fn json_error(msg: &str) -> String {
    let mut map = BTreeMap::new();
    map.insert("error", msg);
    serde_json::to_string(&map).unwrap_or_default()
}

fn respond_head_only(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    content_len: usize,
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-store, private\r\nContent-Length: {content_len}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())
}

fn redirect_head_only(stream: &mut TcpStream, location: &str) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 302 Found\r\nLocation: {location}\r\nCache-Control: no-store\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())
}

fn handle(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(std::time::Duration::from_secs(10)))?;
    let Some(req) = read_request(&stream) else {
        return Ok(());
    };
    let is_head = req.method == "HEAD";
    let method = if is_head { "GET" } else { req.method.as_str() };
    match (method, req.path.as_str()) {
        // The Rust/WASM editor is served directly at the base URL (no /wasm/ prefix needed).
        ("GET", "/") | ("GET", "/index.html") => {
            let html = rendered_editor_html();
            if is_head {
                respond_head_only(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    html.len(),
                )
            } else {
                respond(&mut stream, "200 OK", "text/html; charset=utf-8", &html)
            }
        }
        // Backwards-compatible redirect from legacy /wasm or /wasm/ links to root, preserving query string.
        ("GET", "/wasm") => {
            let loc = if req.query.is_empty() {
                "./".to_string()
            } else {
                format!("./?{}", req.query)
            };
            if is_head {
                redirect_head_only(&mut stream, &loc)
            } else {
                redirect(&mut stream, &loc)
            }
        }
        ("GET", "/wasm/") => {
            let loc = if req.query.is_empty() {
                "../".to_string()
            } else {
                format!("../?{}", req.query)
            };
            if is_head {
                redirect_head_only(&mut stream, &loc)
            } else {
                redirect(&mut stream, &loc)
            }
        }
        // The original Scala.js editor, kept as the codegen reference.
        ("GET", "/legacy") => {
            if is_head {
                redirect_head_only(&mut stream, "./legacy/")
            } else {
                redirect(&mut stream, "./legacy/")
            }
        }
        ("GET", "/legacy/") => match demo_html() {
            Some(html) => {
                if is_head {
                    respond_head_only(
                        &mut stream,
                        "200 OK",
                        "text/html; charset=utf-8",
                        html.len(),
                    )
                } else {
                    respond(&mut stream, "200 OK", "text/html; charset=utf-8", &html)
                }
            }
            None => respond(
                &mut stream,
                "500 Internal Server Error",
                "application/json",
                &json_error("editor assets not found; set FLOWRUN_REPO"),
            ),
        },
        ("GET", "/playground") => {
            let p = page();
            if is_head {
                respond_head_only(&mut stream, "200 OK", "text/html; charset=utf-8", p.len())
            } else {
                respond(&mut stream, "200 OK", "text/html; charset=utf-8", p)
            }
        }
        ("GET", "/health") => {
            let body = "{\"status\":\"ok\"}";
            if is_head {
                respond_head_only(&mut stream, "200 OK", "application/json", body.len())
            } else {
                respond(&mut stream, "200 OK", "application/json", body)
            }
        }
        ("GET", "/api/sample") => {
            let body = serde_json::json!({ "program": SAMPLE }).to_string();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("GET", "/api/auth/config") => handle_auth_config(&mut stream),
        ("GET", "/api/auth/me") => handle_auth_me(&mut stream, &req),
        ("POST", "/api/auth/google") => handle_auth_google_token(&mut stream, &req),
        ("POST", "/api/auth/logout") => handle_auth_logout(&mut stream, &req),
        ("GET", "/auth/google") => handle_oauth_google_start(&mut stream),
        ("GET", "/auth/google/callback") => handle_oauth_google_callback(&mut stream, &req),
        ("GET", "/api/examples") => {
            let body = examples_json();
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("GET", "/api/programs") => {
            let user = current_user(&req);
            let cfg = load_oauth_config();
            let body = list_programs_json(user.as_ref(), cfg.google_enabled());
            respond(&mut stream, "200 OK", "application/json", &body)
        }
        ("POST", "/api/programs") => {
            let user = current_user(&req);
            handle_save_program(&mut stream, None, &req.body, user.as_ref())
        }
        ("POST", "/api/run") => {
            let parsed: serde_json::Value = match serde_json::from_str(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        &json_error(&e.to_string()),
                    )
                }
            };
            let Some(program_text) = parsed.get("program").and_then(|v| v.as_str()) else {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("missing 'program'"),
                );
            };
            match Program::from_json(program_text) {
                Ok(program) => match flowrun_core::interpreter::run_program(&program) {
                    Ok((output, _symbols)) => {
                        let body = serde_json::json!({ "output": output }).to_string();
                        respond(&mut stream, "200 OK", "application/json", &body)
                    }
                    Err(e) => {
                        let body = serde_json::json!({ "error": e.to_string() }).to_string();
                        respond(
                            &mut stream,
                            "422 Unprocessable Entity",
                            "application/json",
                            &body,
                        )
                    }
                },
                Err(e) => {
                    let body = serde_json::json!({ "error": e.to_string() }).to_string();
                    respond(&mut stream, "400 Bad Request", "application/json", &body)
                }
            }
        }
        ("POST", "/api/codegen") => {
            let parsed: serde_json::Value = match serde_json::from_str(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        &json_error(&e.to_string()),
                    )
                }
            };
            let Some(program_text) = parsed.get("program").and_then(|v| v.as_str()) else {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("missing 'program'"),
                );
            };
            let lang = parsed
                .get("lang")
                .and_then(|v| v.as_str())
                .unwrap_or("python");
            let Some(language) = parse_language(lang) else {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error("unknown language"),
                );
            };
            match Program::from_json(program_text) {
                Ok(program) => match flowrun_codegen::generate(&program, language) {
                    Ok(res) => {
                        let body = serde_json::json!({ "code": res.text() }).to_string();
                        respond(&mut stream, "200 OK", "application/json", &body)
                    }
                    Err(e) => {
                        let body = serde_json::json!({ "error": e }).to_string();
                        respond(
                            &mut stream,
                            "422 Unprocessable Entity",
                            "application/json",
                            &body,
                        )
                    }
                },
                Err(e) => {
                    let body = serde_json::json!({ "error": e.to_string() }).to_string();
                    respond(&mut stream, "400 Bad Request", "application/json", &body)
                }
            }
        }
        _ => {
            // Short share links: /p/<id> or /programs/<id> -> ../?p=<id>[&view=1]
            if method == "GET" {
                let share_id = req
                    .path
                    .strip_prefix("/p/")
                    .or_else(|| req.path.strip_prefix("/programs/"))
                    .map(|s| s.trim_end_matches("/view").trim_end_matches('/'));
                if let Some(id) = share_id {
                    if is_valid_id(id) {
                        let view = req.path.ends_with("/view")
                            || req
                                .query
                                .split('&')
                                .any(|kv| kv == "view=1" || kv == "readonly=1");
                        let depth = req.path.matches('/').count().saturating_sub(1);
                        let up = "../".repeat(depth);
                        let loc = if view {
                            format!("{up}?p={id}&view=1")
                        } else {
                            format!("{up}?p={id}")
                        };
                        return if is_head {
                            redirect_head_only(&mut stream, &loc)
                        } else {
                            redirect(&mut stream, &loc)
                        };
                    }
                }
            }
            // /api/programs/<id> CRUD
            if let Some(id) = req.path.strip_prefix("/api/programs/") {
                let id = id.trim_end_matches('/');
                if !is_valid_id(id) {
                    return respond(
                        &mut stream,
                        "400 Bad Request",
                        "application/json",
                        &json_error("invalid program id"),
                    );
                }
                let user = current_user(&req);
                match req.method.as_str() {
                    "GET" => return handle_get_program(&mut stream, id, user.as_ref()),
                    "PUT" => {
                        return handle_save_program(
                            &mut stream,
                            Some(id),
                            &req.body,
                            user.as_ref(),
                        );
                    }
                    "PATCH" => {
                        return handle_patch_program(&mut stream, id, &req.body, user.as_ref());
                    }
                    "DELETE" => return handle_delete_program(&mut stream, id, user.as_ref()),
                    _ => {
                        return respond(
                            &mut stream,
                            "405 Method Not Allowed",
                            "application/json",
                            &json_error("method not allowed"),
                        );
                    }
                }
            }
            // static editor assets: /vendor/*, /scripts/*, /flowrun.css, /main.css, /images/*
            if method == "GET" {
                // `/legacy/<asset>` serves the same files as `/<asset>`, so the
                // legacy page's relative URLs resolve on every host.
                let asset_path = req
                    .path
                    .strip_prefix("/legacy")
                    .filter(|p| p.starts_with('/'))
                    .unwrap_or(&req.path);
                if let Some((gzipped, resp)) = serve_static(asset_path, req.accept_gzip) {
                    let has_ver = query_param(&req.query, "v").is_some_and(|v| !v.is_empty());
                    return respond_bytes(
                        &mut stream,
                        resp.0,
                        resp.1,
                        resp.2,
                        gzipped,
                        is_head,
                        has_ver,
                    );
                }
            }
            respond(
                &mut stream,
                "404 Not Found",
                "application/json",
                &json_error("not found"),
            )
        }
    }
}

type StaticResponse = (&'static str, &'static str, Vec<u8>);

/// Repo layout: `<repo>/docs/static/<file>`; the editor HTML references site-root paths.
fn static_roots() -> (std::path::PathBuf, std::path::PathBuf) {
    let repo = std::env::var("FLOWRUN_REPO")
        .unwrap_or_else(|_| "/home/ubuntu/projects/flowrun-rust".into());
    (
        std::path::Path::new(&repo).join("docs/static"),
        std::path::Path::new(&repo).join("docs/_layouts/demo.html"),
    )
}

fn demo_html() -> Option<String> {
    let (_, demo) = static_roots();
    // demo.html is a Jekyll layout: the single `{{page.content}}` slot receives
    // the page body — here the blank editor instance div.
    let html = std::fs::read_to_string(demo).ok()?;
    Some(
        html.replace("{{page.content}}", "<div class=\"flowrun-instance\"></div>")
            // Relative asset URLs: the page is served at `/legacy/` (direct) and
            // at `/flowrun/legacy/` behind nginx, so absolute `/vendor/...`
            // would escape the proxy prefix and 404 at the domain root.
            .replace("href=\"/", "href=\"")
            .replace("src=\"/", "src=\""),
    )
}

fn content_type_of(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn serve_static(path: &str, accept_gzip: bool) -> Option<(bool, StaticResponse)> {
    if path.contains("..") {
        return None;
    }
    let (static_root, _) = static_roots();
    let rel = path.trim_start_matches('/');
    let full = static_root.join(rel);
    let meta = std::fs::metadata(&full).ok()?;
    if !meta.is_file() {
        return None;
    }
    if meta.len() > 32 << 20 {
        return None;
    }
    // Prefer the precompressed sibling (`file.gz`) when the client accepts it AND
    // the `.gz` file is at least as new as the uncompressed source file.
    if accept_gzip {
        let gz_path = static_root.join(format!("{rel}.gz"));
        let gz_fresh = std::fs::metadata(&gz_path)
            .ok()
            .and_then(|gm| Some((gm.modified().ok()?, meta.modified().ok()?)))
            .is_some_and(|(gm, sm)| gm >= sm);
        if gz_fresh {
            if let Ok(gz) = std::fs::read(&gz_path) {
                return Some((true, (content_type_of(rel), "200 OK", gz)));
            }
        }
    }
    let body = std::fs::read(&full).ok()?;
    Some((false, (content_type_of(rel), "200 OK", body)))
}

fn respond_bytes(
    stream: &mut TcpStream,
    content_type: &str,
    status: &str,
    body: Vec<u8>,
    gzipped: bool,
    head_only: bool,
    immutable: bool,
) -> std::io::Result<()> {
    let encoding = if gzipped {
        "Content-Encoding: gzip\r\n"
    } else {
        ""
    };
    let cache = if immutable {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache, no-store, must-revalidate"
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: {cache}\r\nVary: Accept-Encoding\r\n{encoding}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(&body)?;
    }
    Ok(())
}

fn data_root() -> PathBuf {
    if let Ok(dir) = std::env::var("FLOWRUN_DATA_DIR") {
        let p = PathBuf::from(dir);
        if p.file_name().and_then(|s| s.to_str()) == Some("programs") {
            return p.parent().unwrap_or(&p).to_path_buf();
        }
        return p;
    }
    let repo = std::env::var("FLOWRUN_REPO")
        .unwrap_or_else(|_| "/home/ubuntu/projects/flowrun-rust".into());
    PathBuf::from(repo).join("data")
}

fn programs_dir() -> PathBuf {
    data_root().join("programs")
}

fn sessions_dir() -> PathBuf {
    data_root().join("sessions")
}

fn oauth_states_dir() -> PathBuf {
    data_root().join("oauth_states")
}

#[derive(Clone, Debug)]
struct OAuthConfig {
    google_client_id: Option<String>,
    google_client_secret: Option<String>,
    public_base_url: String,
}

impl OAuthConfig {
    fn google_enabled(&self) -> bool {
        self.google_client_id
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
    }

    fn oauth_redirect_enabled(&self) -> bool {
        self.google_enabled()
            && self
                .google_client_secret
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }
}

fn load_oauth_config() -> OAuthConfig {
    let mut client_id = std::env::var("GOOGLE_CLIENT_ID")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut client_secret = std::env::var("GOOGLE_CLIENT_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let mut public_base = std::env::var("FLOWRUN_PUBLIC_BASE")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "https://api.sltwn.sbs/flowrun".to_string());

    let cfg_path = data_root().join("oauth.json");
    if let Ok(raw) = std::fs::read_to_string(&cfg_path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if client_id.is_none() {
                client_id = v
                    .get("googleClientId")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if client_secret.is_none() {
                client_secret = v
                    .get("googleClientSecret")
                    .and_then(|x| x.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
            }
            if let Some(b) = v
                .get("publicBaseUrl")
                .and_then(|x| x.as_str())
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty())
            {
                public_base = b;
            }
        }
    }

    OAuthConfig {
        google_client_id: client_id,
        google_client_secret: client_secret,
        public_base_url: public_base,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AuthUser {
    sub: String,
    email: String,
    name: String,
    picture: String,
}

fn is_valid_token(tok: &str) -> bool {
    tok.len() == 64 && tok.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_valid_sub(sub: &str) -> bool {
    !sub.is_empty()
        && sub.len() <= 128
        && sub
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn generate_random_hex(num_bytes: usize) -> String {
    let mut bytes = vec![0u8; num_bytes];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok();
    if !filled {
        let mut x = now_secs()
            ^ ID_SEQ
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for b in &mut bytes {
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x ^= x >> 27;
            *b = (x & 0xff) as u8;
        }
    }
    let mut out = String::with_capacity(num_bytes * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn extract_cookie<'a>(cookie_header: &'a str, name: &str) -> Option<&'a str> {
    for part in cookie_header.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=') {
            if k.trim() == name {
                let val = v.trim().trim_matches('"');
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(url_decode(v));
            }
        }
    }
    None
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                    if let Ok(val) = u8::from_str_radix(hex, 16) {
                        out.push(val);
                        i += 3;
                        continue;
                    }
                }
                out.push(b'%');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn atomic_write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", ID_SEQ.fetch_add(1, Ordering::Relaxed)));
    if let Err(e) = std::fs::write(&tmp, content).and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn create_session_in(root: &Path, user: &AuthUser) -> std::io::Result<String> {
    let token = generate_random_hex(32);
    let now = now_secs();
    let expires = now + SESSION_TTL_SECS;
    let sess = serde_json::json!({
        "token": token,
        "sub": user.sub,
        "email": user.email,
        "name": user.name,
        "picture": user.picture,
        "createdAt": now,
        "expiresAt": expires,
    });
    let sess_path = root.join("sessions").join(format!("{token}.json"));
    atomic_write(&sess_path, sess.to_string().as_bytes())?;

    if is_valid_sub(&user.sub) {
        let user_path = root.join("users").join(format!("{}.json", user.sub));
        let created_at = std::fs::read_to_string(&user_path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("createdAt").and_then(|x| x.as_u64()))
            .unwrap_or(now);
        let urec = serde_json::json!({
            "sub": user.sub,
            "email": user.email,
            "name": user.name,
            "picture": user.picture,
            "createdAt": created_at,
            "lastLoginAt": now,
        });
        let _ = atomic_write(&user_path, urec.to_string().as_bytes());
    }

    Ok(token)
}

fn load_session_in(root: &Path, token: &str) -> Option<AuthUser> {
    if !is_valid_token(token) {
        return None;
    }
    let path = root.join("sessions").join(format!("{token}.json"));
    let raw = std::fs::read_to_string(&path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let expires = v.get("expiresAt").and_then(|x| x.as_u64()).unwrap_or(0);
    if expires <= now_secs() {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    let sub = v.get("sub").and_then(|x| x.as_str())?.to_string();
    let email = v
        .get("email")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or(&email)
        .to_string();
    let picture = v
        .get("picture")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    Some(AuthUser {
        sub,
        email,
        name,
        picture,
    })
}

fn current_user(req: &Request) -> Option<AuthUser> {
    let tok = extract_cookie(&req.cookie, SESSION_COOKIE_NAME)?;
    load_session_in(&data_root(), tok)
}

fn session_cookie_header(token: &str, is_https: bool) -> String {
    let sec = if is_https { "; Secure" } else { "" };
    format!(
        "Set-Cookie: {SESSION_COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax{sec}; Max-Age={SESSION_TTL_SECS}\r\n"
    )
}

fn clear_session_cookie_header(is_https: bool) -> String {
    let sec = if is_https { "; Secure" } else { "" };
    format!(
        "Set-Cookie: {SESSION_COOKIE_NAME}=; Path=/; HttpOnly; SameSite=Lax{sec}; Max-Age=0\r\n"
    )
}

fn verify_google_id_token(id_token: &str, expected_client_id: &str) -> Result<AuthUser, String> {
    let tok = id_token.trim();
    if !(64..=8192).contains(&tok.len())
        || !tok
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err("format token Google tidak valid".into());
    }
    let url = format!("https://oauth2.googleapis.com/tokeninfo?id_token={tok}");
    let out = Command::new("/usr/bin/curl")
        .args(["-sS", "--max-time", "10", &url])
        .output()
        .map_err(|e| format!("gagal menghubungi Google: {e}"))?;
    if !out.status.success() {
        return Err("gagal verifikasi token ke Google".into());
    }
    let body = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value =
        serde_json::from_str(&body).map_err(|_| "respons Google tidak valid".to_string())?;
    if let Some(err) = v.get("error_description").or_else(|| v.get("error")) {
        return Err(format!(
            "token Google ditolak: {}",
            err.as_str().unwrap_or("invalid")
        ));
    }
    let aud = v.get("aud").and_then(|x| x.as_str()).unwrap_or("");
    if aud != expected_client_id {
        return Err("Client ID token Google tidak cocok".into());
    }
    let iss = v.get("iss").and_then(|x| x.as_str()).unwrap_or("");
    if iss != "https://accounts.google.com" && iss != "accounts.google.com" {
        return Err("issuer token Google tidak valid".into());
    }
    let exp = v
        .get("exp")
        .and_then(|x| {
            x.as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .or_else(|| x.as_u64())
        })
        .unwrap_or(0);
    if exp <= now_secs() {
        return Err("token Google sudah kedaluwarsa".into());
    }
    let email_verified = match v.get("email_verified") {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s == "true",
        _ => false,
    };
    if !email_verified {
        return Err("email Google belum terverifikasi".into());
    }
    let sub = v
        .get("sub")
        .and_then(|x| x.as_str())
        .filter(|s| is_valid_sub(s))
        .ok_or_else(|| "ID pengguna Google tidak valid".to_string())?
        .to_string();
    let email = v
        .get("email")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "email Google tidak ditemukan".to_string())?
        .to_string();
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(&email)
        .to_string();
    let picture = v
        .get("picture")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    Ok(AuthUser {
        sub,
        email,
        name,
        picture,
    })
}

fn user_to_json(u: &AuthUser) -> serde_json::Value {
    serde_json::json!({
        "sub": u.sub,
        "email": u.email,
        "name": u.name,
        "picture": u.picture,
    })
}

fn handle_auth_config(stream: &mut TcpStream) -> std::io::Result<()> {
    let cfg = load_oauth_config();
    let body = serde_json::json!({
        "googleEnabled": cfg.google_enabled(),
        "googleClientId": cfg.google_client_id,
        "oauthRedirectEnabled": cfg.oauth_redirect_enabled(),
        "redirectUri": format!("{}/auth/google/callback", cfg.public_base_url),
    })
    .to_string();
    respond(stream, "200 OK", "application/json", &body)
}

fn handle_auth_me(stream: &mut TcpStream, req: &Request) -> std::io::Result<()> {
    let cfg = load_oauth_config();
    let user = current_user(req);
    let body = serde_json::json!({
        "authenticated": user.is_some(),
        "googleEnabled": cfg.google_enabled(),
        "user": user.as_ref().map(user_to_json),
    })
    .to_string();
    respond(stream, "200 OK", "application/json", &body)
}

fn handle_auth_google_token(stream: &mut TcpStream, req: &Request) -> std::io::Result<()> {
    let body = &req.body;
    let cfg = load_oauth_config();
    let Some(client_id) = cfg.google_client_id.as_deref() else {
        return respond(
            stream,
            "503 Service Unavailable",
            "application/json",
            &json_error("GOOGLE_CLIENT_ID belum dikonfigurasi di server"),
        );
    };
    let parsed: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error(&e.to_string()),
            );
        }
    };
    let Some(credential) = parsed.get("credential").and_then(|v| v.as_str()) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("missing 'credential'"),
        );
    };
    let user = match verify_google_id_token(credential, client_id) {
        Ok(u) => u,
        Err(msg) => {
            return respond(
                stream,
                "401 Unauthorized",
                "application/json",
                &json_error(&msg),
            );
        }
    };
    let token = match create_session_in(&data_root(), &user) {
        Ok(t) => t,
        Err(e) => {
            return respond(
                stream,
                "500 Internal Server Error",
                "application/json",
                &json_error(&format!("gagal membuat sesi: {e}")),
            );
        }
    };
    let resp_body = serde_json::json!({
        "authenticated": true,
        "user": user_to_json(&user),
    })
    .to_string();
    respond_extra(
        stream,
        "200 OK",
        "application/json",
        &session_cookie_header(&token, req.is_https),
        &resp_body,
    )
}

fn handle_auth_logout(stream: &mut TcpStream, req: &Request) -> std::io::Result<()> {
    if let Some(tok) = extract_cookie(&req.cookie, SESSION_COOKIE_NAME) {
        if is_valid_token(tok) {
            let _ = std::fs::remove_file(sessions_dir().join(format!("{tok}.json")));
        }
    }
    respond_extra(
        stream,
        "200 OK",
        "application/json",
        &clear_session_cookie_header(req.is_https),
        "{\"authenticated\":false}",
    )
}

fn handle_oauth_google_start(stream: &mut TcpStream) -> std::io::Result<()> {
    let cfg = load_oauth_config();
    let Some(client_id) = cfg.google_client_id.as_deref() else {
        return redirect(stream, "../?login_err=not_configured");
    };
    if !cfg.oauth_redirect_enabled() {
        return redirect(stream, "../?login_err=use_gis");
    }
    let state = generate_random_hex(24);
    let state_path = oauth_states_dir().join(format!("{state}.json"));
    let _ = atomic_write(
        &state_path,
        serde_json::json!({ "expiresAt": now_secs() + 600 })
            .to_string()
            .as_bytes(),
    );
    let redirect_uri = format!("{}/auth/google/callback", cfg.public_base_url);
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope=openid%20email%20profile&state={}&prompt=select_account",
        url_encode(client_id),
        url_encode(&redirect_uri),
        url_encode(&state),
    );
    redirect(stream, &url)
}

fn handle_oauth_google_callback(stream: &mut TcpStream, req: &Request) -> std::io::Result<()> {
    let cfg = load_oauth_config();
    let (Some(client_id), Some(client_secret)) = (
        cfg.google_client_id.as_deref(),
        cfg.google_client_secret.as_deref(),
    ) else {
        return redirect(stream, "../../?login_err=not_configured");
    };
    let Some(code) = query_param(&req.query, "code") else {
        return redirect(stream, "../../?login_err=cancelled");
    };
    let Some(state) = query_param(&req.query, "state") else {
        return redirect(stream, "../../?login_err=bad_state");
    };
    if state.len() != 48 || !state.bytes().all(|b| b.is_ascii_hexdigit()) {
        return redirect(stream, "../../?login_err=bad_state");
    }
    let state_path = oauth_states_dir().join(format!("{state}.json"));
    let state_ok = std::fs::read_to_string(&state_path)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| v.get("expiresAt").and_then(|x| x.as_u64()))
        .is_some_and(|exp| exp > now_secs());
    let _ = std::fs::remove_file(&state_path);
    if !state_ok {
        return redirect(stream, "../../?login_err=expired_state");
    }

    let redirect_uri = format!("{}/auth/google/callback", cfg.public_base_url);
    let form = format!(
        "code={}&client_id={}&client_secret={}&redirect_uri={}&grant_type=authorization_code",
        url_encode(&code),
        url_encode(client_id),
        url_encode(client_secret),
        url_encode(&redirect_uri),
    );
    let out = Command::new("/usr/bin/curl")
        .args([
            "-sS",
            "--max-time",
            "10",
            "-X",
            "POST",
            "https://oauth2.googleapis.com/token",
            "-H",
            "Content-Type: application/x-www-form-urlencoded",
            "--data-binary",
            "@-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(form.as_bytes())?;
            }
            child.wait_with_output()
        });
    let body = match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        _ => return redirect(stream, "../../?login_err=token_exchange"),
    };
    let token_json: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(_) => return redirect(stream, "../../?login_err=token_parse"),
    };
    let Some(id_token) = token_json.get("id_token").and_then(|x| x.as_str()) else {
        return redirect(stream, "../../?login_err=no_id_token");
    };
    let Ok(user) = verify_google_id_token(id_token, client_id) else {
        return redirect(stream, "../../?login_err=verify_failed");
    };
    let Ok(session_token) = create_session_in(&data_root(), &user) else {
        return redirect(stream, "../../?login_err=session_error");
    };
    redirect_extra(
        stream,
        "../../?login=ok",
        &session_cookie_header(&session_token, req.is_https),
    )
}

fn is_valid_id(id: &str) -> bool {
    (4..=32).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn generate_short_id(dir: &std::path::Path) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    for _ in 0..32 {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut x = nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        let mut out = String::with_capacity(8);
        for i in 0..8 {
            let idx = ((x >> (i * 5)) & 31) as usize;
            out.push(ALPHABET[idx] as char);
        }
        if !dir.join(format!("{out}.json")).exists() {
            return out;
        }
    }
    format!("p{}", now_secs())
}

fn count_statements(stmts: &[Statement]) -> usize {
    let mut n = 0usize;
    for s in stmts {
        n += 1;
        match s {
            Statement::If {
                true_block,
                false_block,
                ..
            } => {
                n += count_statements(&true_block.statements);
                n += count_statements(&false_block.statements);
            }
            Statement::While { body, .. }
            | Statement::DoWhile { body, .. }
            | Statement::ForLoop { body, .. } => {
                n += count_statements(&body.statements);
            }
            Statement::Block { statements, .. } => {
                n += count_statements(statements);
            }
            _ => {}
        }
    }
    n
}

fn program_counts(program: &Program) -> (usize, usize) {
    let mut funs = 1 + program.functions.len();
    let mut stmts = count_statements(&program.main.statements);
    for f in &program.functions {
        stmts += count_statements(&f.statements);
    }
    if funs == 0 {
        funs = 1;
    }
    (funs, stmts)
}

fn handle_save_program(
    stream: &mut TcpStream,
    explicit_id: Option<&str>,
    body: &str,
    user: Option<&AuthUser>,
) -> std::io::Result<()> {
    let cfg = load_oauth_config();
    if cfg.google_enabled() && user.is_none() {
        return respond(
            stream,
            "401 Unauthorized",
            "application/json",
            "{\"error\":\"login_required\",\"message\":\"Masuk dengan Google terlebih dahulu untuk menyimpan proyek.\"}",
        );
    }
    if body.len() > 1 << 20 {
        return respond(
            stream,
            "413 Payload Too Large",
            "application/json",
            &json_error("program exceeds 1 MB limit"),
        );
    }
    let parsed: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error(&e.to_string()),
            );
        }
    };
    let prog_val = match parsed.get("program") {
        Some(serde_json::Value::String(s)) => match serde_json::from_str::<serde_json::Value>(s) {
            Ok(v) => v,
            Err(e) => {
                return respond(
                    stream,
                    "400 Bad Request",
                    "application/json",
                    &json_error(&e.to_string()),
                );
            }
        },
        Some(v @ serde_json::Value::Object(_)) => v.clone(),
        _ => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error("missing 'program'"),
            );
        }
    };
    let prog_str = match serde_json::to_string(&prog_val) {
        Ok(s) => s,
        Err(e) => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error(&e.to_string()),
            );
        }
    };
    let program = match Program::from_json(&prog_str) {
        Ok(p) => p,
        Err(e) => {
            return respond(
                stream,
                "400 Bad Request",
                "application/json",
                &json_error(&format!("invalid FlowRun program: {e}")),
            );
        }
    };

    let dir = programs_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error(&format!("storage error: {e}")),
        );
    }

    let req_id = explicit_id.map(str::to_string).or_else(|| {
        parsed
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| is_valid_id(s))
            .map(str::to_string)
    });
    let (id, is_new) = match req_id {
        Some(id) => {
            let exists = dir.join(format!("{id}.json")).exists();
            (id, !exists)
        }
        None => (generate_short_id(&dir), true),
    };

    let path = dir.join(format!("{id}.json"));
    let existing = if !is_new {
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
    } else {
        None
    };

    if let Some(ref ex) = existing {
        if let Some(owner) = ex
            .get("ownerSub")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            let req_sub = user.map(|u| u.sub.as_str());
            if req_sub != Some(owner) {
                return respond(
                    stream,
                    "403 Forbidden",
                    "application/json",
                    "{\"error\":\"forbidden\",\"message\":\"Proyek ini milik akun lain. Buat salinan untuk mengeditnya.\"}",
                );
            }
        }
    }

    let now = now_secs();
    let created_at = existing
        .as_ref()
        .and_then(|v| v.get("createdAt").and_then(|t| t.as_u64()))
        .unwrap_or(now);

    let visibility = parsed
        .get("visibility")
        .and_then(|v| v.as_str())
        .filter(|s| *s == "public" || *s == "private")
        .or_else(|| {
            existing
                .as_ref()
                .and_then(|v| v.get("visibility").and_then(|x| x.as_str()))
        })
        .unwrap_or("public");

    let (functions_count, statements_count) = program_counts(&program);
    let name = if program.name.trim().is_empty() {
        "New Program".to_string()
    } else {
        program.name.clone()
    };

    let owner_sub = user.map(|u| u.sub.as_str());
    let owner_name = user.map(|u| u.name.as_str());
    let owner_picture = user.map(|u| u.picture.as_str());

    let record = serde_json::json!({
        "id": id,
        "name": name,
        "createdAt": created_at,
        "updatedAt": now,
        "functionsCount": functions_count,
        "statementsCount": statements_count,
        "visibility": visibility,
        "ownerSub": owner_sub,
        "ownerName": owner_name,
        "ownerPicture": owner_picture,
        "program": prog_val,
    });
    let serialized = match serde_json::to_string(&record) {
        Ok(s) => s,
        Err(e) => {
            return respond(
                stream,
                "500 Internal Server Error",
                "application/json",
                &json_error(&e.to_string()),
            );
        }
    };

    if let Err(e) = atomic_write(&path, serialized.as_bytes()) {
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error(&format!("write failed: {e}")),
        );
    }

    let meta = serde_json::json!({
        "id": id,
        "name": name,
        "createdAt": created_at,
        "updatedAt": now,
        "functionsCount": functions_count,
        "statementsCount": statements_count,
        "visibility": visibility,
        "ownerName": owner_name,
        "ownerPicture": owner_picture,
        "isOwner": true,
    })
    .to_string();
    respond(
        stream,
        if is_new { "201 Created" } else { "200 OK" },
        "application/json",
        &meta,
    )
}

fn handle_patch_program(
    stream: &mut TcpStream,
    id: &str,
    body: &str,
    user: Option<&AuthUser>,
) -> std::io::Result<()> {
    let path = programs_dir().join(format!("{id}.json"));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        );
    };
    let Ok(mut record) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error("corrupt program record"),
        );
    };
    if let Some(owner) = record
        .get("ownerSub")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
    {
        if user.map(|u| u.sub.as_str()) != Some(owner) {
            return respond(
                stream,
                "403 Forbidden",
                "application/json",
                &json_error("forbidden"),
            );
        }
    }
    let Ok(patch) = serde_json::from_str::<serde_json::Value>(body) else {
        return respond(
            stream,
            "400 Bad Request",
            "application/json",
            &json_error("invalid json"),
        );
    };
    if let Some(vis) = patch
        .get("visibility")
        .and_then(|x| x.as_str())
        .filter(|s| *s == "public" || *s == "private")
    {
        record["visibility"] = serde_json::Value::String(vis.to_string());
    }
    record["updatedAt"] = serde_json::json!(now_secs());
    if let Err(e) = atomic_write(&path, record.to_string().as_bytes()) {
        return respond(
            stream,
            "500 Internal Server Error",
            "application/json",
            &json_error(&format!("write failed: {e}")),
        );
    }
    let resp = serde_json::json!({
        "id": id,
        "visibility": record.get("visibility").and_then(|x| x.as_str()).unwrap_or("public"),
    })
    .to_string();
    respond(stream, "200 OK", "application/json", &resp)
}

fn handle_get_program(
    stream: &mut TcpStream,
    id: &str,
    user: Option<&AuthUser>,
) -> std::io::Result<()> {
    let path = programs_dir().join(format!("{id}.json"));
    let Ok(content) = std::fs::read_to_string(&path) else {
        return respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        );
    };
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&content) else {
        return respond(stream, "200 OK", "application/json", &content);
    };
    let owner = v
        .get("ownerSub")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty());
    let is_owner = match owner {
        Some(o) => user.map(|u| u.sub.as_str()) == Some(o),
        None => true,
    };
    let visibility = v
        .get("visibility")
        .and_then(|x| x.as_str())
        .unwrap_or("public");
    if visibility == "private" && !is_owner {
        return respond(
            stream,
            "403 Forbidden",
            "application/json",
            "{\"error\":\"private\",\"message\":\"Proyek ini bersifat privat.\"}",
        );
    }
    // Strip internal ownerSub before returning to client, attach isOwner flag
    if let Some(obj) = v.as_object_mut() {
        obj.remove("ownerSub");
        obj.insert("isOwner".into(), serde_json::Value::Bool(is_owner));
        obj.entry("visibility".to_string())
            .or_insert_with(|| serde_json::Value::String("public".into()));
    }
    respond(stream, "200 OK", "application/json", &v.to_string())
}

fn handle_delete_program(
    stream: &mut TcpStream,
    id: &str,
    user: Option<&AuthUser>,
) -> std::io::Result<()> {
    let cfg = load_oauth_config();
    if cfg.google_enabled() && user.is_none() {
        return respond(
            stream,
            "401 Unauthorized",
            "application/json",
            "{\"error\":\"login_required\"}",
        );
    }
    let path = programs_dir().join(format!("{id}.json"));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        );
    };
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
        if let Some(owner) = v
            .get("ownerSub")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
        {
            if user.map(|u| u.sub.as_str()) != Some(owner) {
                return respond(
                    stream,
                    "403 Forbidden",
                    "application/json",
                    &json_error("hanya pemilik yang dapat menghapus program ini"),
                );
            }
        }
    }
    match std::fs::remove_file(&path) {
        Ok(()) => respond(stream, "200 OK", "application/json", "{\"deleted\":true}"),
        Err(_) => respond(
            stream,
            "404 Not Found",
            "application/json",
            &json_error("program not found"),
        ),
    }
}

fn list_programs_json(user: Option<&AuthUser>, google_enabled: bool) -> String {
    if google_enabled && user.is_none() {
        return serde_json::json!({
            "programs": [],
            "loginRequired": true,
        })
        .to_string();
    }
    let dir = programs_dir();
    let mut items: Vec<(u64, serde_json::Value)> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(txt) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) else {
                continue;
            };
            if let Some(u) = user {
                let owner = v.get("ownerSub").and_then(|x| x.as_str());
                if owner != Some(u.sub.as_str()) {
                    continue;
                }
            } else if v
                .get("ownerSub")
                .and_then(|x| x.as_str())
                .is_some_and(|s| !s.is_empty())
            {
                continue;
            }
            let updated = v.get("updatedAt").and_then(|t| t.as_u64()).unwrap_or(0);
            let meta = serde_json::json!({
                "id": v.get("id").and_then(|x| x.as_str()).unwrap_or(""),
                "name": v.get("name").and_then(|x| x.as_str()).unwrap_or("Untitled"),
                "createdAt": v.get("createdAt").and_then(|x| x.as_u64()).unwrap_or(0),
                "updatedAt": updated,
                "functionsCount": v.get("functionsCount").and_then(|x| x.as_u64()).unwrap_or(1),
                "statementsCount": v.get("statementsCount").and_then(|x| x.as_u64()).unwrap_or(0),
                "visibility": v.get("visibility").and_then(|x| x.as_str()).unwrap_or("public"),
            });
            items.push((updated, meta));
        }
    }
    items.sort_by_key(|a| std::cmp::Reverse(a.0));
    items.truncate(200);
    let list: Vec<serde_json::Value> = items.into_iter().map(|(_, m)| m).collect();
    serde_json::json!({
        "programs": list,
        "loginRequired": false,
    })
    .to_string()
}

fn examples_json() -> String {
    let raw_list = [
        (
            "fibonacci",
            "Deret Fibonacci",
            "Menghasilkan 10 bilangan Fibonacci pertama dengan For Loop",
            SAMPLE,
        ),
        (
            "input_echo",
            "Input & Echo Angka",
            "Membaca sebuah angka dari pengguna lalu menampilkannya ke Output",
            EX_INPUT_ECHO,
        ),
        (
            "loops",
            "Perulangan Lengkap",
            "Latihan For, While, Do-While, dan percabangan If",
            EX_LOOPS,
        ),
        (
            "functions",
            "Fungsi & Parameter",
            "Memecah logika ke fungsi terpisah lengkap dengan nilai balik",
            EX_FUNCTIONS,
        ),
        (
            "recursion",
            "Rekursi Faktorial & Deret",
            "Contoh fungsi rekursif faktorial(n) dan rekursi yang mengembalikan array",
            EX_RECURSION,
        ),
        (
            "arrays",
            "Array & Matriks",
            "Deklarasi array dan matriks, pengisian data dalam loop, serta pembacaan elemen",
            EX_ARRAYS,
        ),
        (
            "input_string",
            "Input & String",
            "Membaca nama dan umur, manipulasi string, serta percabangan If dewasa/anak",
            EX_INPUT,
        ),
        (
            "ctime_benchmark",
            "Benchmark Waktu (ctime)",
            "Mengukur waktu eksekusi dengan clock(), clocksPerSec(), min/max, dan fixed()",
            EX_CTIME_BENCH,
        ),
        (
            "struct_mahasiswa",
            "Struct & Array Mahasiswa",
            "Definisi struct Mahasiswa, array of struct, akses field titik (.), dan sorting",
            EX_STRUCT_MAHASISWA,
        ),
        (
            "vector_dinamis",
            "Vector Dinamis",
            "Array dinamis ala C++ STL: pushBack, popBack, vecInsert, vecSort, vecSum, vecJoin",
            EX_VECTOR_DINAMIS,
        ),
        (
            "stl_data_structures",
            "Struktur Data STL & Struct",
            "Konstruktor struct, array di dalam struct, vecSortByDesc, Stack, Queue & Map",
            EX_STL_DATA_STRUCTURES,
        ),
    ];
    let mut out = Vec::new();
    for (slug, title, desc, raw) in raw_list {
        if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(raw) {
            // Keep the loaded project's name consistent with the template card title.
            if let Some(obj) = val.as_object_mut() {
                obj.insert(
                    "name".to_string(),
                    serde_json::Value::String(title.to_string()),
                );
            }
            out.push(serde_json::json!({
                "slug": slug,
                "title": title,
                "description": desc,
                "program": val,
            }));
        }
    }
    serde_json::json!({ "examples": out }).to_string()
}

fn parse_language(name: &str) -> Option<Language> {
    let lang = match name.to_ascii_lowercase().as_str() {
        "java" => Language::Java,
        "javascript" | "js" => Language::Javascript,
        "python" | "py" => Language::Python,
        "scala" => Language::Scala,
        "csharp" | "c#" => Language::CSharp,
        "cplusplus" | "c++" | "cpp" => Language::CPlusPlus,
        "c" => Language::C,
        "kotlin" => Language::Kotlin,
        "php" => Language::Php,
        "swift" => Language::Swift,
        "ruby" => Language::Ruby,
        "golang" | "go" => Language::Golang,
        "nodejs" | "node" => Language::NodeJs,
        _ => return None,
    };
    Some(lang)
}

const LANGS: &[&str] = &[
    "java",
    "javascript",
    "python",
    "scala",
    "csharp",
    "c++",
    "c",
    "kotlin",
    "php",
    "swift",
    "ruby",
];

fn page() -> &'static str {
    format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>FlowRun API</title>
<style>
:root {{ color-scheme: dark; }}
* {{ box-sizing: border-box; }}
body {{ margin:0; font:14px/1.5 system-ui,sans-serif; background:#0f172a; color:#e2e8f0; }}
header {{ padding:16px 24px; border-bottom:1px solid #1e293b; display:flex; align-items:center; gap:12px; }}
header h1 {{ font-size:18px; margin:0; }}
header span {{ color:#64748b; font-size:12px; }}
main {{ display:grid; grid-template-columns:1fr 1fr; gap:16px; padding:16px 24px; height:calc(100vh - 60px); }}
.panel {{ display:flex; flex-direction:column; min-height:0; background:#1e293b; border:1px solid #334155; border-radius:8px; }}
.panel h2 {{ margin:0; padding:10px 14px; font-size:13px; text-transform:uppercase; letter-spacing:.05em; color:#94a3b8; border-bottom:1px solid #334155; }}
textarea {{ flex:1; resize:none; border:0; background:transparent; color:#e2e8f0; font:13px/1.5 ui-monospace,monospace; padding:12px 14px; outline:none; }}
pre {{ flex:1; margin:0; padding:12px 14px; overflow:auto; font:13px/1.5 ui-monospace,monospace; white-space:pre-wrap; }}
.toolbar {{ padding:10px 14px; border-top:1px solid #334155; display:flex; gap:8px; align-items:center; flex-wrap:wrap; }}
button {{ background:#2563eb; color:#fff; border:0; border-radius:6px; padding:8px 14px; font-size:13px; cursor:pointer; }}
button:hover {{ background:#3b82f6; }}
button.ghost {{ background:transparent; border:1px solid #475569; color:#94a3b8; }}
select {{ background:#0f172a; color:#e2e8f0; border:1px solid #475569; border-radius:6px; padding:7px 10px; font-size:13px; }}
#status {{ font-size:12px; color:#64748b; }}
</style></head>
<body>
<header><h1>FlowRun</h1><span>REST API · rust port</span></header>
<main>
<section class="panel">
  <h2>Program (.flowrun JSON)</h2>
  <textarea id="prog" spellcheck="false"></textarea>
  <div class="toolbar">
    <button onclick="run()">▶ Run</button>
    <button class="ghost" onclick="gen()">Generate code</button>
    <select id="lang">{}</select>
    <button class="ghost" onclick="loadSample()">Load sample</button>
    <span id="status"></span>
  </div>
</section>
<section class="panel">
  <h2>Output</h2>
  <pre id="out">// hasil run / codegen muncul di sini</pre>
</section>
</main>
<script>
const $ = s => document.querySelector(s);
async function post(url, payload) {{
  const res = await fetch(url, {{ method:'POST', headers:{{'Content-Type':'application/json'}}, body: JSON.stringify(payload) }});
  return {{ status: res.status, data: await res.json() }};
}}
async function run() {{
  $('#status').textContent = 'running…';
  try {{
    const {{ data }} = await post('/api/run', {{ program: $('#prog').value }});
    $('#out').textContent = data.output ?? ('error: ' + data.error);
    $('#status').textContent = 'done';
  }} catch (e) {{ $('#out').textContent = 'request failed: ' + e; $('#status').textContent = 'failed'; }}
}}
async function gen() {{
  $('#status').textContent = 'generating…';
  try {{
    const {{ data }} = await post('/api/codegen', {{ program: $('#prog').value, lang: $('#lang').value }});
    $('#out').textContent = data.code ?? ('error: ' + data.error);
    $('#status').textContent = 'done';
  }} catch (e) {{ $('#out').textContent = 'request failed: ' + e; $('#status').textContent = 'failed'; }}
}}
async function loadSample() {{
  const res = await fetch('/api/sample');
  const {{ program }} = await res.json();
  $('#prog').value = JSON.stringify(program, null, 2);
}}
loadSample();
</script>
</body></html>
"#,
        LANGS.iter().map(|l| format!("<option>{l}</option>")).collect::<String>()
    ).leak()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_and_query_parsing() {
        assert_eq!(
            extract_cookie("a=1; flowrun_session=deadbeef; b=2", SESSION_COOKIE_NAME),
            Some("deadbeef")
        );
        assert_eq!(extract_cookie("other=123", SESSION_COOKIE_NAME), None);
        assert_eq!(
            query_param("code=abc%2F123&state=xyz+99", "code").as_deref(),
            Some("abc/123")
        );
        assert_eq!(
            query_param("code=abc%2F123&state=xyz+99", "state").as_deref(),
            Some("xyz 99")
        );
        let enc = url_encode("https://api.sltwn.sbs/flowrun/auth/google/callback");
        assert_eq!(
            url_decode(&enc),
            "https://api.sltwn.sbs/flowrun/auth/google/callback"
        );
    }

    #[test]
    fn session_create_load_and_reject_invalid() {
        let dir = std::env::temp_dir().join(format!("flowrun_auth_test_{}", now_secs()));
        let _ = std::fs::remove_dir_all(&dir);
        let u = AuthUser {
            sub: "1029384756".into(),
            email: "tester@gmail.com".into(),
            name: "Tester Google".into(),
            picture: "https://example.com/p.png".into(),
        };
        let tok = create_session_in(&dir, &u).expect("create session");
        assert!(is_valid_token(&tok));
        assert_eq!(load_session_in(&dir, &tok), Some(u.clone()));
        assert_eq!(load_session_in(&dir, "../etc/passwd"), None);
        assert_eq!(load_session_in(&dir, &"0".repeat(64)), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_cookie_respects_https_flag() {
        let h_https = session_cookie_header("abc", true);
        assert!(h_https.contains("HttpOnly"));
        assert!(h_https.contains("; Secure;"));
        let h_http = session_cookie_header("abc", false);
        assert!(!h_http.contains("Secure"));
        assert!(clear_session_cookie_header(true).contains("; Secure;"));
    }

    #[test]
    fn conn_guard_releases_slot_on_drop() {
        let before = ACTIVE_CONNS.load(Ordering::Acquire);
        {
            let guard = try_acquire_conn().expect("acquire slot");
            assert_eq!(ACTIVE_CONNS.load(Ordering::Acquire), before + 1);
            drop(guard);
        }
        assert_eq!(ACTIVE_CONNS.load(Ordering::Acquire), before);
    }

    #[test]
    fn respond_bytes_omits_body_on_head_only() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().expect("local addr");
        let handle = std::thread::spawn(move || {
            let (mut server, _) = listener.accept().expect("accept");
            respond_bytes(
                &mut server,
                "application/wasm",
                "200 OK",
                b"0123456789".to_vec(),
                true,
                true,
                true,
            )
            .expect("write head");
        });
        let mut client = TcpStream::connect(addr).expect("connect");
        let mut raw = String::new();
        client.read_to_string(&mut raw).expect("read");
        handle.join().expect("join");

        let (head, body) = raw.split_once("\r\n\r\n").expect("header boundary");
        assert!(head.starts_with("HTTP/1.1 200 OK"));
        assert!(head.contains("Content-Type: application/wasm"));
        assert!(head.contains("Content-Encoding: gzip"));
        assert!(head.contains("Vary: Accept-Encoding"));
        assert!(head.contains("immutable"));
        assert!(head.contains("Content-Length: 10"));
        assert!(body.is_empty());
    }

    #[test]
    fn examples_all_align_title_and_project_name_and_include_recursion() {
        let data: serde_json::Value = serde_json::from_str(&examples_json()).expect("valid json");
        let list = data["examples"].as_array().expect("array");
        assert!(list.len() >= 11);
        for ex in list {
            let title = ex["title"].as_str().unwrap();
            let pname = ex["program"]["name"].as_str().unwrap();
            assert_eq!(
                title, pname,
                "template title must equal loaded program.name"
            );
            assert!(
                title.chars().count() <= 30,
                "title too long for 30-char input: {title}"
            );
        }
        assert!(list.iter().any(|e| e["slug"] == "recursion"));
    }
}
