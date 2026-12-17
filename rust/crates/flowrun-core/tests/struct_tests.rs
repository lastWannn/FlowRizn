use flowrun_core::{
    ast::{Block, Function, Parameter, Program, Statement, StructDef, StructField},
    evaluator::Host,
    interpreter::{Interpreter, RunOutcome},
    ExpressionType, FlowRunConfig, FlowRunError, Value,
};

struct TestHost {
    inputs: Vec<Value>,
    out: Vec<String>,
}

impl TestHost {
    fn new(inputs: Vec<Value>) -> Self {
        Self {
            inputs: inputs.into_iter().rev().collect(),
            out: Vec::new(),
        }
    }
}

impl Host for TestHost {
    fn output(&mut self, text: &str, _newline: bool) {
        self.out.push(text.to_string());
    }
    fn clear_output(&mut self) {}
    fn input(
        &mut self,
        _id: &str,
        _name: &str,
        _prompt: Option<&str>,
    ) -> Result<Value, FlowRunError> {
        self.inputs
            .pop()
            .ok_or_else(|| FlowRunError::Json("no input".into()))
    }
}

fn mahasiswa_struct() -> StructDef {
    StructDef {
        id: "st_mhs".into(),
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
    }
}

fn alamat_struct() -> StructDef {
    StructDef {
        id: "st_alamat".into(),
        name: "Alamat".into(),
        fields: vec![
            StructField {
                id: "af1".into(),
                name: "kota".into(),
                tpe: ExpressionType::String,
                struct_name: None,
            },
            StructField {
                id: "af2".into(),
                name: "kodePos".into(),
                tpe: ExpressionType::Integer,
                struct_name: None,
            },
        ],
    }
}

fn decl_struct(id: &str, name: &str, sname: &str, init: Option<&str>) -> Statement {
    Statement::Declare {
        id: id.into(),
        name: name.into(),
        tpe: ExpressionType::Struct,
        struct_name: Some(sname.into()),
        init_value: init.map(String::from),
        length_value: -1,
        length_value1: String::new(),
        length_value2: String::new(),
    }
}

fn decl_struct_array(id: &str, name: &str, sname: &str, len: &str) -> Statement {
    Statement::Declare {
        id: id.into(),
        name: name.into(),
        tpe: ExpressionType::StructArray,
        struct_name: Some(sname.into()),
        init_value: None,
        length_value: -1,
        length_value1: len.into(),
        length_value2: String::new(),
    }
}

fn decl_int(id: &str, name: &str, init: &str) -> Statement {
    Statement::Declare {
        id: id.into(),
        name: name.into(),
        tpe: ExpressionType::Integer,
        struct_name: None,
        init_value: Some(init.into()),
        length_value: -1,
        length_value1: String::new(),
        length_value2: String::new(),
    }
}

fn assign(id: &str, name: &str, value: &str) -> Statement {
    Statement::Assign {
        id: id.into(),
        name: name.into(),
        value: value.into(),
    }
}

fn out(id: &str, value: &str) -> Statement {
    Statement::Output {
        id: id.into(),
        value: value.into(),
        newline: true,
    }
}

