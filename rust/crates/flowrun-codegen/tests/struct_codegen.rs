use flowrun_codegen::{generate, Language};
use flowrun_core::{
    ast::{Function, Parameter, Program, Statement, StructDef, StructField},
    ExpressionType, FlowRunConfig,
};

#[test]
fn generates_valid_struct_code_for_all_languages() {
    let prog = Program {
        id: "ps1".into(),
        name: "DataMahasiswa".into(),
        config: FlowRunConfig::default(),
        structs: vec![StructDef {
            id: "st1".into(),
            name: "Mahasiswa".into(),
            fields: vec![
                StructField {
                    id: "f1".into(),
                    name: "nim".into(),
                    tpe: ExpressionType::String,
                    struct_name: None,
                },
                StructField {
                    id: "f2".into(),
                    name: "nama".into(),
                    tpe: ExpressionType::String,
                    struct_name: None,
                },
                StructField {
                    id: "f3".into(),
                    name: "nilai".into(),
                    tpe: ExpressionType::Integer,
                    struct_name: None,
                },
            ],
        }],
        main: Function {
            raw_id: "main".into(),
            name: "main".into(),
            parameters: vec![],
            tpe: ExpressionType::Void,
            return_struct_name: None,
            statements: vec![
                Statement::Begin { id: "b0".into() },
                Statement::Declare {
                    id: "d1".into(),
                    name: "m".into(),
                    tpe: ExpressionType::Struct,
                    struct_name: Some("Mahasiswa".into()),
                    init_value: None,
                    length_value: -1,
                    length_value1: String::new(),
                    length_value2: String::new(),
                },
                Statement::Declare {
                    id: "d2".into(),
                    name: "daftar".into(),
                    tpe: ExpressionType::StructArray,
                    struct_name: Some("Mahasiswa".into()),
                    init_value: None,
                    length_value: -1,
                    length_value1: "3".into(),
                    length_value2: String::new(),
                },
                Statement::Assign {
                    id: "a1".into(),
                    name: "m.nama".into(),
                    value: "\"Budi\"".into(),
                },
                Statement::Assign {
                    id: "a2".into(),
                    name: "m.nilai".into(),
                    value: "90".into(),
                },
                Statement::Assign {
                    id: "a3".into(),
                    name: "daftar[0]".into(),
                    value: "m".into(),
                },
                Statement::Output {
                    id: "o1".into(),
                    value: "daftar[0].nama".into(),
                    newline: true,
                },
                Statement::Return {
                    id: "r0".into(),
                    maybe_value: None,
                },
            ],
        },
        functions: vec![Function {
            raw_id: "fn1".into(),
            name: "cetak".into(),
            parameters: vec![Parameter {
                id: "p1".into(),
                name: "x".into(),
                tpe: ExpressionType::Struct,
                struct_name: Some("Mahasiswa".into()),
            }],
            tpe: ExpressionType::Void,
            return_struct_name: None,
            statements: vec![
                Statement::Begin { id: "fb0".into() },
                Statement::Output {
                    id: "fo1".into(),
                    value: "x.nama".into(),
                    newline: true,
                },
                Statement::Return {
                    id: "fr0".into(),
                    maybe_value: None,
                },
            ],
        }],
        version: "0.3".into(),
        revision: 1,
    };

    let all_langs = [
        Language::Java,
        Language::Python,
        Language::Javascript,
        Language::NodeJs,
        Language::CPlusPlus,
        Language::C,
        Language::CSharp,
        Language::Golang,
        Language::Kotlin,
        Language::Php,
        Language::Ruby,
        Language::Scala,
        Language::Swift,
    ];
    for lang in all_langs {
        let res =
            generate(&prog, lang).unwrap_or_else(|e| panic!("codegen failed for {lang:?}: {e}"));
        let code = res.lines.join("\n");
        assert!(
            code.contains("Mahasiswa"),
            "{lang:?} missing Mahasiswa:\n{code}"
        );
    }

    let cpp = generate(&prog, Language::CPlusPlus)
        .unwrap()
        .lines
        .join("\n");
    assert!(cpp.contains("struct Mahasiswa {"), "cpp:\n{cpp}");
    assert!(cpp.contains("Mahasiswa m{};"), "cpp:\n{cpp}");
    assert!(cpp.contains("Mahasiswa daftar[3]{};"), "cpp:\n{cpp}");
    assert!(cpp.contains("m.nama = \"Budi\";"), "cpp:\n{cpp}");

    let py = generate(&prog, Language::Python).unwrap().lines.join("\n");
    assert!(py.contains("@dataclass"), "py:\n{py}");
    assert!(py.contains("class Mahasiswa:"), "py:\n{py}");

    let c = generate(&prog, Language::C).unwrap().lines.join("\n");
    assert!(c.contains("typedef struct {"), "c:\n{c}");
    assert!(c.contains("} Mahasiswa;"), "c:\n{c}");

    let go = generate(&prog, Language::Golang).unwrap().lines.join("\n");
    assert!(go.contains("type Mahasiswa struct {"), "go:\n{go}");
}
