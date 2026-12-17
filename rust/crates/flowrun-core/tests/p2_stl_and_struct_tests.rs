use flowrun_core::{
    ast::{Function, Program, Statement, StructDef, StructField},
    evaluator::Host,
    interpreter::Interpreter,
    ExpressionType, FlowRunConfig, FlowRunError, Value,
};

struct OutHost(Vec<String>);
impl Host for OutHost {
    fn output(&mut self, text: &str, _nl: bool) {
        self.0.push(text.to_string());
    }
    fn clear_output(&mut self) {}
    fn input(&mut self, _id: &str, _name: &str, _p: Option<&str>) -> Result<Value, FlowRunError> {
        Err(FlowRunError::Json("no input".into()))
    }
}

#[test]
fn struct_constructor_array_field_vector_sort_by_stack_queue_map() {
    let mhs_def = StructDef {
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
            StructField {
                id: "f4".into(),
                name: "tugas".into(),
                tpe: ExpressionType::IntegerArray,
                struct_name: None,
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
            Statement::Begin { id: "b".into() },
            Statement::Declare {
                id: "d1".into(), name: "a".into(), tpe: ExpressionType::Struct,
                struct_name: Some("Mahasiswa".into()),
                init_value: Some("Mahasiswa(\"01\", \"Andi\", 78)".into()),
                length_value: -1, length_value1: String::new(), length_value2: String::new(),
            },
            Statement::Call { id: "c1".into(), value: "pushBack(a.tugas, 80)".into() },
            Statement::Call { id: "c2".into(), value: "pushBack(a.tugas, 90)".into() },
            Statement::Assign { id: "a1".into(), name: "a.tugas[0]".into(), value: "100".into() },
            Statement::Declare {
                id: "d2".into(), name: "b".into(), tpe: ExpressionType::Struct,
                struct_name: Some("Mahasiswa".into()), init_value: Some("a".into()),
                length_value: -1, length_value1: String::new(), length_value2: String::new(),
            },
            Statement::Assign { id: "a2".into(), name: "b.tugas[0]".into(), value: "50".into() },
            Statement::Output { id: "o1".into(), value: "int2string(a.tugas[0]) + \":\" + b.tugas[0] + \":\" + vecAvg(a.tugas)".into(), newline: true },
            Statement::Declare {
                id: "d3".into(), name: "list".into(), tpe: ExpressionType::StructArray,
                struct_name: Some("Mahasiswa".into()), init_value: None,
                length_value: -1, length_value1: "0".into(), length_value2: String::new(),
            },
            Statement::Call { id: "c3".into(), value: "pushBack(list, Mahasiswa(\"01\", \"Andi\", 78))".into() },
            Statement::Call { id: "c4".into(), value: "pushBack(list, Mahasiswa(\"02\", \"Citra\", 95))".into() },
            Statement::Call { id: "c5".into(), value: "pushBack(list, Mahasiswa(\"03\", \"Budi\", 88))".into() },
            Statement::Call { id: "c6".into(), value: "vecSortByDesc(list, \"nilai\")".into() },
            Statement::Output { id: "o2".into(), value: "list[0].nama + \",\" + list[1].nama + \",\" + list[2].nama + \"|find=\" + vecFindBy(list, \"nim\", \"03\")".into(), newline: true },
            Statement::Call { id: "c7".into(), value: "vecSortBy(list, \"nama\")".into() },
            Statement::Output { id: "o3".into(), value: "list[0].nama + \",\" + list[1].nama + \",\" + list[2].nama".into(), newline: true },
            Statement::Declare {
                id: "d4".into(), name: "s".into(), tpe: ExpressionType::IntegerArray,
                struct_name: None, init_value: None, length_value: -1, length_value1: "0".into(), length_value2: String::new(),
            },
            Statement::Call { id: "c8".into(), value: "stackPush(s, 10)".into() },
            Statement::Call { id: "c9".into(), value: "stackPush(s, 30)".into() },
            Statement::Call { id: "c10".into(), value: "stackPush(s, 20)".into() },
            Statement::Call { id: "c11".into(), value: "vecSortDesc(s)".into() },
            Statement::Output { id: "o4".into(), value: "vecJoin(s, \",\") + \"|pop=\" + stackPop(s) + \"|top=\" + stackTop(s) + \"|sz=\" + stackSize(s) + \"|emp=\" + stackEmpty(s)".into(), newline: true },
            Statement::Declare {
                id: "d5".into(), name: "q".into(), tpe: ExpressionType::StringArray,
                struct_name: None, init_value: None, length_value: -1, length_value1: "0".into(), length_value2: String::new(),
            },
            Statement::Call { id: "c12".into(), value: "queuePush(q, \"P1\")".into() },
            Statement::Call { id: "c13".into(), value: "queuePush(q, \"P2\")".into() },
            Statement::Call { id: "c14".into(), value: "queuePush(q, \"P3\")".into() },
            Statement::Output { id: "o5".into(), value: "queuePop(q) + \"|\" + queueFront(q) + \"|\" + queueBack(q) + \"|\" + queueSize(q) + \"|\" + queueEmpty(q)".into(), newline: true },
            Statement::Declare {
                id: "d6".into(), name: "m".into(), tpe: ExpressionType::Map,
                struct_name: None, init_value: None, length_value: -1, length_value1: String::new(), length_value2: String::new(),
            },
            Statement::Call { id: "c15".into(), value: "mapSet(m, \"apel\", 3)".into() },
            Statement::Call { id: "c16".into(), value: "mapSet(m, \"jeruk\", 5)".into() },
            Statement::Call { id: "c17".into(), value: "mapSet(m, \"apel\", mapGetOr(m, \"apel\", 0) + 2)".into() },
            Statement::Output { id: "o6".into(), value: "int2string(mapGet(m, \"apel\")) + \"|\" + mapGetOr(m, \"mangga\", 99) + \"|\" + mapHas(m, \"jeruk\") + \"|\" + vecJoin(mapKeys(m), \",\") + \"|del=\" + mapDel(m, \"jeruk\") + \"|sz=\" + mapSize(m)".into(), newline: true },
            Statement::Call { id: "c18".into(), value: "mapClear(m)".into() },
            Statement::Output { id: "o7".into(), value: "int2string(mapSize(m))".into(), newline: true },
            Statement::Return { id: "r".into(), maybe_value: None },
        ],
    };

    let prog = Program {
        id: "p2_all".into(),
        name: "P2All".into(),
        config: FlowRunConfig::default(),
        main,
        functions: vec![],
        structs: vec![mhs_def],
        version: "0.3".into(),
        revision: 1,
    };
    let mut host = OutHost(vec![]);
    Interpreter::new()
        .run(&prog, &mut host)
        .expect("P2 test should succeed");
    assert_eq!(
        host.0,
        vec![
            "100:50:95",
            "Citra,Budi,Andi|find=1",
            "Andi,Budi,Citra",
            "30,20,10|pop=10|top=20|sz=2|emp=false",
            "P1|P2|P3|2|false",
            "5|99|true|apel,jeruk|del=true|sz=1",
            "0",
        ]
    );
}