#[test]
fn scalar_nested_struct_and_value_copy_semantics() {
    let mut mhs = mahasiswa_struct();
    mhs.fields.push(StructField {
        id: "f4".into(),
        name: "alamat".into(),
        tpe: ExpressionType::Struct,
        struct_name: Some("Alamat".into()),
    });

    let ubah_copy = Function {
        raw_id: "fn_ubah".into(),
        name: "ubahCopy".into(),
        parameters: vec![Parameter {
            id: "p1".into(),
            name: "m".into(),
            tpe: ExpressionType::Struct,
            struct_name: Some("Mahasiswa".into()),
        }],
        tpe: ExpressionType::Integer,
        return_struct_name: None,
        statements: vec![
            Statement::Begin { id: "u0".into() },
            assign("u1", "m.nilai", "999"),
            assign("u2", "m.alamat.kota", "\"Jakarta\""),
            Statement::Return {
                id: "u3".into(),
                maybe_value: Some("m.nilai".into()),
            },
        ],
    };

    let main = Function {
        raw_id: "main".into(),
        name: "main".into(),
        parameters: vec![],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: vec![
            Statement::Begin { id: "s0".into() },
            decl_struct("s1", "a", "Mahasiswa", None),
            assign("s2", "a.nim", "\"230101\""),
            assign("s3", "a.nama", "\"Budi\""),
            assign("s4", "a.nilai", "85"),
            assign("s5", "a.alamat.kota", "\"Makassar\""),
            assign("s6", "a.alamat.kodePos", "90222"),
            decl_struct("s7", "b", "Mahasiswa", Some("a")),
            assign("s8", "b.nama", "\"Siti\""),
            assign("s9", "b.alamat.kota", "\"Bandung\""),
            out("s10", "ubahCopy(a)"),
            out("s11", "a.nama + \"|\" + a.nilai + \"|\" + a.alamat.kota"),
            out("s12", "b.nama + \"|\" + b.nilai + \"|\" + b.alamat.kota"),
            Statement::Return {
                id: "s13".into(),
                maybe_value: None,
            },
        ],
    };

    let prog = Program {
        id: "p1".into(),
        name: "TestStruct".into(),
        config: FlowRunConfig::default(),
        main,
        functions: vec![ubah_copy],
        structs: vec![alamat_struct(), mhs],
        version: "0.3".into(),
        revision: 1,
    };

    let mut host = TestHost::new(vec![]);
    let mut interp = Interpreter::new();
    interp
        .run(&prog, &mut host)
        .expect("struct program should succeed");
    assert_eq!(host.out, vec!["999", "Budi|85|Makassar", "Siti|85|Bandung"]);
}

