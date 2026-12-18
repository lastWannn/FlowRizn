//! Built-in FlowRun example programs shared by the web API and desktop app.

pub const SAMPLE: &str = include_str!("../../../fixtures/fibonacci_10.flowrun");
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

pub fn examples_json() -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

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
