use flowrun_core::{
    ast::{Function, Parameter, Program, Statement, StructDef, StructField},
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
fn vector_operations_on_int_and_struct_arrays_and_pass_by_ref() {
    let tambah = Function {
        raw_id: "fn_add".into(),
        name: "tambahDua".into(),
        parameters: vec![Parameter {
            id: "p1".into(),
            name: "arr".into(),
            tpe: ExpressionType::IntegerArray,
            struct_name: None,
        }],
        tpe: ExpressionType::Void,
        return_struct_name: None,
        statements: vec![
            Statement::Begin { id: "fb".into() },
            Statement::Call {
                id: "fc1".into(),
                value: "pushBack(arr, 100)".into(),
            },
            Statement::Call {
                id: "fc2".into(),
                value: "pushBack(arr, 5)".into(),
            },
            Statement::Return {
                id: "fr".into(),
                maybe_value: None,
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
            Statement::Begin { id: "b0".into() },
            Statement::Declare {
                id: "d1".into(), name: "v".into(), tpe: ExpressionType::IntegerArray,
                struct_name: None, init_value: None, length_value: -1, length_value1: "0".into(), length_value2: String::new(),
            },
            Statement::Output { id: "o0".into(), value: "bool2string(vecEmpty(v))".into(), newline: true },
            Statement::Call { id: "c1".into(), value: "pushBack(v, 30)".into() },
            Statement::Call { id: "c2".into(), value: "pushBack(v, 10)".into() },
            Statement::Call { id: "c3".into(), value: "vecInsert(v, 1, 20)".into() },
            Statement::Call { id: "c4".into(), value: "tambahDua(v)".into() },
            Statement::Call { id: "c5".into(), value: "vecSort(v)".into() },
            Statement::Output { id: "o1".into(), value: "vecJoin(v, \",\")".into(), newline: true },
            Statement::Output { id: "o2".into(), value: "int2string(vecFront(v)) + \":\" + vecBack(v) + \":\" + vecAt(v, 2) + \":\" + vecSum(v) + \":\" + vecMin(v) + \":\" + vecMax(v)".into(), newline: true },
            Statement::Output { id: "o3".into(), value: "int2string(vecErase(v, 1)) + \":\" + popBack(v) + \":\" + vecFind(v, 20) + \":\" + vecContains(v, 999)".into(), newline: true },
            Statement::Call { id: "c6".into(), value: "vecSwap(v, 0, 2)".into() },
            Statement::Call { id: "c7".into(), value: "vecReverse(v)".into() },
            Statement::Output { id: "o4".into(), value: "vecJoin(v, \"-\")".into(), newline: true },
            Statement::Call { id: "c8".into(), value: "vecResize(v, 5)".into() },
            Statement::Output { id: "o5".into(), value: "vecJoin(v, \",\")".into(), newline: true },
            Statement::Call { id: "c9".into(), value: "vecClear(v)".into() },
            Statement::Output { id: "o6".into(), value: "int2string(vecSize(v))".into(), newline: true },
            // Also test pushBack / popBack / vecReverse on StructArray!
            Statement::Declare {
                id: "ds1".into(), name: "pts".into(), tpe: ExpressionType::StructArray,
                struct_name: Some("Titik".into()), init_value: None, length_value: -1, length_value1: "0".into(), length_value2: String::new(),
            },
            Statement::Declare {
                id: "ds2".into(), name: "p".into(), tpe: ExpressionType::Struct,
                struct_name: Some("Titik".into()), init_value: None, length_value: -1, length_value1: String::new(), length_value2: String::new(),
            },
            Statement::Assign { id: "sa1".into(), name: "p.x".into(), value: "7".into() },
            Statement::Call { id: "sc1".into(), value: "pushBack(pts, p)".into() },
            Statement::Assign { id: "sa2".into(), name: "p.x".into(), value: "9".into() },
            Statement::Call { id: "sc2".into(), value: "pushBack(pts, p)".into() },
            Statement::Call { id: "sc3".into(), value: "vecReverse(pts)".into() },
            Statement::Output { id: "so1".into(), value: "int2string(pts[0].x) + \":\" + vecBack(pts).x".into(), newline: true },
            Statement::Return { id: "r0".into(), maybe_value: None },
        ],
    };

    let prog = Program {
        id: "pv1".into(),
        name: "VecTest".into(),
        config: FlowRunConfig::default(),
        main,
        functions: vec![tambah],
        structs: vec![StructDef {
            id: "st_t".into(),
            name: "Titik".into(),
            fields: vec![StructField {
                id: "fx".into(),
                name: "x".into(),
                tpe: ExpressionType::Integer,
                struct_name: None,
            }],
        }],
        version: "0.3".into(),
        revision: 1,
    };

    let mut host = OutHost(vec![]);
    Interpreter::new()
        .run(&prog, &mut host)
        .expect("vector run should succeed");
    assert_eq!(
        host.0,
        vec![
            "true",
            "5,10,20,30,100",
            "5:100:20:165:5:100",
            "10:100:1:false",
            "5-20-30",
            "5,20,30,0,0",
            "0",
            "9:7",
        ]
    );
}