#[test]
fn struct_array_sort_by_reference_and_return_struct_and_input() {
    let urutkan = Function {
        raw_id: "fn_sort".into(),
        name: "urutkan".into(),
        parameters: vec![
            Parameter {
                id: "sp1".into(),
                name: "mhs".into(),
                tpe: ExpressionType::StructArray,
                struct_name: Some("Mahasiswa".into()),
            },
            Parameter {
                id: "sp2".into(),
                name: "n".into(),
                tpe: ExpressionType::Integer,
                struct_name: None,
            },
        ],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: vec![
            Statement::Begin { id: "fs0".into() },
            decl_int("fs1", "i", "0"),
            decl_int("fs2", "j", "0"),
            decl_struct("fs3", "tmp", "Mahasiswa", None),
            Statement::ForLoop {
                id: "fs4".into(),
                var_name: "i".into(),
                start: "0".into(),
                end: "n - 2".into(),
                incr: "1".into(),
                body: Block {
                    id: "fb_i".into(),
                    statements: vec![Statement::ForLoop {
                        id: "fs5".into(),
                        var_name: "j".into(),
                        start: "0".into(),
                        end: "n - i - 2".into(),
                        incr: "1".into(),
                        body: Block {
                            id: "fb_j".into(),
                            statements: vec![Statement::If {
                                id: "fs6".into(),
                                condition: "mhs[j].nilai < mhs[j + 1].nilai".into(),
                                true_block: Block {
                                    id: "fb_t".into(),
                                    statements: vec![
                                        assign("fs7", "tmp", "mhs[j]"),
                                        assign("fs8", "mhs[j]", "mhs[j + 1]"),
                                        assign("fs9", "mhs[j + 1]", "tmp"),
                                    ],
                                },
                                false_block: Block {
                                    id: "fb_f".into(),
                                    statements: vec![],
                                },
                            }],
                        },
                    }],
                },
            },
            Statement::Return {
                id: "fs10".into(),
                maybe_value: None,
            },
        ],
    };

    let terbaik = Function {
        raw_id: "fn_best".into(),
        name: "terbaik".into(),
        parameters: vec![Parameter {
            id: "bp1".into(),
            name: "mhs".into(),
            tpe: ExpressionType::StructArray,
            struct_name: Some("Mahasiswa".into()),
        }],
        tpe: ExpressionType::Struct,
        return_struct_name: Some("Mahasiswa".into()),
        statements: vec![
            Statement::Begin { id: "fb0".into() },
            Statement::Return {
                id: "fb1".into(),
                maybe_value: Some("mhs[0]".into()),
            },
        ],
    };

    let main = Function {
        raw_id: "main".into(),
        name: "main".into(),
        parameters: vec![],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: vec![
            Statement::Begin { id: "m0".into() },
            decl_struct_array("m1", "daftar", "Mahasiswa", "3"),
            assign("m2", "daftar[0].nama", "\"Andi\""),
            assign("m3", "daftar[0].nilai", "75"),
            assign("m4", "daftar[1].nama", "\"Citra\""),
            assign("m5", "daftar[1].nilai", "95"),
            Statement::Input {
                id: "m6".into(),
                name: "daftar[2].nama".into(),
                prompt: None,
            },
            Statement::Input {
                id: "m7".into(),
                name: "daftar[2].nilai".into(),
                prompt: None,
            },
            Statement::Call {
                id: "m8".into(),
                value: "urutkan(daftar, 3)".into(),
            },
            decl_struct("m9", "juara", "Mahasiswa", Some("terbaik(daftar)")),
            out("m10", "daftar[0].nama + \":\" + daftar[0].nilai"),
            out("m11", "daftar[1].nama + \":\" + daftar[1].nilai"),
            out("m12", "daftar[2].nama + \":\" + daftar[2].nilai"),
            out("m13", "\"Juara=\" + juara.nama"),
            Statement::Return {
                id: "m14".into(),
                maybe_value: None,
            },
        ],
    };

    let prog = Program {
        id: "p2".into(),
        name: "SortingStruct".into(),
        config: FlowRunConfig::default(),
        main,
        functions: vec![urutkan, terbaik],
        structs: vec![mahasiswa_struct()],
        version: "0.3".into(),
        revision: 1,
    };

    let json = serde_json::to_string(&prog).unwrap();
    let round: Program = serde_json::from_str(&json).unwrap();
    assert_eq!(round.structs.len(), 1);

    let mut host = TestHost::new(vec![]);
    let mut interp = Interpreter::new();
    let mut answers = vec![Value::Integer(88), Value::String("Budi".into())];
    let mut outcome = interp.run(&round, &mut host).expect("struct array run");
    while let RunOutcome::NeedsInput { .. } = outcome {
        let ans = answers.pop().expect("more answers");
        outcome = interp
            .resume_with_input(&round, ans, &mut host)
            .expect("resume");
    }
    assert!(matches!(outcome, RunOutcome::Finished));
    assert_eq!(
        host.out,
        vec!["Citra:95", "Budi:88", "Andi:75", "Juara=Citra"]
    );
}

#[test]
fn recursive_struct_definition_errors_cleanly() {
    let rec = StructDef {
        id: "srec".into(),
        name: "Node".into(),
        fields: vec![StructField {
            id: "nf1".into(),
            name: "next".into(),
            tpe: ExpressionType::Struct,
            struct_name: Some("Node".into()),
        }],
    };
    let main = Function {
        raw_id: "main".into(),
        name: "main".into(),
        parameters: vec![],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: vec![
            Statement::Begin { id: "b0".into() },
            decl_struct("b1", "n", "Node", None),
            Statement::Return {
                id: "b2".into(),
                maybe_value: None,
            },
        ],
    };
    let prog = Program {
        id: "p3".into(),
        name: "Rec".into(),
        config: FlowRunConfig::default(),
        main,
        functions: vec![],
        structs: vec![rec],
        version: "0.3".into(),
        revision: 1,
    };
    let mut host = TestHost::new(vec![]);
    let mut interp = Interpreter::new();
    let err = interp.run(&prog, &mut host).unwrap_err();
    assert!(err.to_string().contains("Recursive struct"), "got: {err}");
}
